
// GET /api/users
//DELETE /api/users/{user_id} only admin should be able to remove users
//user can sign up
use axum::{
    extract::{Path, State},
    Json,
    http::StatusCode
};

use chrono::{DateTime, Utc};

use serde::{Serialize, Deserialize};

use sqlx::AssertSqlSafe;

use crate::auth::{hash_password, AuthUser};
use crate::error::{one_of, require, AppError, AppResult};
use crate::state::AppState;

#[derive(Serialize, sqlx::FromRow)]
pub struct User {
    pub id: i64,
    pub name: String,
    pub email: String,
    pub phone: String,
    pub role: String,
    pub created_at: DateTime<Utc>,
}

#[derive(Deserialize)]
pub struct NewUser{
    pub name: String, 
    pub email: String,
    pub role: String,
    pub phone: String,
    pub password: String, //temporary password -> to be changed by user once they login
}
pub struct DeleteUser{
    pub id: String,
}

pub const USER_COLUMNS: &str = "id, name, email, role, phone, created_at";

//GET /api/users
pub async fn list(
    State(state) : State<AppState>,
    _user: AuthUser
) -> AppResult<Json<Vec<User>>>{
    let users = sqlx::query_as::<_, User>(AssertSqlSafe(format!(   
        "SELECT {} FROM users ORDER BY created_at DESC",
        USER_COLUMNS
    )))
        .fetch_all(&state.db)
        .await?;

    Ok(Json(users))
}

//POST /api/users - to create a new user (only admins can do this)
pub async fn create(
    State(state): State<AppState>,
    user: AuthUser,
    Json(input): Json<NewUser>
)-> AppResult<(StatusCode, Json<User>)>{
    user.require_admin()?;

    require(&input.name, "Name")?;
    require(&input.email, "Email")?;
    require(&input.phone, "Phone")?;
    one_of(&input.role, &["admin", "vendor", "customer"], "Role")?;

    if input.password.len() < 8 {
        return Err(AppError::BadRequest("Password ,must be atleast 8 characters".to_string()))
    }

    let created = sqlx::query_as::<_,User>(AssertSqlSafe(format!(
        "INSERT INTO users (name, email, phone, password_hash, role) \
        VALUES($1, $2, $3, $4)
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

    Ok((StatusCode::CREATED, Json(created)))
}

//DELETE /api/users/{id}
pub async fn delete(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<i64>
) -> AppResult<StatusCode>{
    user.require_admin()?; //only admin can execute this

    if id == user.user_id{
        return Err(AppError::BadRequest("Cannot delete self".to_string()))
    }

    let result = sqlx::query("DELETE FROM users where id = $1")
        .bind(id)
        .execute(&state.db)
        .await?;

    if result.rows_affected() == 0 {
        return Err(AppError::NotFound("User".into()));
    }

    Ok(StatusCode::NO_CONTENT)
}

//GET USER BY ID
pub async fn user_detail(
    State(state): State<AppState>,
    _user: AuthUser,
    Path(id): Path<i64>
) -> AppResult<Json<User>>{
    _user.require_self_or_admin(_user.user_id)?;
    let user = sqlx::query_as::<_, User>(AssertSqlSafe(format!(
        "SELECT {USER_COLUMNS} from users WHERE id = $1"
    ))).bind(id)
    .fetch_optional(&state.db)
    .await?
    .ok_or_else(|| AppError::NotFound("User"))?;

    Ok(Json(user))
}