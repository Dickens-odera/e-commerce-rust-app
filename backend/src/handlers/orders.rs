use sqlx::AssertSqlSafe;
use axum::{
    extract::{Path, State},
    Json,
    http::StatusCode
};
use deadpool_redis::redis::{pipe, AsyncCommands};

use crate::{error::{AppError, AppResult, require}};
use crate::auth::{AuthUser};
use crate::state::AppState;
use crate::models::{Order, OrderRequest, OrderDetails, Item};
use crate::constants::{
    CACHE_TTL_SEC, 
    GET_ORDER_BY_ID_QUERY, 
    LIST_ORDERS_QUERY, 
    NEW_ORDER_QUERY, 
    PRODUCT_DETAIL_BY_OWNER_QUERY,
    OUT_OF_STOCK
};

pub async fn list_orders(
    State(state): State<AppState>,
    _user: AuthUser
) -> AppResult<Json<Vec<OrderDetails>>>{
    let cache_key: String = format!("orders:all");

    //cache-aside approach
    if let Ok(mut conn) = state.redis.get().await{
        if let Ok(Some(cached_json)) = conn.get::<_, Option<String>>(&cache_key).await{
            if let Ok(orders) = serde_json::from_str::<Vec<OrderDetails>>(&cached_json){
                return Ok(Json(orders))
            }
        }
    }

    //get from db if no cache exists
    let orders = sqlx::query_as::<_, OrderDetails>(AssertSqlSafe(LIST_ORDERS_QUERY.as_str()))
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
) -> AppResult<(StatusCode, Json<OrderDetails>)>{
    require(&payload.item_id.to_string(), "Item ID")?;

    let item = sqlx::query_as::<_, Item>(AssertSqlSafe(PRODUCT_DETAIL_BY_OWNER_QUERY.as_str()))
        .bind(payload.item_id)
        .bind(user.user_id)
        .fetch_optional(&state.db)
        .await?;

    let item = match item {
        Some(item) => item,
        None => return Err(AppError::NotFound("Item"))
    };

    if item.vendor_id == Some(user.user_id) {
        return Err(AppError::BadRequest("Cannot create an order from a product you own".to_string()));
    }

    if item.availability == OUT_OF_STOCK || item.quantity.unwrap_or(0) == 0 {
        return Err(AppError::BadRequest("Product out of stock".to_string()));
    }
    
    let new_order: OrderDetails = sqlx::query_as::<_, OrderDetails>(AssertSqlSafe(NEW_ORDER_QUERY.as_str()))
        .bind(user.user_id)
        .bind(payload.item_id)
        .fetch_one(&state.db)
        .await?;

    // Single redis connection + single network round-trip to invalidate orders cache and update order item cache
    if let Ok(json_str) = serde_json::to_string(&new_order){
        if let Ok(mut conn) = state.redis.get().await {
            let order_item_key: String = format!("orders:{}", new_order.id);
            let _: Result<(), _> = pipe()
                .del("orders:all")
                .ignore()
                .set_ex(&order_item_key, json_str, CACHE_TTL_SEC)
                .ignore()
                .query_async(&mut *conn)
                .await;
        }
    }

    Ok((StatusCode::CREATED, Json(new_order)))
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

pub async fn accept_order(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<i64>
)-> AppResult<StatusCode>{
    todo!()
}

pub async fn cancel_order(
    State(state): State<AppState>,
    _user: AuthUser,
    Path(id): Path<i64>
) -> AppResult<(StatusCode, Json<OrderDetails>)>{
    todo!()
}

pub async fn initiate_order_dispute(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<i64>
) -> AppResult<(StatusCode, Json<OrderDetails>)>{
    todo!()
}

pub async fn complete_order(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<i64>
) -> AppResult<StatusCode>{
    todo!()
}