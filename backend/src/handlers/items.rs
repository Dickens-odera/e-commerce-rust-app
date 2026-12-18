use sqlx::AssertSqlSafe;
use axum::{
    extract::{Path, Query, State},
    Json,
    http::StatusCode
};
use serde::{Serialize, Deserialize};
use rust_decimal::Decimal;
use crate::auth::AuthUser;
use crate::error::{AppError, AppResult};

use crate::state::AppState;
use chrono::{DateTime, Utc};

#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct Item{
    pub id: i64,
    pub vendor_id: Option<i64>,
    pub title: String,
    pub description: String,
    pub price: f64, //Option<Decimal>,
    pub availability: String,
    pub created_at: DateTime<Utc>,
    pub updated_at: Option<DateTime<Utc>>
}

pub const ITEM_COLUMNS: &str = "id, vendor_id, title, description, price, availability, created_at, updated_at"; //vendor_id, price, updated_at

pub async fn list_items(
    State(state): State<AppState>,
    _user: AuthUser,
)-> AppResult<Json<Vec<Item>>>{
    let items = sqlx::query_as::<_, Item>(AssertSqlSafe(format!(
        "SELECT {} FROM items ORDER BY created_at DESC",
        ITEM_COLUMNS
    )))
        .fetch_all(&state.db)
        .await?;

    Ok(Json(items))
}

pub async fn get_item_by_id(
    State(state): State<AppState>,
    _user: AuthUser,
    Path(id): Path<i64>
) -> AppResult<Json<Item>>{
    _user.require_self_or_admin(_user.user_id)?;
    let item = sqlx::query_as::<_, Item>(AssertSqlSafe(format!(
        "SELECT {ITEM_COLUMNS} FROM items WHERE id = $1"
    )))
        .bind(id)
        .fetch_optional(&state.db)
        .await?
        .ok_or_else(|| AppError::NotFound("Item".into()))?;

    Ok(Json(item))
}