use axum::{extract::State, http::StatusCode};
use axum_extra::extract::CookieJar;
use sqlx::AssertSqlSafe;
use time::{Duration, OffsetDateTime};
use utoipa_axum::{router::OpenApiRouter, routes};
use uuid::Uuid;

use crate::auth::{
    AuthUser, build_refresh_cookie, clear_refresh_cookie, create_access_token,
    generate_refresh_token, hash_password, hash_refresh_token, verify_password,
};

use crate::constants::{
    CACHE_TTL_SEC, REFRESH_COOKIE_NAME, REFRESH_TOKEN_DAYS, ROLE_CUSTOMER, USER_COLUMNS,
};
use crate::queries::USER_REGISTRATION_QUERY;

use crate::error::{
    AppError, AppJson, AppResult, ConflictErrorResponse, ErrorResponse, InternalErrorResponse,
    UnauthorizedErrorResponse, ValidatedJson, ValidationErrorResponse, require,
};

use crate::models::{
    ChangePasswordInput, EmailVerificationRequest, LoginIput, LoginResponse, NameUpdateInput, User,
    UserSignUpRequest,
};
use crate::response::{ApiResponse, EmptyResponse};
use crate::state::AppState;

#[derive(sqlx::FromRow)]
struct AuthLookup {
    id: i64,
    role: String,
    password_hash: String,
    token_version: i32,
}

#[derive(sqlx::FromRow)]
struct RefreshTokenRow {
    id: i64,
    user_id: i64,
    family_id: Uuid,
    expires_at: OffsetDateTime,
    revoked_at: Option<OffsetDateTime>,
}

async fn issue_session(
    state: &AppState,
    jar: CookieJar,
    user_id: i64,
    role: &str,
    token_version: i32,
) -> AppResult<(CookieJar, String)> {
    let access_token = create_access_token(user_id, role, token_version, &state.jwt_secret)?;
    let (raw_refresh, refresh_hash) = generate_refresh_token();
    let expires_at = OffsetDateTime::now_utc() + Duration::days(REFRESH_TOKEN_DAYS);

    sqlx::query(
        "INSERT INTO refresh_tokens (user_id, family_id, token_hash, expires_at)
         VALUES ($1, $2, $3, $4)",
    )
    .bind(user_id)
    .bind(Uuid::new_v4())
    .bind(&refresh_hash)
    .bind(expires_at)
    .execute(&state.db)
    .await?;

    let jar = jar.add(build_refresh_cookie(raw_refresh, state.is_prod));
    Ok((jar, access_token))
}

#[utoipa::path(
    post,
    path = "/auth/login",
    tag = "Auth",
    request_body = LoginIput,
    responses(
        (status = 200, description = "Login successful (sets HTTP-only refresh cookie and returns access token)", body = ApiResponse<LoginResponse>),
        (status = 400, description = "Incorrect email or password", body = ErrorResponse),
        (status = 500, description = "Internal server error", body = InternalErrorResponse)
    )
)]
pub async fn login(
    State(state): State<AppState>,
    jar: CookieJar,
    AppJson(payload): AppJson<LoginIput>,
) -> AppResult<(CookieJar, ApiResponse<LoginResponse>)> {
    let email = payload.email.trim().to_lowercase();

    let found = sqlx::query_as::<_, AuthLookup>(
        "SELECT id, role, password_hash, token_version FROM users WHERE email = $1",
    )
    .bind(&email)
    .fetch_optional(&state.db)
    .await?;

    let found = match found {
        Some(existing_user) if verify_password(&payload.password, &existing_user.password_hash) => {
            existing_user
        }
        _ => return Err(AppError::BadRequest("Incorrect email or password".into())),
    };

    let (jar, token) =
        issue_session(&state, jar, found.id, &found.role, found.token_version).await?;
    let user = find_user(&state, found.id).await?;

    Ok((
        jar,
        ApiResponse::ok("Login successful", LoginResponse { token, user }),
    ))
}

