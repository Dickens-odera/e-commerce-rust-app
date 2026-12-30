use axum::{
    extract::{Path, State},
    http::StatusCode,
};
use deadpool_redis::redis::AsyncCommands;
use sqlx::AssertSqlSafe;
use utoipa_axum::{router::OpenApiRouter, routes};

use crate::error::{
    AppError, AppJson, AppResult, ErrorResponse, ForbiddenErrorResponse, InternalErrorResponse,
    NotFoundErrorResponse, UnauthorizedErrorResponse, ValidationErrorResponse, require,
};

use crate::response::{ApiResponse, EmptyResponse};
use std::time::Instant;

use crate::auth::AuthUser;
use crate::constants::{
    CACHE_TTL_SEC, ORDER_STATUS_CANCELLED, ORDER_STATUS_COMPLETED, ORDER_STATUS_DISPUTED,
    ROLE_ADMIN,
};
use crate::helpers::{
    ensure_can_view_order, record_cache_lookup, record_order_creation, record_order_transition,
    sync_order_cache,
};

use crate::models::{Item, OrderDetails, OrderRequest};
use crate::queries::{
    CANCEL_ORDER_QUERY, GET_ORDER_BY_ID_QUERY, LIST_ALL_ORDERS_QUERY, LIST_CUSTOMER_ORDERS_QUERY,
    LIST_VENDOR_ORDERS_QUERY, NEW_ORDER_QUERY, PRODUCT_DETAIL_QUERY,
};
use crate::state::AppState;

#[utoipa::path(
    get,
    path = "/orders",
    tag = "Orders",
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "Orders retrieved successfully (scoped by admin, vendor, or customer role)", body = ApiResponse<Vec<OrderDetails>>),
        (status = 401, description = "Unauthorized", body = UnauthorizedErrorResponse),
        (status = 403, description = "Forbidden", body = ForbiddenErrorResponse),
        (status = 500, description = "Internal server error", body = InternalErrorResponse)
    )
)]
pub async fn list_orders(
    State(state): State<AppState>,
    user: AuthUser,
) -> AppResult<ApiResponse<Vec<OrderDetails>>> {
    let cache_key = match user.role.as_str() {
        "admin" => "orders:all".to_string(),
        "vendor" => format!("orders:vendor:{}", user.user_id),
        "customer" => format!("orders:customer:{}", user.user_id),
        _ => return Err(AppError::Forbidden),
    };

    // Cache-aside lookup scoped to role/user
    if let Ok(mut conn) = state.redis.get().await {
        if let Ok(Some(cached_json)) = conn.get::<_, Option<String>>(&cache_key).await {
            if let Ok(orders) = serde_json::from_str::<Vec<OrderDetails>>(&cached_json) {
                record_cache_lookup("orders", "list", true);
                return Ok(ApiResponse::ok("Orders retrieved successfully", orders));
            }
        }
    }

    let orders = match user.role.as_str() {
        "admin" => {
            sqlx::query_as::<_, OrderDetails>(AssertSqlSafe(LIST_ALL_ORDERS_QUERY.as_str()))
                .fetch_all(&state.db)
                .await?
        }
        "vendor" => {
            sqlx::query_as::<_, OrderDetails>(AssertSqlSafe(LIST_VENDOR_ORDERS_QUERY.as_str()))
                .bind(user.user_id)
                .fetch_all(&state.db)
                .await?
        }
        "customer" => {
            sqlx::query_as::<_, OrderDetails>(AssertSqlSafe(LIST_CUSTOMER_ORDERS_QUERY.as_str()))
                .bind(user.user_id)
                .fetch_all(&state.db)
                .await?
        }
        _ => return Err(AppError::Forbidden),
    };

    // Cache for 5 minutes
    if let Ok(mut conn) = state.redis.get().await {
        if let Ok(json_str) = serde_json::to_string(&orders) {
            let _: Result<(), _> = conn.set_ex(&cache_key, json_str, CACHE_TTL_SEC).await;
        }
    }

    record_cache_lookup("orders", "list", false);

    Ok(ApiResponse::ok("Orders retrieved successfully", orders))
}

