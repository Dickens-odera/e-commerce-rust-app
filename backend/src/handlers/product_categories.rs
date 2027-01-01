use crate::auth::AuthUser;
use crate::helpers::sync_category_cache;
use crate::models::{ProductCategory, ProductCategoryRequest};
use crate::queries::{ALL_PRODUCT_CATEGORIES, NEW_PRODUCT_CATEGORY_QUERY, QUERY_PRODUCT_CATEGORY};
use crate::response::{ApiResponse, EmptyResponse};
use crate::state::AppState;
use crate::{
    constants::CACHE_TTL_SEC,
    error::{
        AppError, AppResult, ErrorResponse, ForbiddenErrorResponse, InternalErrorResponse,
        NotFoundErrorResponse, UnauthorizedErrorResponse, ValidatedJson, ValidationErrorResponse,
        require,
    },
};
use axum::{
    Json,
    extract::{Path, State},
};
use deadpool_redis::redis::AsyncCommands;
use serde_json::error::Category;
use sqlx::AssertSqlSafe;
use utoipa_axum::{router::OpenApiRouter, routes};

pub const API_TAG: &str = "Product Categories";

#[utoipa::path(
    get,
    path = "/categories",
    tag = API_TAG,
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

#[utoipa::path(
    post,
    path = "/categories",
    tag = API_TAG,
    security(("bearer_auth" = [])),
    request_body = ProductCategoryRequest,
    responses(
        (status = 201, description = "Product category created successfully", body = ApiResponse<ProductCategory>),
        (status = 401, description = "Unauthorized", body = UnauthorizedErrorResponse),
        (status = 422, description = "Validation failed", body = ValidationErrorResponse),
        (status = 500, description = "Internal server error", body = InternalErrorResponse)
    )
)]
pub async fn create_category(
    State(state): State<AppState>,
    user: AuthUser,
    ValidatedJson(payload): ValidatedJson<ProductCategoryRequest>,
) -> AppResult<ApiResponse<ProductCategory>> {
    user.require_admin()?;

    let new_category =
        sqlx::query_as::<_, ProductCategory>(AssertSqlSafe(NEW_PRODUCT_CATEGORY_QUERY.as_str()))
            .bind(user.user_id)
            .bind(&payload.title)
            .bind(&payload.description)
            .fetch_one(&state.db)
            .await?;

    sync_category_cache(&state.redis, &new_category).await;

    Ok(ApiResponse::created(
        "Product Category created successfully!",
        new_category,
    ))
}

#[utoipa::path(
    get,
    path = "/categories/{id}",
    tag = API_TAG,
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "Product retrieved successfully", body = ApiResponse<ProductCategory>),
        (status = 401, description = "Unauthorized", body = UnauthorizedErrorResponse),
        (status = 404, description = "Product category not found", body = NotFoundErrorResponse),
        (status = 500, description = "Internal server error", body = InternalErrorResponse)
    )
)]
pub async fn get_category(
    State(state): State<AppState>,
    _user: AuthUser,
    Path(id): Path<i64>,
) -> AppResult<ApiResponse<ProductCategory>> {
    let category_key: String = format!("categories:{}", id);

    if let Ok(mut conn) = state.redis.get().await {
        if let Ok(Some(cached_category)) = conn.get::<_, Option<String>>(&category_key).await {
            if let Ok(category) = serde_json::from_str::<ProductCategory>(&cached_category) {
                return Ok(ApiResponse::ok(
                    "Product Category retrieved successfully!",
                    category,
                ));
            }
        }
    }

    let category: ProductCategory =
        sqlx::query_as::<_, ProductCategory>(AssertSqlSafe(QUERY_PRODUCT_CATEGORY.as_str()))
            .bind(id)
            .fetch_optional(&state.db)
            .await?
            .ok_or_else(|| AppError::NotFound("Product category".into()))?;

    if let Ok(mut conn) = state.redis.get().await {
        if let Ok(cached_json) = serde_json::to_string(&category_key) {
            let _: Result<(), _> = conn
                .set_ex(&category_key, &cached_json, CACHE_TTL_SEC)
                .await;
        }
    }

    Ok(ApiResponse::ok(
        "Product category retrieved successfully",
        category,
    ))
}

pub fn router() -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .routes(routes!(list_categories, create_category))
        .routes(routes!(get_category))
}