#[utoipa::path(
    post,
    path = "/auth/refresh",
    tag = "Auth",
    responses(
        (status = 200, description = "Token refreshed (rotates refresh cookie and returns new access token)", body = ApiResponse<LoginResponse>),
        (status = 401, description = "Missing, expired, or revoked refresh token cookie", body = UnauthorizedErrorResponse),
        (status = 500, description = "Internal server error", body = InternalErrorResponse)
    )
)]
pub async fn refresh(
    State(state): State<AppState>,
    jar: CookieJar,
) -> AppResult<(CookieJar, ApiResponse<LoginResponse>)> {
    let raw_token = jar
        .get(REFRESH_COOKIE_NAME)
        .map(|c| c.value().to_string())
        .ok_or(AppError::Unauthorized)?;

    let token_hash = hash_refresh_token(&raw_token);
    let mut tx = state.db.begin().await?;

    let record = sqlx::query_as::<_, RefreshTokenRow>(
        "SELECT id, user_id, family_id, expires_at, revoked_at
         FROM refresh_tokens
         WHERE token_hash = $1
         FOR UPDATE",
    )
    .bind(&token_hash)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(AppError::Unauthorized)?;

    if record.revoked_at.is_some() {
        sqlx::query(
            "UPDATE refresh_tokens SET revoked_at = NOW()
             WHERE family_id = $1 AND revoked_at IS NULL",
        )
        .bind(record.family_id)
        .execute(&mut *tx)
        .await?;

        tx.commit().await?;
        return Err(AppError::Unauthorized);
    }

    if record.expires_at <= OffsetDateTime::now_utc() {
        return Err(AppError::Unauthorized);
    }

    sqlx::query("UPDATE refresh_tokens SET revoked_at = NOW() WHERE id = $1")
        .bind(record.id)
        .execute(&mut *tx)
        .await?;

    let (new_raw_refresh, new_refresh_hash) = generate_refresh_token();
    let new_expires_at = OffsetDateTime::now_utc() + Duration::days(REFRESH_TOKEN_DAYS);

    sqlx::query(
        "INSERT INTO refresh_tokens (user_id, family_id, token_hash, expires_at)
         VALUES ($1, $2, $3, $4)",
    )
    .bind(record.user_id)
    .bind(record.family_id)
    .bind(&new_refresh_hash)
    .bind(new_expires_at)
    .execute(&mut *tx)
    .await?;

    let (role, token_version): (String, i32) =
        sqlx::query_as("SELECT role, token_version FROM users WHERE id = $1")
            .bind(record.user_id)
            .fetch_one(&mut *tx)
            .await?;

    tx.commit().await?;

    let user = find_user(&state, record.user_id).await?;
    let token = create_access_token(user.id, &role, token_version, &state.jwt_secret)?;
    let jar = jar.add(build_refresh_cookie(new_raw_refresh, state.is_prod));

    Ok((
        jar,
        ApiResponse::ok("Token refreshed", LoginResponse { token, user }),
    ))
}

#[utoipa::path(
    post,
    path = "/auth/logout",
    tag = "Auth",
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "Logged out successfully (revokes token family and clears refresh cookie)", body = EmptyResponse),
        (status = 401, description = "Unauthorized", body = UnauthorizedErrorResponse),
        (status = 500, description = "Internal server error", body = InternalErrorResponse)
    )
)]
pub async fn logout(
    State(state): State<AppState>,
    user: AuthUser,
    jar: CookieJar,
) -> AppResult<(CookieJar, ApiResponse<()>)> {
    if let Some(cookie) = jar.get(REFRESH_COOKIE_NAME) {
        let token_hash = hash_refresh_token(cookie.value());

        sqlx::query(
            "UPDATE refresh_tokens SET revoked_at = NOW()
             WHERE family_id = (
                 SELECT family_id FROM refresh_tokens WHERE token_hash = $1
             ) AND revoked_at IS NULL",
        )
        .bind(&token_hash)
        .execute(&state.db)
        .await?;
    }

    if let Ok(mut conn) = state.redis.get().await {
        let _: () = redis::pipe()
            .del(format!("users:{}", user.user_id))
            .ignore()
            .query_async(&mut *conn)
            .await
            .unwrap_or(());
    }

    let jar = jar.add(clear_refresh_cookie(state.is_prod));
    Ok((
        jar,
        ApiResponse::empty(StatusCode::OK, "Logged out successfully"),
    ))
}

