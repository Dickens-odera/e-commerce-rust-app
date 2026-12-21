use sqlx::AssertSqlSafe;
use axum::{
    extract::{Path, State, Query},
    Json,
    http::StatusCode
};
use serde::{Deserialize, Serialize};
use deadpool_redis::redis::{pipe, AsyncCommands};
use deadpool_redis::{Pool as RedisPool};

use crate::error::{AppError, AppResult, require};
use crate::auth::{AuthUser};
use crate::state::AppState;
use crate::models::{Order, OrderRequest};
use chrono::{DateTime, Utc};


pub async fn list_orders(
    State(state): State<AppState>,
    user: AuthUser
) -> AppResult<Json<Vec<Order>>>{
    todo!()
}