#[utoipa::path(
    post,
    path = "/orders",
    tag = "Orders",
    security(("bearer_auth" = [])),
    request_body = OrderRequest,
    responses(
        (status = 201, description = "Order created successfully", body = ApiResponse<OrderDetails>),
        (status = 400, description = "Product out of stock or owned by requester", body = ErrorResponse),
        (status = 401, description = "Unauthorized", body = UnauthorizedErrorResponse),
        (status = 404, description = "Item not found", body = NotFoundErrorResponse),
        (status = 422, description = "Validation failed", body = ValidationErrorResponse),
        (status = 500, description = "Internal server error", body = InternalErrorResponse)
    )
)]
pub async fn create_order(
    State(state): State<AppState>,
    user: AuthUser,
    AppJson(payload): AppJson<OrderRequest>,
) -> AppResult<ApiResponse<OrderDetails>> {
    require(&payload.item_id.to_string(), "Item ID")?;

    let db_start = Instant::now();

    // Attempt atomic stock decrement + order creation in one round-trip
    let new_order = sqlx::query_as::<_, OrderDetails>(AssertSqlSafe(NEW_ORDER_QUERY.as_str()))
        .bind(user.user_id)
        .bind(payload.item_id)
        .fetch_optional(&state.db)
        .await?;

    let db_elapsed = db_start.elapsed().as_secs_f64();

    let new_order = match new_order {
        Some(order) => {
            record_order_creation("success", db_elapsed);
            order
        }
        None => {
            let item = sqlx::query_as::<_, Item>(AssertSqlSafe(PRODUCT_DETAIL_QUERY.as_str()))
                .bind(payload.item_id)
                .fetch_optional(&state.db)
                .await?;

            let Some(item) = item else {
                record_order_creation("item_not_found", db_elapsed);
                return Err(AppError::NotFound("Item"));
            };

            if item.vendor_id == Some(user.user_id) {
                record_order_creation("self_purchase_rejected", db_elapsed);
                return Err(AppError::BadRequest(
                    "Cannot create an order from a product you own".to_string(),
                ));
            }

            record_order_creation("out_of_stock", db_elapsed);
            return Err(AppError::BadRequest("Product out of stock".to_string()));
        }
    };

    // Invalidate stale products cache + update orders cache in a single redis pipeline
    sync_order_cache(&state.redis, &new_order).await;

    Ok(ApiResponse::created(
        "Order created successfully",
        new_order,
    ))
}

#[utoipa::path(
    get,
    path = "/orders/{id}",
    tag = "Orders",
    security(("bearer_auth" = [])),
    params(
        ("id" = i64, Path, description = "Order ID")
    ),
    responses(
        (status = 200, description = "Order details retrieved successfully", body = ApiResponse<OrderDetails>),
        (status = 401, description = "Unauthorized", body = UnauthorizedErrorResponse),
        (status = 403, description = "Forbidden", body = ForbiddenErrorResponse),
        (status = 404, description = "Order not found", body = NotFoundErrorResponse),
        (status = 500, description = "Internal server error", body = InternalErrorResponse)
    )
)]
pub async fn get_order_by_id(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    user: AuthUser,
) -> AppResult<ApiResponse<OrderDetails>> {
    let cached_key = format!("orders:{}", id);

    if let Ok(mut conn) = state.redis.get().await {
        if let Ok(Some(cached_json)) = conn.get::<_, Option<String>>(&cached_key).await {
            if let Ok(order) = serde_json::from_str::<OrderDetails>(&cached_json) {
                record_cache_lookup("orders", "get_by_id", true);
                ensure_can_view_order(&user, &order)?;
                return Ok(ApiResponse::ok(
                    "Order details retrieved successfully",
                    order,
                ));
            }
        }
    }

    let order: OrderDetails =
        sqlx::query_as::<_, OrderDetails>(AssertSqlSafe(GET_ORDER_BY_ID_QUERY.as_str()))
            .bind(id)
            .fetch_optional(&state.db)
            .await?
            .ok_or_else(|| AppError::NotFound("Order".into()))?;

    // Cache the valid order before checking access so subsequent legitimate requests hit Redis
    if let Ok(mut conn) = state.redis.get().await {
        if let Ok(json_str) = serde_json::to_string(&order) {
            let _: Result<(), _> = conn.set_ex(&cached_key, json_str, CACHE_TTL_SEC).await;
        }
    }

    record_cache_lookup("orders", "get_by_id", false);

    ensure_can_view_order(&user, &order)?;

    Ok(ApiResponse::ok(
        "Order details retrieved successfully",
        order,
    ))
}

