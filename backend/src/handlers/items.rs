use crate::error::{
    AppError, AppJson, AppResult, ErrorResponse, ForbiddenErrorResponse, InternalErrorResponse,
    NotFoundErrorResponse, UnauthorizedErrorResponse, ValidationErrorResponse, require,
};
use crate::response::{ApiResponse, EmptyResponse};
use axum::{
    extract::{Path, State},
    http::StatusCode,
};
use sqlx::AssertSqlSafe;

use deadpool_redis::Pool as RedisPool;
use deadpool_redis::redis::{AsyncCommands, pipe};
use utoipa_axum::{router::OpenApiRouter, routes};

use crate::auth::AuthUser;
use crate::models::{Item, ItemRequestInput, ItemUpdateRequest};
use crate::state::AppState;

use crate::constants::{CACHE_TTL_SEC, IN_STOCK, ITEM_COLUMNS};

use crate::queries::PRODUCT_UPDATE_QUERY;

#[utoipa::path(
    post,
    path = "/products",
    tag = "Products",
    security(("bearer_auth" = [])),
    request_body = ItemRequestInput,
    responses(
        (status = 201, description = "Product created successfully", body = ApiResponse<Item>),
        (status = 400, description = "Malformed JSON payload", body = ErrorResponse),
        (status = 401, description = "Unauthorized", body = UnauthorizedErrorResponse),
        (status = 403, description = "Admin or vendor role required", body = ForbiddenErrorResponse),
        (status = 422, description = "Validation failed", body = ValidationErrorResponse),
        (status = 500, description = "Internal server error", body = InternalErrorResponse)
    )
)]
pub async fn create_item(
    State(state): State<AppState>,
    user: AuthUser,
    AppJson(payload): AppJson<ItemRequestInput>,
) -> AppResult<ApiResponse<Item>> {
    user.require_admin_or_vendor()?;

    require(&payload.title, "Title")?;
    require(&payload.description, "Description")?;
    require(&payload.price.to_string(), "Price")?;

    //what we are inserting [vendor_id, title, description, price, availability->[In Stock, Out of Stock]]
    //return a union linking item to vendor or the admin user the item(product) belongs to
    //create a redis cache for the new item created with TTL

    let item: Item = sqlx::query_as::<_, Item>(AssertSqlSafe(format!(
        "INSERT INTO items(vendor_id, title, description, price, availability, quantity) \
            VALUES($1, $2, $3, $4, $5, $6)
            RETURNING {ITEM_COLUMNS}"
    )))
    .bind(&user.user_id)
    .bind(&payload.title)
    .bind(&payload.description)
    .bind(&payload.price)
    .bind(IN_STOCK)
    .bind(&payload.quantity)
    .fetch_one(&state.db)
    .await?;

    //cache this item to redis for 5 minutes
    let cache_key = format!("item:{}", item.id);
    if let Ok(mut conn) = state.redis.get().await {
        if let Ok(serialized_item) = serde_json::to_string(&item) {
            let _: Result<(), _> = conn
                .set_ex(&cache_key, serialized_item, CACHE_TTL_SEC)
                .await;
        }
    }

    //delete the cached products list key "items::all" so that we don't get stale data on next call
    invalidate_products_cache(&state.redis, None).await;

    Ok(ApiResponse::created("Product created successfully", item))
}

#[utoipa::path(
    get,
    path = "/products",
    tag = "Products",
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "Products list retrieved successfully", body = ApiResponse<Vec<Item>>),
        (status = 401, description = "Unauthorized", body = UnauthorizedErrorResponse),
        (status = 500, description = "Internal server error", body = InternalErrorResponse)
    )
)]
pub async fn list_items(
    State(state): State<AppState>,
    _user: AuthUser,
) -> AppResult<ApiResponse<Vec<Item>>> {
    let cache_key: String = format!("items:all");

    //cache-aside approach
    if let Ok(mut conn) = state.redis.get().await {
        if let Ok(Some(cached_json)) = conn.get::<_, Option<String>>(&cache_key).await {
            if let Ok(items) = serde_json::from_str::<Vec<Item>>(&cached_json) {
                return Ok(ApiResponse::ok(
                    "Products list retrieved successfully",
                    items,
                ));
            }
        }
    }

    let items = sqlx::query_as::<_, Item>(AssertSqlSafe(format!(
        "SELECT {} FROM items ORDER BY created_at DESC",
        ITEM_COLUMNS
    )))
    .fetch_all(&state.db)
    .await?;

    if let Ok(mut conn) = state.redis.get().await {
        if let Ok(json_str) = serde_json::to_string(&items) {
            let _: Result<(), _> = conn.set_ex(cache_key, json_str, CACHE_TTL_SEC).await;
        }
    }

    Ok(ApiResponse::ok(
        "Products list retrieved successfully",
        items,
    ))
}

