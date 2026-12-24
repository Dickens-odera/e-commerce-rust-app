use axum::{
    extract::{Path, State},
    http::StatusCode,
};
use sqlx::AssertSqlSafe;

use crate::error::{AppError, AppJson, AppResult, one_of, require};
use crate::response::ApiResponse;

use crate::auth::{AuthUser, hash_password};
use crate::models::{NewUser, User};
use crate::state::AppState;

use crate::constants::USER_COLUMNS;

pub async fn list(
    State(state): State<AppState>,
    _user: AuthUser,
) -> AppResult<ApiResponse<Vec<User>>> {
    let users = sqlx::query_as::<_, User>(AssertSqlSafe(format!(
        "SELECT {} FROM users ORDER BY created_at DESC",
        USER_COLUMNS
    )))
    .fetch_all(&state.db)
    .await?;

    Ok(ApiResponse::ok("Users list retrieved successfully", users))
}

pub async fn create(
    State(state): State<AppState>,
    user: AuthUser,
    AppJson(input): AppJson<NewUser>,
) -> AppResult<ApiResponse<User>> {
    user.require_admin()?;

    require(&input.name, "Name")?;
    require(&input.email, "Email")?;
    require(&input.phone, "Phone")?;
    one_of(&input.role, &["admin", "vendor", "customer"], "Role")?;

    if input.password.len() < 8 {
        return Err(AppError::BadRequest(
            "Password ,must be atleast 8 characters".to_string(),
        ));
    }

    let new_user = sqlx::query_as::<_, User>(AssertSqlSafe(format!(
        "INSERT INTO users (name, email, phone, password_hash, role) \
        VALUES($1, $2, $3, $4, $5)
        RETURNING {USER_COLUMNS}
        "
    )))
    .bind(input.name.trim())
    .bind(input.email.trim().to_ascii_lowercase())
    .bind(input.phone.trim())
    .bind(hash_password(&input.password)?)
    .bind(&input.role.trim())
    .fetch_one(&state.db)
    .await?;

    Ok(ApiResponse::created("User created successfully", new_user))
}

pub async fn delete(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<i64>,
) -> AppResult<ApiResponse<()>> {
    user.require_admin()?;

    if id == user.user_id {
        return Err(AppError::BadRequest("Cannot delete self".to_string()));
    }

    let result = sqlx::query("DELETE FROM users where id = $1")
        .bind(id)
        .execute(&state.db)
        .await?;

    if result.rows_affected() == 0 {
        return Err(AppError::NotFound("User".into()));
    }

    Ok(ApiResponse::empty(
        StatusCode::OK,
        "User deleted successfully",
    ))
}

pub async fn user_detail(
    State(state): State<AppState>,
    authenticated_user: AuthUser,
    Path(id): Path<i64>,
) -> AppResult<ApiResponse<User>> {
    authenticated_user.require_self_or_admin(authenticated_user.user_id)?;
    let user_detail = sqlx::query_as::<_, User>(AssertSqlSafe(format!(
        "SELECT {USER_COLUMNS} from users WHERE id = $1"
    )))
    .bind(id)
    .fetch_optional(&state.db)
    .await?
    .ok_or_else(|| AppError::NotFound("User"))?;

    Ok(ApiResponse::ok(
        "User detail retrieved successfully",
        user_detail,
    ))
}
