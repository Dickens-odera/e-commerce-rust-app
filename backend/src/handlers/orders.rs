use sqlx::AssertSqlSafe;
use axum::{
    extract::{Path, State, Query},
    Json,
    http::StatusCode
};
use deadpool_redis::redis::{pipe, AsyncCommands};
use deadpool_redis::{Pool as RedisPool};

use crate::error::{AppError, AppResult, require};
use crate::auth::{AuthUser};
use crate::state::AppState;
use crate::models::{Order, OrderRequest};

pub async fn list_orders(
    State(state): State<AppState>,
    user: AuthUser
) -> AppResult<Json<Vec<Order>>>{
    todo!()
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