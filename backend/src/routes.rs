use axum::{
    Json, Router,
    http::{
        HeaderValue, Method,
        header::{AUTHORIZATION, CONTENT_TYPE},
    },
    routing::get,
};
use serde_json::{Value, json};
use tower_http::{cors::CorsLayer, trace::TraceLayer};
use utoipa::{
    Modify, OpenApi,
    openapi::security::{HttpAuthScheme, HttpBuilder, SecurityScheme},
};
use utoipa_axum::router::OpenApiRouter;
use utoipa_swagger_ui::SwaggerUi;

use crate::handlers::auth;
use crate::handlers::customers;
use crate::handlers::health;
use crate::handlers::items;
use crate::handlers::orders;
use crate::handlers::product_categories;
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
                ),
            );
        }
    }
}

#[derive(OpenApi)]
#[openapi(
    info(
        title = "E-Commerce Rust API",
        version = "1.0.0",
        description = "Documentaion for an e-commerce backend API built in Rust with Axum, PostgreSQL and Redis Caching",
        license(
            name = "MIT",
            identifier = "MIT"
        )
    ),
    modifiers(&SecurityAddon),
    tags(
        (name = "Health", description = "Service health checks"),
        (name = "Auth", description = "Authentication and session management"),
        (name = "Users", description = "User accounts"),
        (name = "Customers", description = "Customer management"),
        (name = "Products", description = "Product catalog"),
        (name = "Product Categories", description = "Product Categories"),
        (name = "Orders", description = "Order lifecycle management"),
    )
)]
pub struct ApiDoc;

async fn root() -> Json<Value> {
    Json(json!({
        "service": "E-Commerce Rust Backend API",
        "version": API_VERSION,
        "status": "running",
        "docs": "/swagger-ui",
        "openapi_spec": "/api-docs/openapi.json",
        "health": format!("/api/{API_VERSION}/health")
    }))
}

pub fn router(state: AppState) -> Router {
    //FRONTEND_URL=http://localhost:3000  for single origin
    //FRONTEND_URL=http://localhost:3000, https://e-commerce.app

    let allowed_origins: Vec<HeaderValue> = state
        .allowed_origins
        .split(',')
        .map(str::trim)
        .filter(|origin| !origin.is_empty())
        .map(|origin| {
            origin
                .parse::<HeaderValue>()
                .unwrap_or_else(|_| panic!("Invalid FRONTEND_URL origin: {origin}"))
        })
        .collect();

    assert!(
        !allowed_origins.is_empty(),
        "FRONTEND_URL must contain at least one valid origin"
    );

    let cors = CorsLayer::new()
        .allow_origin(allowed_origins)
        .allow_methods([
            Method::GET,
            Method::POST,
            Method::PUT,
            Method::PATCH,
            Method::DELETE,
        ])
        .allow_headers([AUTHORIZATION, CONTENT_TYPE])
        .allow_credentials(true);

    //Merge all modular domain routers
    let api = OpenApiRouter::new()
        .merge(health::router())
        .merge(auth::router())
        .merge(users::router())
        .merge(items::router())
        .merge(orders::router())
        .merge(customers::router())
        .merge(product_categories::router());

    //Nest under /api/v1 and extract both the Axum Router and OpenApi spec
    let (router, open_api_spec) = OpenApiRouter::with_openapi(ApiDoc::openapi())
        .nest(&format!("/api/{API_VERSION}"), api)
        .split_for_parts();

    //Attach Swagger UI, middleware layers, and AppState
    router
        .route("/", get(root))
        .merge(SwaggerUi::new("/swagger-ui").url("/api-docs/openapi.json", open_api_spec))
        .layer(cors)
        .layer(TraceLayer::new_for_http())
        .with_state(state)
}
