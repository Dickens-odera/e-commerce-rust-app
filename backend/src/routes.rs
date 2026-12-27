use axum::{
    Router,
    http::{
        HeaderValue, Method,
        header::{AUTHORIZATION, CONTENT_TYPE},
    },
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
        description = "Documentaion for an e-commerce backend API built with Rust and Axum",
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

    //Merge all modular domain routers
    let api = OpenApiRouter::new()
        .merge(health::router())
        .merge(auth::router())
        .merge(users::router())
        .merge(items::router())
        .merge(orders::router());

    //Nest under /api/v1 and extract both the Axum Router and OpenApi spec
    let (router, open_api_spec) = OpenApiRouter::with_openapi(ApiDoc::openapi())
        .nest(&format!("/api/{API_VERSION}"), api)
        .split_for_parts();

    //Attach Swagger UI, middleware layers, and AppState
    router
        .merge(SwaggerUi::new("/swagger-ui").url("/api-docs/openapi.json", open_api_spec))
        .layer(cors)
        .layer(TraceLayer::new_for_http())
        .with_state(state)
}
