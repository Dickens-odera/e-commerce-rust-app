use deadpool_redis::{Pool as RedisPool};
use crate::models::OrderDetails;
use crate::constants::{CACHE_TTL_SEC};

pub async fn sync_order_cache(
    redis: &RedisPool,
    order: &OrderDetails,
) {
    match redis.get().await {
        Ok(mut conn) => {
            let order_cache_key = format!("orders:{}", order.id);
            let item_cache_key = format!("items:{}", order.item.id);

            let mut p = redis::pipe();
            p.del(&["orders:all", "items:all", &item_cache_key]).ignore();

            match serde_json::to_string(order) {
                Ok(json_str) => {
                    p.set_ex(&order_cache_key, json_str, CACHE_TTL_SEC).ignore();
                }
                Err(err) => {
                    tracing::warn!("Failed to serialize order {} for cache: {:?}", order.id, err);
                    p.del(&order_cache_key).ignore();
                }
            }

            if let Err(err) = p.query_async::<()>(&mut *conn).await {
                tracing::error!("Redis pipeline failed for order {}: {:?}", order.id, err);
            }
        }
        Err(err) => {
            tracing::error!("Failed to acquire Redis connection for order {}: {:?}", order.id, err);
        }
    }
}
