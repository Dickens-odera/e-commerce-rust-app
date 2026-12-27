use axum::extract::State;
use redis::AsyncCommands;
use sqlx::AssertSqlSafe;
use utoipa_axum::{router::OpenApiRouter, routes};

use crate::auth::AuthUser;
use crate::constants::CACHE_TTL_SEC;
use crate::error::{
    AppResult, ForbiddenErrorResponse, InternalErrorResponse, UnauthorizedErrorResponse,
};
use crate::models::CustomerWithOrders;
use crate::queries::ALL_CUSTOMERS_WITH_ORDERS_QUERY;
use crate::response::ApiResponse;
use crate::state::AppState;

#[utoipa::path(
    get,
    path = "/customers",
    tag = "Customers",
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "Customers list retrieved successfully", body = ApiResponse<Vec<CustomerWithOrders>>),
        (status = 401, description = "Unauthorized", body = UnauthorizedErrorResponse),
        (status = 403, description = "Forbidden", body = ForbiddenErrorResponse),
        (status = 500, description = "Internal server error", body = InternalErrorResponse)
    )
)]
pub async fn list_customers(
    State(state): State<AppState>,
    _user: AuthUser,
) -> AppResult<ApiResponse<Vec<CustomerWithOrders>>> {
    let customers_key: String = format!("customers:all");

    if let Ok(mut conn) = state.redis.get().await {
        if let Ok(Some(cached_customers)) = conn.get::<_, Option<String>>(&customers_key).await {
            if let Ok(orders) = serde_json::from_str::<Vec<CustomerWithOrders>>(&cached_customers) {
                return Ok(ApiResponse::ok(
                    "Customers list retrieved successfully",
                    orders,
                ));
            }
        }
    }

    let customers = sqlx::query_as::<_, CustomerWithOrders>(AssertSqlSafe(
        ALL_CUSTOMERS_WITH_ORDERS_QUERY.as_str(),
    ))
    .fetch_all(&state.db)
    .await?;

    if let Ok(mut conn) = state.redis.get().await {
        if let Ok(json_str) = serde_json::to_string(&customers) {
            let _: Result<(), _> = conn.set_ex(&customers_key, json_str, CACHE_TTL_SEC).await;
        }
    }

    Ok(ApiResponse::ok(
        "Customers list retrieved successfully",
        customers,
    ))
}

pub fn router() -> OpenApiRouter<AppState> {
    OpenApiRouter::new().routes(routes!(list_customers))
}
