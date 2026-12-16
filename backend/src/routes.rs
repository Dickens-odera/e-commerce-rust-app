use axum::{routing::get, Router};
use tower_http::{cors::CorsLayer, trace::TraceLayer};

use crate::handlers::health;
use crate::handlers::users;
use crate::state::AppState;

pub fn router(state: AppState) -> Router {
    let api = Router::new()
        .route("/health", get(health::health))
        .route("/users", get(users::list)
            //.post(users::create)
            .delete(users::delete)
        );

    Router::new()
        .nest("/api", api) //every route must start with the /api prefix e.g /api/health
        .layer(CorsLayer::permissive())
        .layer(TraceLayer::new_for_http())
        .with_state(state)
}