#[utoipa::path(
    get,
    path = "/products/{id}",
    tag = "Products",
    security(("bearer_auth" = [])),
    params(
        ("id" = i64, Path, description = "Product ID")
    ),
    responses(
        (status = 200, description = "Product detail retrieved successfully", body = ApiResponse<Item>),
        (status = 401, description = "Unauthorized", body = UnauthorizedErrorResponse),
        (status = 403, description = "Forbidden", body = ForbiddenErrorResponse),
        (status = 404, description = "Item not found", body = NotFoundErrorResponse),
        (status = 500, description = "Internal server error", body = InternalErrorResponse)
    )
)]
pub async fn get_item_by_id(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<i64>,
) -> AppResult<ApiResponse<Item>> {
    user.require_self_or_admin(user.user_id)?;
    let cache_key: String = format!("item:{}", id);

    //cache-aside approach, get the redis cache first if miss, get from postgres db
    if let Ok(mut conn) = state.redis.get().await {
        if let Ok(Some(cached_json)) = conn.get::<_, Option<String>>(&cache_key).await {
            if let Ok(item) = serde_json::from_str::<Item>(&cached_json) {
                return Ok(ApiResponse::ok(
                    "Product detail retrieved successfully",
                    item,
                ));
            }
        }
    }

    let item = sqlx::query_as::<_, Item>(AssertSqlSafe(format!(
        "SELECT {ITEM_COLUMNS} FROM items WHERE id = $1"
    )))
    .bind(id)
    .fetch_optional(&state.db)
    .await?
    .ok_or_else(|| AppError::NotFound("Item".into()))?;

    //cache for future requests
    if let Ok(mut conn) = state.redis.get().await {
        if let Ok(json_str) = serde_json::to_string(&item) {
            let _: Result<(), _> = conn.set_ex(&cache_key, json_str, CACHE_TTL_SEC).await;
        }
    }

    Ok(ApiResponse::ok(
        "Product detail retrieved successfully",
        item,
    ))
}

#[utoipa::path(
    delete,
    path = "/products/{id}",
    tag = "Products",
    security(("bearer_auth" = [])),
    params(
        ("id" = i64, Path, description = "Product ID to delete")
    ),
    responses(
        (status = 200, description = "Product deleted successfully", body = EmptyResponse),
        (status = 401, description = "Unauthorized", body = UnauthorizedErrorResponse),
        (status = 403, description = "Forbidden", body = ForbiddenErrorResponse),
        (status = 404, description = "Product not found", body = NotFoundErrorResponse),
        (status = 500, description = "Internal server error", body = InternalErrorResponse)
    )
)]
pub async fn delete_item(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<i64>,
) -> AppResult<ApiResponse<()>> {
    //TODO check that an item(product) cannot be deleted if it has a pending order
    user.require_self_or_admin(user.user_id)?;

    let result = sqlx::query("DELETE FROM items WHERE id = $1")
        .bind(id)
        .execute(&state.db)
        .await?;

    if result.rows_affected() == 0 {
        return Err(AppError::NotFound("Product"));
    }

    invalidate_products_cache(&state.redis, None).await;

    Ok(ApiResponse::empty(
        StatusCode::OK,
        "Product deleted successfully",
    ))
}

#[utoipa::path(
    patch,
    path = "/products/{id}",
    tag = "Products",
    security(("bearer_auth" = [])),
    params(
        ("id" = i64, Path, description = "Product ID to update")
    ),
    request_body = ItemUpdateRequest,
    responses(
        (status = 200, description = "Product updated successfully", body = EmptyResponse),
        (status = 400, description = "Missing fields for product update", body = ErrorResponse),
        (status = 401, description = "Unauthorized", body = UnauthorizedErrorResponse),
        (status = 403, description = "Forbidden", body = ForbiddenErrorResponse),
        (status = 404, description = "Product not found", body = NotFoundErrorResponse),
        (status = 500, description = "Internal server error", body = InternalErrorResponse)
    )
)]
pub async fn update_item(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    user: AuthUser,
    AppJson(payload): AppJson<ItemUpdateRequest>,
) -> AppResult<ApiResponse<()>> {
    //if all fields are missing or blank
    if payload.has_no_updates() {
        return Err(AppError::BadRequest(
            "Missing fields for product update".to_string(),
        ));
    }

    // Initialized once on first call; reused as &'static str with zero per-request allocations
    let product = sqlx::query_as::<_, Item>(AssertSqlSafe(PRODUCT_UPDATE_QUERY.as_str()))
        .bind(&payload.title)
        .bind(&payload.description)
        .bind(&payload.quantity)
        .bind(&payload.price)
        .bind(&payload.availability)
        .bind(id)
        .bind(user.user_id) //pass by value since this is a tiny Copy type i.e i64, i32, bool, f64, Uuid
        .bind(&user.role) //passing by reference to avoid moving ownershup or cloning heap memory(String, Vec<T>)
        .fetch_optional(&state.db)
        .await?;

    let Some(product) = product else {
        return Err(AppError::NotFound("Product"));
    };

    // Single redis connection + single network round-trip to invalidate list cache and update item cache
    if let Ok(json_str) = serde_json::to_string(&product) {
        if let Ok(mut conn) = state.redis.get().await {
            let cache_key: String = format!("item:{}", id);
            let _: Result<(), _> = pipe()
                .del("items:all")
                .ignore()
                .set_ex(&cache_key, json_str, CACHE_TTL_SEC)
                .ignore()
                .query_async(&mut *conn)
                .await;
        }
    }

    Ok(ApiResponse::empty(
        StatusCode::OK,
        "Product updated successfully",
    ))
}

pub fn router() -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .routes(routes!(list_items, create_item))
        .routes(routes!(get_item_by_id, delete_item, update_item))
}

pub async fn invalidate_products_cache(redis: &RedisPool, item_id: Option<i64>) {
    let Ok(mut conn) = redis.get().await else {
        return;
    };

    if let Some(id) = item_id {
        let item_key: String = format!("item:{id}");
        let _: Result<(), _> = conn.del(&["items:all", item_key.as_str()]).await;
    } else {
        let _: Result<(), _> = conn.del("items:all").await;
    }
}
