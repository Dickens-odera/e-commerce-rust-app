use crate::auth::AuthUser;
use crate::models::ProductCategory;
use crate::queries::ALL_PRODUCT_CATEGORIES;
use crate::response::{ApiResponse, EmptyResponse};
use crate::state::AppState;
use crate::{
    constants::CACHE_TTL_SEC,
    error::{
        AppError, AppResult, ForbiddenErrorResponse, InternalErrorResponse,
        UnauthorizedErrorResponse, require,
    },
};
use axum::{
    Json,
    extract::{Path, State},
};
use deadpool_redis::redis::AsyncCommands;
use sqlx::AssertSqlSafe;
use utoipa_axum::{router::OpenApiRouter, routes};

#[utoipa::path(
    get,
    path = "/categories",
    tag = "Products",
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "Product categories retrieved successfully", body = ApiResponse<Vec<ProductCategory>>),
        (status = 401, description = "Unauthorized", body = UnauthorizedErrorResponse),
        (status = 403, description = "Forbidden", body = ForbiddenErrorResponse),
        (status = 500, description = "Internal server error", body = InternalErrorResponse)
    )
)]
pub async fn list_categories(
    State(state): State<AppState>,
    _user: AuthUser,
) -> AppResult<ApiResponse<Vec<ProductCategory>>> {
    let categories_key: &str = "categories:all";

    if let Ok(mut conn) = state.redis.get().await {
        if let Ok(Some(cached_data)) = conn.get::<_, Option<String>>(&categories_key).await {
            if let Ok(categories) = serde_json::from_str::<Vec<ProductCategory>>(&cached_data) {
                return Ok(ApiResponse::ok(
                    "Product Categories retrieved successfully",
                    categories,
                ));
            }
        }
    }

    let product_categories =
        sqlx::query_as::<_, ProductCategory>(AssertSqlSafe(ALL_PRODUCT_CATEGORIES.as_str()))
            .fetch_all(&state.db)
            .await?;

    if let Ok(mut conn) = state.redis.get().await {
        if let Ok(cached_str) = serde_json::to_string(&product_categories) {
            let _: Result<(), _> = conn
                .set_ex(&categories_key, &cached_str, CACHE_TTL_SEC)
                .await;
        }
    }

    Ok(ApiResponse::ok(
        "Product Categories retrieved successfully",
        product_categories,
    ))
}

pub fn router() -> OpenApiRouter<AppState> {
    OpenApiRouter::new().routes(routes!(list_categories))
}
