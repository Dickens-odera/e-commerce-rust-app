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
use crate::models::{Order, OrderRequest, OrderDetails};
use crate::constants::{PRODUCT_ORDER_COLUMNS, CACHE_TTL_SEC, GET_ORDER_BY_ID_QUERY};

pub async fn list_orders(
    State(state): State<AppState>,
    _user: AuthUser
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
    _user: AuthUser,
    Json(payload): Json<OrderRequest>
) -> AppResult<StatusCode>{
    todo!()
}

pub async fn get_order_by_id(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    _user: AuthUser,
) -> AppResult<Json<OrderDetails>>{
    let cached_key: String = format!("orders:{}", id);

    if let Ok(mut conn) = state.redis.get().await {
        if let Ok(Some(cached_json)) = conn.get::<_, Option<String>>(&cached_key).await{
            if let Ok(order) = serde_json::from_str::<OrderDetails>(&cached_json){
                return Ok(Json(order))
            }
        }
    }

    let order: OrderDetails = sqlx::query_as::<_, OrderDetails>(AssertSqlSafe(GET_ORDER_BY_ID_QUERY.as_str()))
        .bind(id)
        .fetch_optional(&state.db)
        .await?
        .ok_or_else(|| AppError::NotFound("Order".into()))?;

    if let Ok(mut conn) = state.redis.get().await{
        if let Ok(json_str) = serde_json::to_string(&order){
            let _: Result<(), _> =  conn.set_ex(&cached_key, json_str, CACHE_TTL_SEC).await;
        }
    }
    
    Ok(Json(order))
}

pub async fn delete_order(
    State(state): State<AppState>,
    _user: AuthUser,
    Path(id): Path<i64>
) -> AppResult<StatusCode>{
    todo!()
}

pub async fn update_order(
    State(state): State<AppState>,
    _user: AuthUser,
    Path(id): Path<i64>
) -> AppResult<Json<Order>>{
    todo!()
}