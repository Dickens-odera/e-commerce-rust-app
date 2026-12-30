// settings from env variables

use std::env;

pub struct Config {
    pub database_url: String,
    pub jwt_secret: String,
    pub port: u16,
    pub admin_name: String,
    pub admin_email: String,
    pub admin_password: String,
    pub static_dir: Option<String>,
    pub is_prod: bool,
    pub allowed_origins: String,
    pub redis_url: String,
    pub prometheus_token: String,
}

impl Config {
    pub fn from_env() -> Self {
        let jwt_secret = required("JWT_SECRET");
        assert!(
            jwt_secret.len() >= 32,
            "JWT_SECRET must be at least 32 characters long"
        );

        let is_prod = env::var("APP_ENV")
            .map(|v| {
                matches!(
                    v.trim().to_ascii_lowercase().as_str(),
                    "prod" | "production"
                )
            })
            .unwrap_or(false);

        let allowed_origins = env::var("ALLOWED_ORIGINS")
            .or_else(|_| env::var("FRONTEND_URL"))
            .ok()
            .filter(|u| !u.trim().is_empty())
            .unwrap_or_else(|| "http://localhost:3000".into());

        Self {
            database_url: required("DATABASE_URL"),

            jwt_secret,

            port: env::var("PORT")
                .ok()
                .and_then(|p| p.parse().ok())
                .unwrap_or(8000),

            admin_name: env::var("ADMIN_NAME").unwrap_or_else(|_| "Admin".into()),

            admin_email: required("ADMIN_EMAIL"),

            admin_password: required("ADMIN_PASSWORD"),

            static_dir: env::var("STATIC_DIR").ok().filter(|d| !d.is_empty()),

            prometheus_token: required("PROMETHEUS_JWT_TOKEN"),

            is_prod,

            redis_url: env::var("REDIS_URL")
                .ok()
                .filter(|u| !u.trim().is_empty())
                .unwrap_or_else(|| "redis://127.0.0.1:6379".into()),

            allowed_origins,
        }
    }
}

fn required(name: &str) -> String {
    env::var(name).unwrap_or_else(|_| panic!("{} is required", name))
}
