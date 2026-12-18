//axum e-commerce api server

mod config;
mod error;
mod state;
mod handlers;
mod routes;
mod auth;

use sqlx::postgres::PgPoolOptions;
use tracing_subscriber::EnvFilter;

use crate::config::Config;
use crate::state::AppState;

#[tokio::main]
async fn main(){
    dotenvy::dotenv().ok();

    tracing_subscriber::fmt()
        .with_env_filter(EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| EnvFilter::new("info")))
        .init();

    let config: Config = Config::from_env();

    let db = PgPoolOptions::new()
        .max_connections(10)
        .connect(&config.database_url)
        .await
        .expect("Failed to connect to database");

    sqlx::migrate!("./migrations")
        .run(&db)
        .await
        .expect("Failed to run migrations");

    auth::create_app_admin(&db, &config).await.expect("Failed to create first admin");

    tracing::info!("Database is ready");

    //App State for the entire API
    let state:AppState = AppState {
        db,
        jwt_secret: config.jwt_secret.clone()
    };

    //Router
    let app: axum::Router = routes::router(state);

    //the address to listen to
    let address: String = format!("0.0.0.0:{}", config.port);

    let listener: tokio::net::TcpListener = tokio::net::TcpListener::bind(&address)
        .await
        .expect("Failed to bind address");

    tracing::info!("Listening on {},", address);

    axum::serve(listener, app)
        .await
        .expect("could not serve app");

}