#[utoipa::path(
    post,
    path = "/auth/register",
    tag = "Auth",
    request_body = UserSignUpRequest,
    responses(
        (status = 201, description = "Account created successfully", body = ApiResponse<LoginResponse>),
        (status = 400, description = "Malformed JSON payload", body = ErrorResponse),
        (status = 409, description = "Email or phone already registered", body = ConflictErrorResponse),
        (status = 422, description = "Validation failed", body = ValidationErrorResponse),
        (status = 500, description = "Internal server error", body = InternalErrorResponse)
    )
)]
pub async fn register_with_auto_login(
    State(state): State<AppState>,
    jar: CookieJar,
    ValidatedJson(payload): ValidatedJson<UserSignUpRequest>,
) -> AppResult<(CookieJar, ApiResponse<LoginResponse>)> {
    let user = sqlx::query_as::<_, User>(AssertSqlSafe(USER_REGISTRATION_QUERY.as_str()))
        .bind(payload.name.trim())
        .bind(payload.email.trim().to_lowercase())
        .bind(payload.phone.trim())
        .bind(hash_password(&payload.password_confirmation)?)
        .fetch_one(&state.db)
        .await?;

    let (jar, token) = issue_session(&state, jar, user.id, ROLE_CUSTOMER, 1).await?;

    if let Ok(mut conn) = state.redis.get().await {
        let mut p = redis::pipe();
        p.del("users:all").ignore();
        p.set_ex(format!("user_ver:{}", user.id), 1_i32, CACHE_TTL_SEC)
            .ignore();

        if let Ok(json_str) = serde_json::to_string(&user) {
            let user_cache_key = format!("users:{}", user.id);
            p.set_ex(&user_cache_key, json_str, CACHE_TTL_SEC).ignore();
        }

        let _ = p.query_async::<()>(&mut *conn).await;
    }

    Ok((
        jar,
        ApiResponse::created(
            "Account created successfully",
            LoginResponse { token, user },
        ),
    ))
}

pub async fn register_with_email_verification(
    State(_state): State<AppState>,
    AppJson(_payload): AppJson<UserSignUpRequest>,
) -> AppResult<ApiResponse<User>> {
    todo!()
}

pub async fn send_email_verification_request(
    State(_state): State<AppState>,
    AppJson(_payload): AppJson<EmailVerificationRequest>,
) -> AppResult<ApiResponse<()>> {
    todo!()
}

pub async fn verify_email() {}

#[utoipa::path(
    get,
    path = "/auth/me",
    tag = "Auth",
    security(("bearer_auth" = [])),
    responses(
        (status = 200, description = "User profile retrieved successfully", body = ApiResponse<User>),
        (status = 401, description = "Unauthorized", body = UnauthorizedErrorResponse),
        (status = 500, description = "Internal server error", body = InternalErrorResponse)
    )
)]
pub async fn me(State(state): State<AppState>, user: AuthUser) -> AppResult<ApiResponse<User>> {
    let current_user = find_user(&state, user.user_id).await?;
    Ok(ApiResponse::ok(
        "User profile retrieved successfully",
        current_user,
    ))
}