//ensure that the order exists
//ensure that the user making this request is either  an admin, the customer who placed the order or the vendor who owns the item in this order
//check that this order is not undergoing any disputes between the customer and the vendor
//check that this order was not marked as complete
//update status to cancelled and return order details
//invalidate all orders cache
//override this order's cache
//invalidate all items caches
//invalidate item's cache
//can we handle event streaming here with kafka and how do we turn it best into a microservice based architecture and ensure there is data parity?
//what should happend when an order is cancelled?, send out emails?, notifications?,
//what if the customer had paid for this order and it ended up being accidentally cancelled before payment confirmation?
//what if the vendor just created a fake item to scam clients and this ended up being a scam after payment?

#[utoipa::path(
    patch,
    path = "/orders/{id}/cancel",
    tag = "Orders",
    security(("bearer_auth" = [])),
    params(
        ("id" = i64, Path, description = "Order ID to cancel")
    ),
    responses(
        (status = 200, description = "Order cancelled successfully", body = ApiResponse<OrderDetails>),
        (status = 400, description = "Order cannot be cancelled in its current status", body = ErrorResponse),
        (status = 401, description = "Unauthorized", body = UnauthorizedErrorResponse),
        (status = 403, description = "Forbidden", body = ForbiddenErrorResponse),
        (status = 404, description = "Order not found", body = NotFoundErrorResponse),
        (status = 500, description = "Internal server error", body = InternalErrorResponse)
    )
)]
pub async fn cancel_order(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<i64>,
) -> AppResult<ApiResponse<OrderDetails>> {
    let existing_order =
        sqlx::query_as::<_, OrderDetails>(AssertSqlSafe(GET_ORDER_BY_ID_QUERY.as_str()))
            .bind(id)
            .fetch_optional(&state.db)
            .await?
            .ok_or_else(|| AppError::NotFound("Order".into()))?;

    let is_admin: bool = user.role == ROLE_ADMIN;
    let is_customer: bool = existing_order.customer.id == user.user_id;
    let is_vendor: bool = existing_order.item.vendor.as_ref().map(|v| v.id) == Some(user.user_id);

    if !is_admin && !is_customer && !is_vendor {
        return Err(AppError::Forbidden);
    }

    match existing_order.status.as_str() {
        ORDER_STATUS_DISPUTED => {
            return Err(AppError::BadRequest(
                "Cannot cancel a disputed order".into(),
            ));
        }
        ORDER_STATUS_COMPLETED => {
            return Err(AppError::BadRequest(
                "Cannot cancel a completed order".into(),
            ));
        }
        ORDER_STATUS_CANCELLED => {
            return Err(AppError::BadRequest("Order is already cancelled".into()));
        }
        _ => {}
    }

    // Atomically update order status, restore item stock, and fetch full details
    let cancelled_order =
        sqlx::query_as::<_, OrderDetails>(AssertSqlSafe(CANCEL_ORDER_QUERY.as_str()))
            .bind(id)
            .fetch_optional(&state.db)
            .await?
            .ok_or_else(|| {
                AppError::BadRequest("Order could not be cancelled due to a status change".into())
            })?;

    sync_order_cache(&state.redis, &cancelled_order).await;

    let actor_role = if is_admin {
        "admin"
    } else if is_customer {
        "customer"
    } else {
        "vendor"
    };

    record_order_transition("cancelled", actor_role);

    Ok(ApiResponse::ok(
        "Order cancelled successfully",
        cancelled_order,
    ))
}

#[utoipa::path(
    delete,
    path = "/orders/{id}",
    tag = "Orders",
    security(("bearer_auth" = [])),
    params(
        ("id" = i64, Path, description = "Order ID to delete")
    ),
    responses(
        (status = 200, description = "Order deleted successfully", body = EmptyResponse),
        (status = 401, description = "Unauthorized", body = UnauthorizedErrorResponse),
        (status = 403, description = "Forbidden", body = ForbiddenErrorResponse),
        (status = 404, description = "Order not found", body = NotFoundErrorResponse),
        (status = 500, description = "Internal server error", body = InternalErrorResponse)
    )
)]
pub async fn delete_order(
    State(state): State<AppState>,
    _user: AuthUser,
    Path(id): Path<i64>,
) -> AppResult<ApiResponse<()>> {
    Ok(ApiResponse::empty(
        StatusCode::OK,
        "Order deleted successfully",
    ))
    //todo!()
}

