use sqlx::PgPool;
use deadpool_redis::{Pool as RedisPool};

#[derive(Clone)]
pub struct AppState{
    pub db: PgPool,
    pub jwt_secret: String,
    pub redis: RedisPool
}