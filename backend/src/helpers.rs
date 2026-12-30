use deadpool_redis::Pool as RedisPool;

use crate::auth::AuthUser;
use crate::error::{AppError, AppResult};
use crate::models::{OrderDetails, ProductCategory};

use crate::constants::CACHE_TTL_SEC;

pub async fn sync_order_cache(redis: &RedisPool, order: &OrderDetails) {
    match redis.get().await {
        Ok(mut conn) => {
            let order_cache_key = format!("orders:{}", order.id);
            let mut keys_to_del = vec![
                "orders:all".to_string(),
                "items:all".to_string(),
                format!("items:{}", order.item.id),
                format!("orders:customer:{}", order.customer.id),
            ];

            if let Some(vendor) = &order.item.vendor {
                keys_to_del.push(format!("orders:vendor:{}", vendor.id));
            }

            let mut p = redis::pipe();
            p.del(&keys_to_del).ignore();

            match serde_json::to_string(order) {
                Ok(json_str) => {
                    p.set_ex(&order_cache_key, json_str, CACHE_TTL_SEC).ignore();
                }
                Err(err) => {
                    tracing::warn!(
                        "Failed to serialize order {} for cache: {:?}",
                        order.id,
                        err
                    );
                    p.del(&order_cache_key).ignore();
                }
            }

            if let Err(err) = p.query_async::<()>(&mut *conn).await {
                tracing::error!("Redis pipeline failed for order {}: {:?}", order.id, err);
            }
        }
        Err(err) => {
            tracing::error!(
                "Failed to acquire Redis connection for order {}: {:?}",
                order.id,
                err
            );
        }
    }
}

pub async fn sync_category_cache(redis: &RedisPool, category: &ProductCategory) {
    match redis.get().await {
        Ok(mut conn) => {
            let category_cache_key = format!("categories:{}", category.id);
            let mut p = redis::pipe();

            p.del("categories:all").ignore();

            match serde_json::to_string(category) {
                Ok(json_str) => {
                    p.set_ex(&category_cache_key, json_str, CACHE_TTL_SEC)
                        .ignore();
                }
                Err(err) => {
                    tracing::warn!(
                        "Failed to serialize category {} for cache: {:?}",
                        category.id,
                        err
                    );
                    p.del(&category_cache_key).ignore();
                }
            }

            if let Err(err) = p.query_async::<()>(&mut *conn).await {
                tracing::error!(
                    "Redis pipeline failed for category {}: {:?}",
                    category.id,
                    err
                );
            }
        }
        Err(err) => {
            tracing::error!(
                "Failed to acquire Redis connection for category {}: {:?}",
                category.id,
                err
            );
        }
    }
}

pub fn ensure_can_view_order(user: &AuthUser, order: &OrderDetails) -> AppResult<()> {
    let is_admin = user.role == "admin";
    let is_customer = order.customer.id == user.user_id;
    let is_vendor = order
        .item
        .vendor
        .as_ref()
        .is_some_and(|v| v.id == user.user_id);

    if is_admin || is_customer || is_vendor {
        Ok(())
    } else {
        Err(AppError::Forbidden)
    }
}
