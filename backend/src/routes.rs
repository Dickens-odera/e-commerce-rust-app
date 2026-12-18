use axum::{routing::{get, post, delete}, Router};
use tower_http::{cors::CorsLayer, trace::TraceLayer};

use crate::handlers::auth;
use crate::handlers::health;
use crate::handlers::users;
use crate::state::AppState;

pub const API_VERSION: &str = "v1";

pub fn router(state: AppState) -> Router {
    let api = Router::new()
        //API Health
        .route("/health", get(health::health))
        //Auth
        .route("/auth/login", post(auth::login))
        .route("/auth/me", get(auth::me).put(auth::update_name))

        //Users
        .route("/users", get(users::list).post(users::create))

        //remove A User with their ID
        .route("/users/{id}", get(users::user_detail).delete(users::delete));

    Router::new()
        .nest(&format!("/api/{API_VERSION}"), api) //every route must start with the /api prefix e.g /api/health
        .layer(CorsLayer::permissive())
        .layer(TraceLayer::new_for_http())
        .with_state(state)
}