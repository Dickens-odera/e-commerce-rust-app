use argon2::{
    password_hash::{phc::PasswordHash, PasswordHasher, PasswordVerifier},
    Argon2,
};
use axum::{extract::FromRequestParts, http::request::Parts};
use axum_extra::extract::cookie::{Cookie, SameSite};
use chrono::{Duration, Utc};
use deadpool_redis::redis::AsyncCommands;
use jsonwebtoken::{decode, encode, DecodingKey, EncodingKey, Header, Validation};
use rand::{distr::Alphanumeric, Rng};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use sqlx::PgPool;
use time::Duration as TimeDuration;

use crate::config::Config;
use crate::error::{AppError, AppResult};
use crate::state::AppState;

use crate::constants::{
    CACHE_TTL_SEC, 
    JWT_ALGORITHM, 
    ACCESS_TOKEN_MINUTES, 
    REFRESH_TOKEN_DAYS, 
    REFRESH_COOKIE_NAME, 
    AUTH_COOKIE_PATH
};

#[derive(Debug, Serialize, Deserialize)]
struct Claims {
    sub: i64,
    role: String,
    token_version: i32,
    exp: usize,
}

pub fn hash_password(password: &str) -> AppResult<String> {
    Argon2::default()
        .hash_password(password.as_bytes())
        .map(|hash| hash.to_string())
        .map_err(|e| AppError::Internal(e.to_string()))
}

pub fn verify_password(password: &str, stored_hash: &str) -> bool {
    match PasswordHash::new(stored_hash) {
        Ok(parsed) => Argon2::default()
            .verify_password(password.as_bytes(), &parsed)
            .is_ok(),
        Err(_) => false,
    }
}

pub fn create_access_token(
    user_id: i64,
    role: &str,
    token_version: i32,
    secret: &str,
) -> AppResult<String> {
    let expires = Utc::now() + Duration::minutes(ACCESS_TOKEN_MINUTES);

    let claims = Claims {
        sub: user_id,
        role: role.to_string(),
        token_version,
        exp: expires.timestamp() as usize,
    };

    let key = EncodingKey::from_secret(secret.as_bytes())
        .map_err(|e| AppError::Internal(e.to_string()))?;

    encode(&Header::new(JWT_ALGORITHM), &claims, &key)
        .map_err(|e| AppError::Internal(e.to_string()))
}

pub fn generate_refresh_token() -> (String, String) {
    let raw: String = rand::rng()
        .sample_iter(&Alphanumeric)
        .take(64)
        .map(char::from)
        .collect();

    let hash = hash_refresh_token(&raw);
    (raw, hash)
}

pub fn hash_refresh_token(raw_token: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(raw_token.as_bytes());
    hex::encode(hasher.finalize())
}

pub fn build_refresh_cookie(raw_token: String, is_prod: bool) -> Cookie<'static> {
    Cookie::build((REFRESH_COOKIE_NAME, raw_token))
        .http_only(true)
        .secure(is_prod)
        .same_site(SameSite::Strict)
        .path(AUTH_COOKIE_PATH)
        .max_age(TimeDuration::days(REFRESH_TOKEN_DAYS))
        .build()
}

pub fn clear_refresh_cookie(is_prod: bool) -> Cookie<'static> {
    Cookie::build((REFRESH_COOKIE_NAME, ""))
        .http_only(true)
        .secure(is_prod)
        .same_site(SameSite::Strict)
        .path(AUTH_COOKIE_PATH)
        .max_age(TimeDuration::ZERO)
        .build()
}

async fn get_current_token_version(state: &AppState, user_id: i64) -> AppResult<i32> {
    let version_key = format!("user_ver:{user_id}");

    if let Ok(mut conn) = state.redis.get().await {
        if let Ok(Some(version)) = conn.get::<_, Option<i32>>(&version_key).await {
            return Ok(version);
        }
    }

    let version: i32 = sqlx::query_scalar("SELECT token_version FROM users WHERE id = $1")
        .bind(user_id)
        .fetch_optional(&state.db)
        .await?
        .ok_or(AppError::Unauthorized)?;

    if let Ok(mut conn) = state.redis.get().await {
        let _: () = conn
            .set_ex(&version_key, version, CACHE_TTL_SEC)
            .await
            .unwrap_or(());
    }

    Ok(version)
}

pub struct AuthUser {
    pub user_id: i64,
    pub role: String,
}

impl AuthUser {
    pub fn require_admin(&self) -> AppResult<()> {
        if self.role != "admin" {
            return Err(AppError::Forbidden);
        }
        Ok(())
    }

    pub fn require_self_or_admin(&self, owner_id: i64) -> AppResult<()> {
        if self.role == "admin" || self.user_id == owner_id {
            Ok(())
        } else {
            Err(AppError::Forbidden)
        }
    }

    pub fn require_admin_or_vendor(&self) -> AppResult<()> {
        if self.role == "admin" || self.role == "vendor" {
            Ok(())
        } else {
            Err(AppError::Forbidden)
        }
    }
}

impl FromRequestParts<AppState> for AuthUser {
    type Rejection = AppError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        let token = parts
            .headers
            .get("Authorization")
            .and_then(|value| value.to_str().ok())
            .and_then(|value| value.strip_prefix("Bearer "))
            .ok_or(AppError::Unauthorized)?;

        let key = DecodingKey::from_secret(state.jwt_secret.as_bytes())
            .map_err(|e| AppError::Internal(e.to_string()))?;

        let validation = Validation::new(JWT_ALGORITHM);

        let data = decode::<Claims>(token, &key, &validation)
            .map_err(|_| AppError::Unauthorized)?;

        let current_token_version = get_current_token_version(state, data.claims.sub).await?;
        if data.claims.token_version != current_token_version {
            return Err(AppError::Unauthorized);
        }

        Ok(AuthUser {
            user_id: data.claims.sub,
            role: data.claims.role,
        })
    }
}

pub async fn create_app_admin(db: &PgPool, config: &Config) -> AppResult<()> {
    let email = config.admin_email.trim().to_ascii_lowercase();
    let exists: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM users WHERE email = $1)")
        .bind(&email)
        .fetch_one(db)
        .await?;

    if exists {
        return Ok(());
    }

    let hash = hash_password(&config.admin_password)?;

    sqlx::query(
        "INSERT INTO users (name, email, password_hash, role) VALUES ($1, $2, $3, 'admin')",
    )
    .bind(&config.admin_name)
    .bind(&email)
    .bind(&hash)
    .execute(db)
    .await?;

    tracing::info!("Created first admin user {}", &email);
    Ok(())
}