#[utoipa::path(
    put,
    path = "/auth/me",
    tag = "Auth",
    security(("bearer_auth" = [])),
    request_body = NameUpdateInput,
    responses(
        (status = 200, description = "User profile name updated successfully", body = ApiResponse<User>),
        (status = 400, description = "Malformed JSON payload", body = ErrorResponse),
        (status = 401, description = "Unauthorized", body = UnauthorizedErrorResponse),
        (status = 422, description = "Validation failed (Name is required)", body = ValidationErrorResponse),
        (status = 500, description = "Internal server error", body = InternalErrorResponse)
    )
)]
pub async fn update_name(
    State(state): State<AppState>,
    user: AuthUser,
    AppJson(payload): AppJson<NameUpdateInput>,
) -> AppResult<ApiResponse<User>> {
    require(&payload.name, "Name")?;

    let updated = sqlx::query_as::<_, User>(AssertSqlSafe(format!(
        "UPDATE users SET name = $1 WHERE id = $2 RETURNING {USER_COLUMNS}"
    )))
    .bind(payload.name.trim())
    .bind(user.user_id)
    .fetch_one(&state.db)
    .await?;

    Ok(ApiResponse::ok(
        "User profile name updated successfully",
        updated,
    ))
}

#[utoipa::path(
    patch,
    path = "/auth/password",
    tag = "Auth",
    security(("bearer_auth" = [])),
    request_body = ChangePasswordInput,
    responses(
        (status = 200, description = "Password changed successfully (revokes active sessions and clears refresh cookie)", body = EmptyResponse),
        (status = 400, description = "Current password is incorrect or new password is under 8 characters", body = ErrorResponse),
        (status = 401, description = "Unauthorized", body = UnauthorizedErrorResponse),
        (status = 500, description = "Internal server error", body = InternalErrorResponse)
    )
)]
pub async fn change_password(
    State(state): State<AppState>,
    user: AuthUser,
    jar: CookieJar,
    AppJson(input): AppJson<ChangePasswordInput>,
) -> AppResult<(CookieJar, ApiResponse<()>)> {
    if input.new_password.len() < 8 {
        return Err(AppError::BadRequest(
            "New password must be at least 8 characters".into(),
        ));
    }

    let mut tx = state.db.begin().await?;

    let current_hash: String =
        sqlx::query_scalar("SELECT password_hash FROM users WHERE id = $1 FOR UPDATE")
            .bind(user.user_id)
            .fetch_one(&mut *tx)
            .await?;

    if !verify_password(&input.current_password, &current_hash) {
        return Err(AppError::BadRequest("Current password is incorrect".into()));
    }

    let new_version: i32 = sqlx::query_scalar(
        "UPDATE users
         SET password_hash = $1, token_version = token_version + 1
         WHERE id = $2
         RETURNING token_version",
    )
    .bind(hash_password(&input.new_password)?)
    .bind(user.user_id)
    .fetch_one(&mut *tx)
    .await?;

    sqlx::query(
        "UPDATE refresh_tokens SET revoked_at = NOW()
         WHERE user_id = $1 AND revoked_at IS NULL",
    )
    .bind(user.user_id)
    .execute(&mut *tx)
    .await?;

    tx.commit().await?;

    if let Ok(mut conn) = state.redis.get().await {
        let _: () = redis::pipe()
            .set_ex(
                format!("user_ver:{}", user.user_id),
                new_version,
                CACHE_TTL_SEC,
            )
            .ignore()
            .del(format!("users:{}", user.user_id))
            .ignore()
            .query_async(&mut *conn)
            .await
            .unwrap_or(());
    }

    let jar = jar.add(clear_refresh_cookie(state.is_prod));
    Ok((
        jar,
        ApiResponse::empty(StatusCode::OK, "Password changed successfully"),
    ))
}

pub fn router() -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .routes(routes!(login))
        .routes(routes!(refresh))
        .routes(routes!(logout))
        .routes(routes!(me, update_name))
        .routes(routes!(change_password))
        .routes(routes!(register_with_auto_login))
}

async fn find_user(state: &AppState, id: i64) -> AppResult<User> {
    sqlx::query_as::<_, User>(AssertSqlSafe(format!(
        "SELECT {USER_COLUMNS} FROM users WHERE id = $1"
    )))
    .bind(id)
    .fetch_optional(&state.db)
    .await?
    .ok_or(AppError::Unauthorized)
}
