use sqlx::AssertSqlSafe;
use axum::{
    extract::{Path, State},
    Json,
    http::StatusCode
};
use deadpool_redis::redis::{pipe, AsyncCommands};

use crate::error::{AppError, AppResult, require};
use crate::auth::{AuthUser};
use crate::state::AppState;
use crate::models::{Order, OrderRequest};
use crate::constants::{PRODUCT_ORDER_COLUMNS, CACHE_TTL_SEC};

pub async fn list_orders(
    State(state): State<AppState>,
    user: AuthUser
) -> AppResult<Json<Vec<Order>>>{
    let cache_key: String = format!("orders::all");

    //cache-aside approach
    if let Ok(mut conn) = state.redis.get().await{
        if let Ok(Some(cached_json)) = conn.get::<_, Option<String>>(&cache_key).await{
            if let Ok(orders) = serde_json::from_str::<Vec<Order>>(&cached_json){
                return Ok(Json(orders))
            }
        }
    }

    //get from db if no cache exists
    let orders = sqlx::query_as::<_, Order>(AssertSqlSafe(format!(
        "SELECT {} FROM orders ORDER BY created DESC",
        PRODUCT_ORDER_COLUMNS
    )))
        .fetch_all(&state.db)
        .await?;

    //cache for 5 minutes
    if let Ok(mut conn) = state.redis.get().await{
        if let Ok(json_str) = serde_json::to_string(&orders){
            let _: Result<(), _> = conn.set_ex(cache_key, json_str, CACHE_TTL_SEC).await;
        }
    }

    Ok(Json(orders))
}

pub async fn create_order(
    State(state): State<AppState>,
    user: AuthUser,
    Json(payload): Json<OrderRequest>
) -> AppResult<StatusCode>{
    todo!()
}

pub async fn get_order_by_id(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    user: AuthUser,
) -> AppResult<Json<Order>>{
    todo!()
}

pub async fn delete_order(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<i64>
) -> AppResult<StatusCode>{
    todo!()
}

pub async fn update_order(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<i64>
) -> AppResult<Json<Order>>{
    todo!()
}