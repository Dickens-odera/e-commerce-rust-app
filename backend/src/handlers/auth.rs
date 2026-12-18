//user authenticatioon, login, sign up, update profile
use axum::{extract::State, http::StatusCode, Json};

//convert to and fron Json
use serde::{Deserialize, Serialize};

//for the 2 queries that use the USER_COLUMNS constant
use sqlx::AssertSqlSafe;

//app crates and tools
use crate::auth::{AuthUser, create_token, hash_password, verify_password};
use crate::error::{require, AppError, AppResult};
use crate::handlers::users::{User, USER_COLUMNS};
use crate::state::AppState;

//what the login form sends
#[derive(Deserialize)]
pub struct LoginIput{
    pub email: String,
    pub password: String,
}

//Send as JSON
#[derive(Serialize)]
//what a successful login sends back
pub struct LoginResponse{
    pub token: String,
    //who the user is
    pub user: User,
}

#[derive(sqlx::FromRow)]
//what login needs to check the password
struct UserWithHash {
    id: i64,
    role: String,
    password_hash: String,
}

//Read from JSON    
#[derive(Deserialize)]
pub struct ChangePasswordInput{
    pub current_password: String,
    pub new_password: String,
}

#[derive(Deserialize)]
pub struct NameUpdateInput{
    pub name: String,
}

//POST /api/auth/login/
//GET /api/auth/me
//PUT /api/auth/me
//PUT /api/auth/password

pub async fn login(
    State(state): State<AppState>,
    Json(payload): Json<LoginIput>
) -> AppResult<Json<LoginResponse>>{
    let email = payload.email.trim().to_lowercase();

    let found = sqlx::query_as::<_, UserWithHash>(
        "SELECT id, role, password_hash FROM users WHERE email = $1",
    ).bind(&email)
    .fetch_optional(&state.db)
    .await?;

    let found = match found{
        //user exists and password matches
        Some(existing_user) if verify_password(&payload.password, &existing_user.password_hash) => existing_user,

        //anything else
        _ => return Err(AppError::BadRequest("Incorrect email or passord".into()))
    };

    //create an authentication token for this user
    let token = create_token(found.id, &found.role, &state.jwt_secret)?;

    //load their public details
    let user = find_user(&state, found.id).await?;

    Ok(Json(LoginResponse { 
        token, 
        user 
    }))

}

pub async fn me(
    State(state): State<AppState>,
    user: AuthUser
)-> AppResult<Json<User>>{
    //look up the signed-in user and get their details
    Ok(Json(find_user(&state, user.user_id).await?))
}

pub async  fn update_name(
    State(state): State<AppState>,
    user: AuthUser,
    Json(payload): Json<NameUpdateInput>
)-> AppResult<Json<User>>{
    require(&payload.name, "Name")?;

    let updated = sqlx::query_as::<_, User>(AssertSqlSafe(format!(
        "UPDATE users SET name = $1 WHERE is = $2 RETURNING {USER_COLUMNS}"
    )))
        .bind(payload.name.trim())
        .bind(user.user_id)
        .fetch_one(&state.db)
        .await?;

        Ok(Json(updated))

}

pub async fn change_password(
    State(state): State<AppState>,
    user: AuthUser,
    Json(input): Json<ChangePasswordInput>
) -> AppResult<StatusCode>{
    if input.new_password.len() < 8 {
        return Err(AppError::BadRequest("New password must be at least 8 characters".into()));
    }

    let current_hash: String = sqlx::query_scalar("SELECT password_hash FROM users WHERE id = $1")
        .bind(user.user_id)
        .fetch_one(&state.db)
        .await?;

    if !verify_password(&input.current_password, &current_hash){
        return Err(AppError::BadRequest("Current password is incorrect".into()));
    }

    //save the new hashed password
    sqlx::query("UPDATE users SET password_hash = $1 WHERE id = $2")
        .bind(hash_password(&input.new_password)?)
        .bind(user.user_id)
        .execute(&state.db)
        .await?;

    Ok(StatusCode::NO_CONTENT)

}

async fn find_user(
    state: &AppState,
    id: i64
)-> AppResult<User>{
    sqlx::query_as::<_,User>(AssertSqlSafe(format!(
        "SELECT {USER_COLUMNS} FROM users WHERE id = $1"
    )))
        .bind(id)
        .fetch_optional(&state.db)
        .await?
        .ok_or(AppError::Unauthorized) //an invalid token is unauthorized
}