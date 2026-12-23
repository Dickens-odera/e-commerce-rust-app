use axum::{extract::State, http::StatusCode};
use sqlx::AssertSqlSafe;

use crate::auth::{AuthUser, create_token, hash_password, verify_password};
use crate::error::{require, AppError, AppResult, AppJson};
use crate::response::{ApiResponse};
use crate::state::AppState;
use crate::models::{User, LoginIput, LoginResponse, UserWithHash, NameUpdateInput, ChangePasswordInput, UserSignUpRequest, EmailVerificationRequest};
use crate::constants::{ROLE_CUSTOMER, USER_COLUMNS, USER_REGISTRATION_QUERY};

pub async fn login(
    State(state): State<AppState>,
    AppJson(payload): AppJson<LoginIput>
) -> AppResult<ApiResponse<LoginResponse>>{
    let email = payload.email.trim().to_lowercase();

    let found = sqlx::query_as::<_, UserWithHash>(
        "SELECT id, role, password_hash FROM users WHERE email = $1",
    ).bind(&email)
    .fetch_optional(&state.db)
    .await?;

    let found: UserWithHash = match found{
        //user exists and password matches
        Some(existing_user) if verify_password(&payload.password, &existing_user.password_hash) => existing_user,

        //anything else
        _ => return Err(AppError::BadRequest("Incorrect email or passord".into()))
    };

    //create an authentication token for this user
    let token: String = create_token(found.id, &found.role, &state.jwt_secret)?;

    //load their public details
    let user = find_user(&state, found.id).await?;

    Ok(ApiResponse::ok(
        "Login successful",
        LoginResponse { token, user },
    ))

}

pub async fn register_with_auto_login(
    State(state): State<AppState>,
    AppJson(payload): AppJson<UserSignUpRequest>
)-> AppResult<ApiResponse<LoginResponse>> {
    require(&payload.name, "Name")?;
    require(&payload.email, "Email")?;
    require(&payload.password, "Passsword")?;
    require(&payload.password_confirmation, "Password Confirmation")?;

    if payload.password.trim().len() > 8 {
        return Err(AppError::BadRequest("Password must be at least 8 characters".to_string()));
    }

    if payload.password.trim() != payload.password_confirmation.trim() {
        return Err(AppError::BadRequest("Passwords do not match".to_string()));
    }

    let user = sqlx::query_as::<_, User>(AssertSqlSafe(USER_REGISTRATION_QUERY.as_str()))
        .bind(&payload.name.trim())
        .bind(&payload.email.trim().to_lowercase())
        .bind(payload.phone.trim())
        .bind(hash_password(&payload.password_confirmation)?)
        .fetch_one(&state.db)
        .await?;
    
    let token: String = create_token(user.id, ROLE_CUSTOMER, &state.jwt_secret)?;

    Ok(ApiResponse::created("Account created successfully", LoginResponse { token, user }))

}

pub async fn register_with_email_verification(
        State(state): State<AppState>,
    AppJson(payload): AppJson<UserSignUpRequest>
) -> AppResult<ApiResponse<User>>{
    //email verification before sign in
    //do not return the token here, leave that to login only after email verification
    todo!()
}

pub async fn send_email_verification_request(
    State(state): State<AppState>,
    AppJson(payload): AppJson<EmailVerificationRequest>
) -> AppResult<ApiResponse<()>>{
    todo!()
}

pub async fn verify_email() {}

pub async fn me(
    State(state): State<AppState>,
    user: AuthUser
)-> AppResult<ApiResponse<User>>{
    let current_user = find_user(&state, user.user_id).await?;
    Ok(ApiResponse::ok("User profile retrieved successfully", current_user))
}

pub async fn update_name(
    State(state): State<AppState>,
    user: AuthUser,
    AppJson(payload): AppJson<NameUpdateInput>
)-> AppResult<ApiResponse<User>>{
    require(&payload.name, "Name")?;

    let updated = sqlx::query_as::<_, User>(AssertSqlSafe(format!(
        "UPDATE users SET name = $1 WHERE is = $2 RETURNING {USER_COLUMNS}"
    )))
        .bind(payload.name.trim())
        .bind(user.user_id)
        .fetch_one(&state.db)
        .await?;

        Ok(ApiResponse::ok("User profile name updated successfully", updated))

}

pub async fn change_password(
    State(state): State<AppState>,
    user: AuthUser,
    AppJson(input): AppJson<ChangePasswordInput>
) -> AppResult<ApiResponse<()>>{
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

    Ok(ApiResponse::empty(StatusCode::OK, "Password changes successfully"))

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