use axum::{
    Router,
    http::{
        HeaderValue, Method,
        header::{AUTHORIZATION, CONTENT_TYPE},
    },
    routing::{get, patch, post},
};
use tower_http::{cors::CorsLayer, trace::TraceLayer};
use utoipa::{
    Modify, OpenApi,
    openapi::security::{HttpAuthScheme, HttpBuilder, SecurityScheme},
};
use utoipa_axum::router::OpenApiRouter;
use utoipa_swagger_ui::SwaggerUi;

use crate::handlers::auth;
use crate::handlers::health;
use crate::handlers::items;
use crate::handlers::orders;
use crate::handlers::users;

use crate::state::AppState;

pub const API_VERSION: &str = "v1";

pub struct SecurityAddon;

impl Modify for SecurityAddon {
    fn modify(&self, openapi: &mut utoipa::openapi::OpenApi) {
        if let Some(components) = openapi.components.as_mut() {
            components.add_security_scheme(
                "bearer_auth",
                SecurityScheme::Http(
                    HttpBuilder::new()
                    .scheme(HttpAuthScheme::Bearer)
                    .bearer_format("JWT")
                    .build(),
                )
            );
        }
    }
}

#[derive(OpenApi)]
#[openapi(
    info(
        title = "E-Commerce Rust API",
        version = "1.0.0",
        description = "Documentaion for an e-commerce backend API built with Rust and Axum"
    ),
    modifiers(&SecurityAddon),
    tags(
        (name = "Health", description = "Service health checks"),
        (name = "Auth", description = "Authentication and session management"),
        (name = "Users", description = "User accounts"),
        (name = "Products", description = "Product catalog"),
        (name = "Orders", description = "Order lifecycle management"),
    )
)]
pub struct ApiDoc;

pub fn router(state: AppState) -> Router {
    let cors = CorsLayer::new()
        .allow_origin([state
            .frontend_url
            .parse::<HeaderValue>()
            .expect("Invalid FRONTEND_URL")])
        .allow_methods([
            Method::GET,
            Method::POST,
            Method::PUT,
            Method::PATCH,
            Method::DELETE,
        ])
        .allow_headers([AUTHORIZATION, CONTENT_TYPE])
        .allow_credentials(true);

    let _api = OpenApiRouter::new()
        .merge(health::router())
        .merge(users::router());

    let api = Router::new()
        // API Health
        .route("/health", get(health::health))
        // Auth & Session Management
        .route("/auth/login", post(auth::login))
        .route("/auth/refresh", post(auth::refresh))
        .route("/auth/logout", post(auth::logout))
        .route("/auth/me", get(auth::me).put(auth::update_name))
        .route("/auth/password", patch(auth::change_password))
        // Account Setup
        .route("/auth/register", post(auth::register_with_auto_login))
        // Users
        .route("/users", get(users::list).post(users::create))
        // Remove a User with their ID
        .route("/users/{id}", get(users::user_detail).delete(users::delete))
        // Items (Products)
        .route("/products", get(items::list_items).post(items::create_item))
        .route(
            "/products/{id}",
            get(items::get_item_by_id)
                .delete(items::delete_item)
                .patch(items::update_item),
        )
        // Product Orders
        .route(
            "/orders",
            get(orders::list_orders).post(orders::create_order),
        )
        .route(
            "/orders/{id}",
            get(orders::get_order_by_id)
                .delete(orders::delete_order)
                .patch(orders::update_order),
        )
        .route("/orders/{id}/accept", patch(orders::accept_order))
        .route("/orders/{id}/complete", patch(orders::complete_order))
        .route(
            "/orders/{id}/dispute/initiate",
            patch(orders::initiate_order_dispute),
        )
        .route("/orders/{id}/cancel", patch(orders::cancel_order));

    Router::new()
        .nest(&format!("/api/{API_VERSION}"), api) // every route must start with the /api prefix e.g /api/v1/health
        .layer(cors)
        .layer(TraceLayer::new_for_http())
        .with_state(state)
}
