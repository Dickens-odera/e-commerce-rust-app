use std::sync::LazyLock;
use sqlx::AssertSqlSafe;
use axum::{
    extract::{Path, Query, State},
    Json,
    http::StatusCode
};
use serde::{Serialize, Deserialize};
use rust_decimal::Decimal;
use crate::auth::AuthUser;
use crate::error::{AppError, AppResult, require};
use deadpool_redis::redis::{pipe, AsyncCommands};
use deadpool_redis::{Pool as RedisPool};

use crate::state::AppState;
use chrono::{DateTime, Utc};

#[derive(Debug, Serialize, Deserialize, sqlx::FromRow)]
pub struct Item{
    pub id: i64,
    pub vendor_id: Option<i64>,
    pub title: String,
    pub description: String,
    pub price: f64, //Option<Decimal>,
    pub availability: String,
    pub quantity: Option<i64>,
    pub created_at: DateTime<Utc>,
    pub updated_at: Option<DateTime<Utc>>
}

#[derive(Debug, Deserialize, sqlx::FromRow)]
pub struct ItemRequestInput{
    pub title: String,
    pub description: String,
    pub price: f64, //make it String and convert later
    pub quantity: i64,
    //pub qty: u64, //how many are in stock
}

#[derive(Debug, Deserialize)]
pub struct ItemUpdateRequest{
    pub title: Option<String>,
    pub description: Option<String>,
    pub price: Option<i64>,
    pub quantity: Option<i64>,
    pub availability: Option<String>,
}

impl ItemUpdateRequest{
    pub fn has_no_updates(&self) -> bool {
        let is_blank = |opt: &Option<String>| {
            opt.as_deref().map(str::trim).is_none_or(str::is_empty)
        };

        is_blank(&self.title)
            && is_blank(&self.description)
            && is_blank(&self.availability)
            && self.price.is_none()
            && self.quantity.is_none()
    }
}

pub const ITEM_COLUMNS: &str = "id, vendor_id, title, description, price, availability, created_at, updated_at, quantity"; //vendor_id, price, updated_at
pub const IN_STOCK: &str = "In Stock";
pub const OUT_OF_STOCK: &str = "Out of Stock";
pub const CACHE_TTL_SEC: u64 = 300; //5 Minutes

pub async fn create_item(
    State(state): State<AppState>,
    user: AuthUser,
    Json(payload): Json<ItemRequestInput>
) -> AppResult<(StatusCode, Json<Item>)>{
    user.require_admin_or_vendor()?;

    require(&payload.title, "Title")?;
    require(&payload.description, "Description")?;
    require(&payload.price.to_string(), "Price")?;

    //what we are inserting [vendor_id, title, description, price, availability->[In Stock, Out of Stock]]
    //return a union linking item to vendor or the admin user the item(product) belongs to
    //create a redis cache for the new item created with TTL

    let item: Item = sqlx::query_as::<_, Item>(AssertSqlSafe(
        format!(
            "INSERT INTO items(vendor_id, title, description, price, availability, quantity) \
            VALUES($1, $2, $3, $4, $5, $6)
            RETURNING {ITEM_COLUMNS}"
        )
    ))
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
    if let Ok(mut conn) = state.redis.get().await{
        if let Ok(serialized_item) = serde_json::to_string(&item) {
            let _: Result<(), _> = conn.set_ex(&cache_key, serialized_item, CACHE_TTL_SEC).await;
        }
    }

    //delete the cached products list key "items::all" so that we don't get stale data on next call
    invalidate_products_cache(&state.redis, None).await;

    Ok((StatusCode::CREATED, Json(item)))
}

pub async fn list_items(
    State(state): State<AppState>,
    user: AuthUser,
)-> AppResult<Json<Vec<Item>>>{
    let cache_key: String = format!("items:all");

    //cache-aside approach
    if let Ok(mut conn) = state.redis.get().await{
        if let Ok(Some(cached_json)) = conn.get::<_, Option<String>>(&cache_key).await{
            if let Ok(items) = serde_json::from_str::<Vec<Item>>(&cached_json){
                return Ok(Json(items))
            }
        }
    }

    let items = sqlx::query_as::<_, Item>(AssertSqlSafe(format!(
        "SELECT {} FROM items ORDER BY created_at DESC",
        ITEM_COLUMNS
    )))
        .fetch_all(&state.db)
        .await?;

    if let Ok(mut conn) = state.redis.get().await{
        if let Ok(json_str) = serde_json::to_string(&items){
            let _: Result<(), _> = conn.set_ex(cache_key, json_str, CACHE_TTL_SEC).await;
        }
    }

    Ok(Json(items))
}

pub async fn get_item_by_id(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<i64>
) -> AppResult<Json<Item>>{
    user.require_self_or_admin(user.user_id)?;
    let cache_key: String = format!("item:{}", id);
    
    //cache-aside approach, get the redis cache first if miss, get from postgres db
    if let Ok(mut conn) = state.redis.get().await {
        if let Ok(Some(cached_json)) = conn.get::<_, Option<String>>(&cache_key).await {
            if let Ok(item) = serde_json::from_str::<Item>(&cached_json){
                return Ok(Json(item))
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
        if let Ok(json_str) = serde_json::to_string(&item){
            let _: Result<(),_> = conn.set_ex(&cache_key, json_str, CACHE_TTL_SEC).await;
        }
    }

    Ok(Json(item))
}

pub async fn delete_item(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<i64>
) -> AppResult<StatusCode> {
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

    Ok(StatusCode::NO_CONTENT)
}

pub async fn update_item(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    user: AuthUser,
    Json(payload): Json<ItemUpdateRequest>
) -> AppResult<StatusCode>{
    //if all fields are missing or blank
    if payload.has_no_updates() {
        return Err(AppError::BadRequest("Missing fields for product update".to_string()));
    }

    // Initialized once on first call; reused as &'static str with zero per-request allocations
    static UPDATE_QUERY: LazyLock<String> = LazyLock::new(|| {
        format!(
            "UPDATE items 
                SET title = COALESCE(NULLIF(TRIM($1), ''), title),
                    description = COALESCE(NULLIF(TRIM($2), ''), description),
                    quantity = COALESCE($3, quantity),
                    price = COALESCE($4, price),
                    availability = COALESCE(NULLIF(TRIM($5), ''), availability),
                    updated_at = NOW() 
                WHERE id = $6 AND (vendor_id = $7 OR $8 = 'admin')
                RETURNING {ITEM_COLUMNS}"
        )
    });
    
    let product = sqlx::query_as::<_, Item>(UPDATE_QUERY.as_str())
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
    if let Ok(json_str) = serde_json::to_string(&product){
        if let Ok(mut conn) = state.redis.get().await {
            let cache_key: String = format!("item:{}", id);
            let _: Result<(), _> = pipe()
                .del("items::all")
                .ignore()
                .set_ex(&cache_key, json_str, CACHE_TTL_SEC)
                .ignore()
                .query_async(&mut *conn)
                .await;
        }
    }

    Ok(StatusCode::OK)
}

pub async fn invalidate_products_cache(redis: &RedisPool, item_id: Option<i64>){
    let Ok(mut conn) =  redis.get().await else {
        return;
    };

    if let Some(id) = item_id {
        let item_key: String = format!("item:{id}");
        let _: Result<(), _> = conn.del(&["items::all", item_key.as_str()]).await;
    }else {
        let _: Result<(),_> = conn.del("items::all").await;
    }
}