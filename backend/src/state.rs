use deadpool_redis::Pool as RedisPool;
use sqlx::PgPool;

#[derive(Clone)]
pub struct AppState {
    pub db: PgPool,
    pub jwt_secret: String,
    pub redis: RedisPool,
    pub is_prod: bool,
    pub allowed_origins: String,
    pub prometheus_token: String,
}
