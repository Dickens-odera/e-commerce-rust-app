mod auth;
mod config;
mod constants;
mod error;
mod handlers;
mod helpers;
mod models;
mod queries;
mod response;
mod routes;
mod state;

use sqlx::postgres::PgPoolOptions;
use tracing_subscriber::EnvFilter;

use crate::config::Config;
use crate::state::AppState;

use deadpool_redis::{Config as RedisConfig, Runtime};
use tokio::signal;

#[tokio::main]
async fn main() {
    dotenvy::dotenv().ok();

    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")),
        )
        .init();

    let config: Config = Config::from_env();

    let db = PgPoolOptions::new()
        .max_connections(10)
        .connect(&config.database_url)
        .await
        .expect("Failed to connect to database");

    let redis_config = RedisConfig::from_url(&config.redis_url);

    let redis = redis_config
        .create_pool(Some(Runtime::Tokio1))
        .expect("Failed to create redis pool instance");

    sqlx::migrate!("./migrations")
        .run(&db)
        .await
        .expect("Failed to run migrations");

    auth::create_app_admin(&db, &config)
        .await
        .expect("Failed to create first admin");

    tracing::info!("Database is ready");

    let state = AppState {
        db: db.clone(),
        jwt_secret: config.jwt_secret.clone(),
        redis,
        is_prod: config.is_prod,
        allowed_origins: config.allowed_origins,
        prometheus_token: config.prometheus_token,
    };

    let app: axum::Router = routes::router(state);

    //Spawn background DB pool gauge AFTER router() installs the metrics recorder
    spawn_db_pool_metrics(db);

    let address: String = format!("0.0.0.0:{}", config.port);

    let listener: tokio::net::TcpListener = tokio::net::TcpListener::bind(&address)
        .await
        .expect("Failed to bind address");

    tracing::info!("Listening on {},", address);

    axum::serve(listener, app)
        .with_graceful_shutdown(shutdown_signal())
        .await
        .expect("Failed to start server");
}

async fn shutdown_signal() {
    let ctrl_c = async {
        signal::ctrl_c()
            .await
            .expect("Failed to install Crtl+C handler");
    };

    #[cfg(unix)]
    let terminate = async {
        signal::unix::signal(signal::unix::SignalKind::terminate())
            .expect("Failed to instal signal handler")
            .recv()
            .await;
    };

    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();
    tokio::select! {
        _ = ctrl_c => {
            tracing::info!("Received Crtl+C, starting graceful shutdown...");
        },
        _ = terminate => {
            tracing::info!("Received SIGTERM, starting graceful shutdown...");
        },
    }
}

fn spawn_db_pool_metrics(pool: sqlx::PgPool) {
    tokio::spawn(async move {
        let mut interval = tokio::time::interval(std::time::Duration::from_secs(15));
        loop {
            interval.tick().await;
            let total = pool.size() as f64;
            let idle = pool.num_idle() as f64;
            metrics::gauge!("db_pool_connections", "state" => "active").set(total - idle);
            metrics::gauge!("db_pool_connections", "state" => "idle").set(idle);
        }
    });
}
