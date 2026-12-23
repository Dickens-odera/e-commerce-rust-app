//main authentication file
//password hashing
//jwt tokens, issue, verify
//`AuthUser` extractor -> this is the file that tells us who is actually logged in
use sqlx::PgPool;
use argon2::{
    password_hash::{phc::PasswordHash, PasswordHasher, PasswordVerifier},
    Argon2
};
use axum::{extract::FromRequestParts, http::request::Parts};
use chrono::{Duration, Utc};
use jsonwebtoken::{decode, encode, DecodingKey, EncodingKey, Header, Validation };
use serde::{Deserialize, Serialize};

use crate::{config::Config, state::AppState};
use crate::error::{AppError, AppResult};

use crate::constants::{TOKEN_LIFETIME_HOURS, ACCESS_TOKEN_MINUTES, REFRESH_TOKEN_DAYS, REFRESH_COOKIE_NAME};


//turns a real password into a hashed value that is safe to store in db
pub fn hash_password(password: &str) -> AppResult<String>{
    Argon2::default()
        .hash_password(password.as_bytes()) //no need to provide a salt
        .map(|hash| hash.to_string())
        .map_err(|e| AppError::Internal(e.to_string()))
}

pub fn verify_password(password: &str, stored_hash: &str) -> bool {
    match PasswordHash::new(stored_hash){
        Ok(parsed) => Argon2::default()
            .verify_password(password.as_bytes(), &parsed)
            .is_ok(),
        Err(_) => false,
    }
}

#[derive(Debug, Serialize, Deserialize)]
struct Claims {
    sub: i64,
    role: String, //admin, customer or vendor
    exp: usize, //expiry
    token_version: i32,
}

//make a signed ticket for a user
pub fn create_access_token(
    user_id: i64, 
    role: &str, 
    token_version: i32,
    secret: &str
) -> AppResult<String>{
    //let expires = Utc::now() + Duration::hours(TOKEN_LIFETIME_HOURS);
    let expires = Utc::now() + Duration::minutes(ACCESS_TOKEN_MINUTES);

    let claims: Claims = Claims {
        sub: user_id,
        role: role.to_string(),
        token_version,
        exp: expires.timestamp() as usize,
    };

    let key: EncodingKey = EncodingKey::from_secret(secret.as_bytes())
        .map_err(|e| AppError::Internal(e.to_string()))?;

    encode(&Header::default(), &claims, &key)
        .map_err(|e| AppError::Internal(e.to_string()))
}

// --extractor
pub struct AuthUser{
    pub user_id: i64,
    pub role: String,
}

impl AuthUser{
    pub fn require_admin(&self) -> AppResult<()>{
        if self.role != "admin" {
           return Err(AppError::Forbidden); 
        }
        Ok(())
    }

    // admin can access anyone's data; everyone else only their own
    pub fn require_self_or_admin(&self, owner_id: i64) -> AppResult<()> {
        if self.role == "admin" || self.user_id == owner_id {
            Ok(())
        } else {
            Err(AppError::Forbidden)
        }
    }

    pub fn require_admin_or_vendor(&self) -> AppResult<()>{
        if self.role == "admin" || self.role == "vendor" {
            Ok(())
        }else{
            return Err(AppError::Forbidden)
        }
    }
}

impl FromRequestParts<AppState> for AuthUser{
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

        let data = decode::<Claims>(&token, &key, &Validation::default())
            .map_err(|_|AppError::Unauthorized)?;

        Ok(AuthUser { 
            user_id: data.claims.sub,
            role: data.claims.role,
         })
    }
}

pub async fn create_app_admin(db: &PgPool, config: &Config) -> AppResult<()>{
    let exists: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM users WHERE email = $1)")
        .bind(config.admin_email.trim().to_ascii_lowercase())
        .fetch_one(db)
        .await?;

    if exists {
        return Ok(()); // admin (or a user with this email) already exists
    }

    let hash = hash_password(&config.admin_password)?;

    sqlx::query("INSERT INTO users (name, email, password_hash, role)\
     VALUES ($1, $2, $3, 'admin')")
        .bind(&config.admin_name)
        .bind(&config.admin_email)
        .bind(&hash)
        .execute(db)
        .await?;

    tracing::info!("Created first admin user {}", &config.admin_email);
    Ok(())
}