#[utoipa::path(
    patch,
    path = "/orders/{id}",
    tag = "Orders",
    security(("bearer_auth" = [])),
    params(
        ("id" = i64, Path, description = "Order ID to update")
    ),
    responses(
        (status = 200, description = "Order updated successfully", body = ApiResponse<OrderDetails>),
        (status = 400, description = "Bad request", body = ErrorResponse),
        (status = 401, description = "Unauthorized", body = UnauthorizedErrorResponse),
        (status = 403, description = "Forbidden", body = ForbiddenErrorResponse),
        (status = 404, description = "Order not found", body = NotFoundErrorResponse),
        (status = 500, description = "Internal server error", body = InternalErrorResponse)
    )
)]
pub async fn update_order(
    State(state): State<AppState>,
    _user: AuthUser,
    Path(id): Path<i64>,
) -> AppResult<ApiResponse<OrderDetails>> {
    todo!()
}

#[utoipa::path(
    patch,
    path = "/orders/{id}/accept",
    tag = "Orders",
    security(("bearer_auth" = [])),
    params(
        ("id" = i64, Path, description = "Order ID to accept")
    ),
    responses(
        (status = 200, description = "Order accepted successfully", body = EmptyResponse),
        (status = 400, description = "Order cannot be accepted in its current status", body = ErrorResponse),
        (status = 401, description = "Unauthorized", body = UnauthorizedErrorResponse),
        (status = 403, description = "Forbidden", body = ForbiddenErrorResponse),
        (status = 404, description = "Order not found", body = NotFoundErrorResponse),
        (status = 500, description = "Internal server error", body = InternalErrorResponse)
    )
)]
pub async fn accept_order(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<i64>,
) -> AppResult<ApiResponse<()>> {
    todo!()
}

#[utoipa::path(
    patch,
    path = "/orders/{id}/dispute/initiate",
    tag = "Orders",
    security(("bearer_auth" = [])),
    params(
        ("id" = i64, Path, description = "Order ID to initiate a dispute on")
    ),
    responses(
        (status = 200, description = "Order dispute initiated successfully", body = ApiResponse<OrderDetails>),
        (status = 400, description = "Dispute cannot be initiated for this order status", body = ErrorResponse),
        (status = 401, description = "Unauthorized", body = UnauthorizedErrorResponse),
        (status = 403, description = "Forbidden", body = ForbiddenErrorResponse),
        (status = 404, description = "Order not found", body = NotFoundErrorResponse),
        (status = 500, description = "Internal server error", body = InternalErrorResponse)
    )
)]
pub async fn initiate_order_dispute(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<i64>,
) -> AppResult<ApiResponse<OrderDetails>> {
    todo!()
}

#[utoipa::path(
    patch,
    path = "/orders/{id}/complete",
    tag = "Orders",
    security(("bearer_auth" = [])),
    params(
        ("id" = i64, Path, description = "Order ID to mark as completed")
    ),
    responses(
        (status = 200, description = "Order completed successfully", body = EmptyResponse),
        (status = 400, description = "Order cannot be completed in its current status", body = ErrorResponse),
        (status = 401, description = "Unauthorized", body = UnauthorizedErrorResponse),
        (status = 403, description = "Forbidden", body = ForbiddenErrorResponse),
        (status = 404, description = "Order not found", body = NotFoundErrorResponse),
        (status = 500, description = "Internal server error", body = InternalErrorResponse)
    )
)]
pub async fn complete_order(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<i64>,
) -> AppResult<ApiResponse<()>> {
    todo!()
}

pub fn router() -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .routes(routes!(list_orders, create_order))
        .routes(routes!(get_order_by_id, delete_order, update_order))
        .routes(routes!(accept_order))
        .routes(routes!(complete_order))
        .routes(routes!(initiate_order_dispute))
        .routes(routes!(cancel_order))
}
