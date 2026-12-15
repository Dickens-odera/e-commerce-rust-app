//one error type for the whole API

use axum::{
    http::StatusCode,
    response::{IntoResponse, Response},
    Json
};

use serde::Serialize;
use serde_json::json;

//#[derive(Serialize)]
#[derive(Debug)]
pub enum AppError{
    BadRequest(String),
    Unauthorized,
    Forbidden,
    NotFound(&'static str),
    Conflict(String),
    Internal(String),
}

pub type AppResult<T> = Result<T, AppError>;

impl IntoResponse for AppError{
    fn into_response(self) -> Response {
        let (status , message) = match self {
            AppError::BadRequest(msg) => (StatusCode::BAD_REQUEST, msg),

            AppError::NotFound(msg) => (StatusCode::NOT_FOUND, format!("{msg} not found").to_string()),

            AppError::Conflict(msg) => (StatusCode::CONFLICT, msg),

            AppError::Internal(msg) => {
                tracing::error!("internal server error: {msg}");
                (StatusCode::INTERNAL_SERVER_ERROR, "Something went wrong".to_string())
            },

            AppError::Forbidden => (StatusCode::FORBIDDEN, "You are not allowed".to_string()),
            
            AppError::Unauthorized => (StatusCode::UNAUTHORIZED, "Please sign in".to_string()),
        };

        (status, Json(json!({"error": message}))).into_response()
    }
}

impl From<sqlx::Error> for AppError {
    fn from(err: sqlx::Error) -> Self {
        match &err {
            //Row not found
           sqlx::Error::RowNotFound => AppError::NotFound("Record"),
            
            //breaking a database unique violation 409
           sqlx::Error::Database(db) if db.is_unique_violation() => {
                AppError::Conflict("Record already exists".to_string())
           }

           //breaking check rule
           sqlx::Error::Database(db) if db.is_check_violation() => {
                AppError::BadRequest("Invalid input".to_string())
           }

           //anything else is our problem
           _ => AppError::Internal(err.to_string())

        }
    }
}

pub fn one_of(value: &str, allowed: &[&str], field: &str) -> AppResult<()>{
    if allowed.contains(&value) {
        Ok(())
    }else{
        Err(AppError::BadRequest(format!(
            "{field} must be one of {}",
            allowed.join(", ")
        )))
    }
}

pub fn is_required(value: & str, field: &str) -> AppResult<()>{
    if value.trim().is_empty(){
        Err(AppError::BadRequest(format!(
            "{field} is required",
        )))
    }else{
        Ok(())
    }
}

#[cfg(test)]
mod test{
    use super::*; //use everything above

    #[test]
    fn blank_text_rejected(){
        assert!(is_required(" ", "Name").is_err());
        assert!(is_required("Dickens", "Name").is_ok());
    }

    #[test]
    //only listed values should pass
    fn only_listed_values_pass(){
        assert!(one_of("John", &["John", "Edwin"], "Name").is_ok());
        assert!(one_of("Dickens", &["John", "Edwin"], "Name").is_err());
    }
}