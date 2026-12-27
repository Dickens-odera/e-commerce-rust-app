E-Commerce Core API — Rust, Axum, PostgreSQL & Redis

A production-grade, asynchronous e-commerce backend engineered in Rust using Axum, PostgreSQL (sqlx), and Redis (deadpool-redis). Built around strict transactional data integrity, zero-allocation hot paths, hardened session security, resilient caching, and automated test-gated cloud deployment.
• Live API Root: https://e-commerce-rust-backend-api.onrender.com
• Interactive Swagger UI: https://e-commerce-rust-backend-api.onrender.com/swagger-ui
• OpenAPI 3.1 Spec: https://e-commerce-rust-backend-api.onrender.com/api-docs/openapi.json

System Architecture

Show Code
Download diagram SVG

Architectural Decisions & Engineering Guarantees


1. Concurrency & Inventory Integrity (PostgreSQL)

• Atomic Single-Round-Trip Checkout: Order creation and inventory decrement execute atomically in PostgreSQL to eliminate Time-of-Check to Time-of-Use (TOCTOU) race conditions and overselling under concurrent load.
• Transactional Stock Reconciliation: Cancelling an order atomically transitions order state, restores item stock, and returns the updated aggregate in a single database operation while guarding against invalid state transitions (completed, disputed, cancelled).
• Pessimistic Row Locking (FOR UPDATE): Critical state mutations (refresh token rotation and password updates) lock target rows inside explicit transactions to prevent concurrent replay races.

2. Resilient Cache-Aside Strategy (Redis)

• Role-Scoped Caching: Order lists are partitioned by access scope (orders:all, orders:vendor:{id}, orders:customer:{id}) with TTL expiration to prevent cross-tenant data leaks.
• Atomic Pipelined Invalidation (PIPE): Write operations batch cache updates and list invalidations into a single Redis network round-trip (set_ex + del), minimizing stale reads.
• Graceful Degradation: Redis failures never take down the API—cache read/write errors fall back transparently to PostgreSQL without failing user requests.

3. Hardened Authentication & Session Security

• Dual-Token Architecture: Short-lived stateless JWT access tokens paired with HTTP-only, rotated refresh token cookies.
• Refresh Token Family Reuse Detection: Every login initializes a family_id. Rotating a refresh token revokes the previous token; if a revoked token is ever replayed, the entire token family is immediately invalidated inside a transaction.
• Instant Session Revocation (token_version): Changing a password increments the user's token_version in PostgreSQL and updates Redis, immediately invalidating existing access tokens without waiting for JWT expiry.

4. Idiomatic Rust & Zero-Overhead Abstractions

• Type-Safe Extractors: Custom Axum extractors (AuthUser, AppJson, ValidatedJson) enforce authentication, RBAC (admin, vendor, customer), and payload validation before handler logic runs.
• Static Query Construction (LazyLock): Complex multi-table JOIN queries are assembled once at startup via std::sync::LazyLock<String> and reused as &'static str, eliminating per-request heap allocations.
• Unified API Contracts & OpenAPI 3.1: Every endpoint returns a deterministic ApiResponse<T> or ErrorResponse envelope, with interactive Swagger UI auto-generated from handler signatures via utoipa and utoipa-axum.

Tech Stack


Layer	Technology	Purpose
Language & Runtime
	Rust (2024 Edition), Tokio	Asynchronous, memory-safe, zero-GC execution
Web Framework
	Axum 0.8, Tower-HTTP	Modular routing, custom extractors, multi-origin CORS, tracing
Database
	PostgreSQL 16, SQLx	Async connection pooling, transactions, FromRow nested mapping
Caching
	Redis 7, deadpool-redis	Connection-pooled Cache-Aside layer & pipelined invalidation
Auth & Security
	jsonwebtoken, Argon2	Password hashing, JWT verification, refresh token rotation
API Docs
	utoipa, utoipa-axum, Swagger UI	Compile-time OpenAPI 3.1 generation at /swagger-ui
Containers & CI/CD
	Docker (cargo-chef), GitHub Actions, Render	Multi-stage builds, automated quality gates, IaC deployment

Tech StackExport to Sheets

API Overview

All endpoints are versioned under /api/v1 and documented interactively at /swagger-ui.

Domain	Endpoints	Highlights
Health
	GET /health	Live PostgreSQL connectivity check (SELECT 1)
Auth
	POST /auth/register, /login, /refresh, /logout, GET/PUT /auth/me, PATCH /auth/password	Cookie rotation, reuse detection, token_version revocation
Users
	GET/POST /users, GET/DELETE /users/{id}	Admin-only user provisioning & self-or-admin access guards
Products
	GET/POST /products, GET/PATCH/DELETE /products/{id}	Vendor ownership enforcement & Redis product caching
Orders
	GET/POST /orders, GET/PATCH/DELETE /orders/{id}, PATCH /orders/{id}/cancel	Atomic stock decrement, role-scoped lists, transactional cancellation

API OverviewExport to Sheets

Local Development Setup


Option 1: Docker Compose (Recommended)

Run the entire stack (Rust API, PostgreSQL 16, and Redis 7) with one command:
bash
docker compose up --build
Use code with caution.
• API Base URL: http://localhost:8000/api/v1
• Swagger UI: http://localhost:8000/swagger-ui

Option 2: Native Cargo Workflow

If you prefer running PostgreSQL and Redis via Docker while iterating natively with cargo:
1. Create a .env file in backend/:env
DATABASE_URL=postgres://postgres:postgres@localhost:5432/ecommerce
REDIS_URL=redis://127.0.0.1:6379
JWT_SECRET=replace_with_a_strong_random_secret_at_least_32_chars
ADMIN_NAME=Admin
ADMIN_EMAIL=admin@example.com
ADMIN_PASSWORD=StrongAdminPassword123
ALLOWED_ORIGINS=http://localhost:3000
APP_ENV=development
PORT=8000
Use code with caution.
2. Run migrations & start the server:bash
cd backend
sqlx migrate run
cargo run
Use code with caution.

Production Docker Build & CI/CD Pipeline


Optimized Multi-Stage Docker Image (backend/Dockerfile)

• cargo-chef Dependency Caching: Separates dependency compilation (cargo chef cook --release) from application source compilation so Docker layer caching avoids full rebuilds when only application code changes.
• Slim Runtime Image: Copies only the compiled release binary into debian:bookworm-slim with ca-certificates, keeping the production attack surface and image size minimal.

Test-Gated Deployment to Render (.github/workflows/deploy.yml & render.yaml)

Infrastructure is defined declaratively in render.yaml (autoDeploy: false) so deployments are strictly gated by GitHub Actions on pushes to main:
1. Quality & Security Gates: Runs cargo fmt --check, cargo clippy -- -W warnings, and cargo deny check advisories bans to catch formatting drift, lints, and vulnerable/banned crates.
2. Service-Backed Integration Tests: Spins up ephemeral PostgreSQL 16 and Redis 7 containers in GitHub Actions to run cargo test --all against real database transactions and cache operations.
3. Secret Sync & Zero-Downtime Deploy: Once all checks pass, GitHub Actions syncs production secrets to Render via the Render REST API and triggers a zero-downtime deployment verified against /api/v1/health.