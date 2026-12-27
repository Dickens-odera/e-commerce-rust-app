# E-Commerce Rust Axum API

<p align="center">
  <img src="https://img.shields.io/badge/Rust-000000?style=for-the-badge&logo=rust&logoColor=white" alt="Rust" height="40">
  <img src="https://img.shields.io/badge/Axum-7C3AED?style=for-the-badge&logo=rust&logoColor=white" alt="Axum" height="40">
  <img src="https://img.shields.io/badge/PostgreSQL-4169E1?style=for-the-badge&logo=postgresql&logoColor=white" alt="PostgreSQL" height="40">
  <img src="https://img.shields.io/badge/Redis-FF4438?style=for-the-badge&logo=redis&logoColor=white" alt="Redis" height="40">
  <img src="https://img.shields.io/badge/Docker-2496ED?style=for-the-badge&logo=docker&logoColor=white" alt="Docker" height="40">
</p>

A production-grade, asynchronous e-commerce backend built around strict transactional data integrity, hardened session security, resilient caching, and test-gated cloud deployment.

| Resource | Link |
| --- | --- |
| Live API root | <https://e-commerce-rust-backend-api.onrender.com> |
| Swagger UI | <https://e-commerce-rust-backend-api.onrender.com/swagger-ui> |
| OpenAPI 3.1 spec | <https://e-commerce-rust-backend-api.onrender.com/api-docs/openapi.json> |

## Table of Contents

- [System Architecture](#system-architecture)
- [Engineering Guarantees](#engineering-guarantees)
- [Tech Stack](#tech-stack)
- [API Overview](#api-overview)
- [Response Format](#response-format)
- [Local Development](#local-development)
- [Docker Build and CI/CD](#docker-build-and-cicd)

## System Architecture

```mermaid
flowchart TD
    Client[Client / Frontend] -->|HTTPS + JWT / HTTP-Only Cookie| Axum[Axum Router & Middleware]
    Axum -->|Extractors: AuthUser / ValidatedJson| Handlers[Domain Handlers]
    Handlers -->|Cache-Aside Read / PIPE Invalidation| Redis[(Redis Pool)]
    Handlers -->|Transactional Queries / Row Locks| PG[(PostgreSQL Pool)]

    classDef client fill:#DBEAFE,stroke:#2563EB,stroke-width:2px,color:#1E3A8A
    classDef app fill:#EDE9FE,stroke:#7C3AED,stroke-width:2px,color:#4C1D95
    classDef cache fill:#FEE2E2,stroke:#DC2626,stroke-width:2px,color:#7F1D1D
    classDef db fill:#D1FAE5,stroke:#059669,stroke-width:2px,color:#064E3B

    class Client client
    class Axum,Handlers app
    class Redis cache
    class PG db
```

## Engineering Guarantees

### Concurrency and Inventory Integrity (PostgreSQL)

- **Atomic single-round-trip checkout:** Order creation and inventory decrement execute atomically, eliminating time-of-check to time-of-use (TOCTOU) race conditions and overselling under concurrent load.
- **Transactional stock reconciliation:** Cancelling an order transitions its state, restores item stock, and returns the updated aggregate in a single database operation, while guarding against invalid state transitions (`completed`, `disputed`, `cancelled`).
- **Pessimistic row locking (`FOR UPDATE`):** Refresh token rotation and password updates lock target rows inside explicit transactions to prevent concurrent replay races.

### Resilient Cache-Aside Strategy (Redis)

- **Role-scoped caching:** Order lists are partitioned by access scope (`orders:all`, `orders:vendor:{id}`, `orders:customer:{id}`) with TTL expiration to prevent cross-tenant data leaks.
- **Atomic pipelined invalidation:** Writes batch cache updates and list invalidations (`set_ex` + `del`) into a single network round-trip, minimizing stale reads.
- **Graceful degradation:** Redis failures never take down the API. Cache read and write errors fall back to PostgreSQL without failing user requests.

### Authentication and Session Security

- **Dual-token architecture:** Short-lived stateless JWT access tokens paired with rotated, HTTP-only refresh token cookies.
- **Refresh token reuse detection:** Every login initializes a `family_id`. Rotation revokes the previous token; replaying a revoked token invalidates the entire family inside a transaction.
- **Instant session revocation:** A password change increments the user's `token_version` in PostgreSQL and updates Redis, invalidating existing access tokens without waiting for JWT expiry.

### Idiomatic Rust and Zero-Overhead Abstractions

- **Type-safe extractors:** `AuthUser`, `AppJson`, and `ValidatedJson` enforce authentication, RBAC (`admin`, `vendor`, `customer`), and payload validation before handler logic runs.
- **Static query construction:** Complex multi-table `JOIN` queries are assembled once via `std::sync::LazyLock<String>` and reused as `&'static str`, eliminating per-request query string allocations.
- **Unified API contracts:** Handlers return an `ApiResponse<T>` or `ErrorResponse` envelope (see [Response Format](#response-format)), with OpenAPI 3.1 docs generated from handler signatures via `utoipa` and `utoipa-axum`.

## Tech Stack

| Layer | Technology | Purpose |
| --- | --- | --- |
| Language and runtime | Rust (2024 Edition), Tokio | Asynchronous, memory-safe, zero-GC execution |
| Web framework | Axum 0.8, Tower-HTTP | Modular routing, custom extractors, multi-origin CORS, tracing |
| Database | PostgreSQL 16, SQLx | Async connection pooling, transactions, `FromRow` nested mapping |
| Caching | Redis 7, `deadpool-redis` | Pooled cache-aside layer and pipelined invalidation |
| Auth and security | `jsonwebtoken`, Argon2 | Password hashing, JWT verification, refresh token rotation |
| API docs | `utoipa`, `utoipa-axum`, Swagger UI | Compile-time OpenAPI 3.1 generation |
| Containers and CI/CD | Docker (`cargo-chef`), GitHub Actions, Render | Multi-stage builds, quality gates, IaC deployment |

## API Overview

Endpoints are versioned under `/api/v1` and documented interactively at `/swagger-ui`.

| Domain | Endpoints | Highlights |
| --- | --- | --- |
| Health | `GET /health` | Live PostgreSQL connectivity check (`SELECT 1`) |
| Auth | `POST /auth/register`<br>`POST /auth/login`<br>`POST /auth/refresh`<br>`POST /auth/logout`<br>`GET, PUT /auth/me`<br>`PATCH /auth/password` | Cookie rotation, reuse detection, `token_version` revocation |
| Users | `GET, POST /users`<br>`GET, DELETE /users/{id}` | Admin-only provisioning, self-or-admin access guards |
| Products | `GET, POST /products`<br>`GET, PATCH, DELETE /products/{id}` | Vendor ownership enforcement, Redis product caching |
| Orders | `GET, POST /orders`<br>`GET, PATCH, DELETE /orders/{id}`<br>`PATCH /orders/{id}/cancel` | Atomic stock decrement, role-scoped lists, transactional cancellation |

### Swagger UI and OpenAPI

| Path (no `/api/v1` prefix) | Returns |
| --- | --- |
| `/` | Service name, API version and links to the docs and health check |
| `/swagger-ui` | Interactive API explorer |
| `/api-docs/openapi.json` | OpenAPI 3.1 spec, for client generation or import into tools such as Postman |

To call protected endpoints from Swagger UI, log in through `POST /api/v1/auth/login`, click **Authorize** and paste the access token (without the `Bearer ` prefix).

> **Not yet implemented:** `PATCH` and `DELETE /orders/{id}`, and `/orders/{id}/accept`, `/complete` and `/dispute/initiate`, appear in Swagger UI but are still stubs.

## Response Format

API responses use a JSON envelope. `status_code` mirrors the HTTP status.

### Success

```json
{
  "status": "success",
  "status_code": 201,
  "message": "Order created successfully",
  "data": {}
}
```

`data` holds the resource or list (shown empty here). It is omitted, not `null`, when there is no payload:

```json
{
  "status": "success",
  "status_code": 200,
  "message": "Order deleted successfully"
}
```

### Errors

```json
{
  "status": "error",
  "status_code": 404,
  "message": "Order not found",
  "details": {
    "error_code": "NOT_FOUND"
  }
}
```

Validation errors add `details.fields`, with one message per invalid field:

```json
{
  "status": "error",
  "status_code": 422,
  "message": "Validation failed",
  "details": {
    "error_code": "VALIDATION_ERROR",
    "fields": {
      "email": "Invalid email format"
    }
  }
}
```

| Status | `error_code` | Meaning |
| --- | --- | --- |
| 400 | `BAD_REQUEST` | Invalid JSON, broken business rule or database check constraint |
| 401 | `UNAUTHORIZED` | Sign-in required |
| 403 | `FORBIDDEN` | Signed in but not allowed |
| 404 | `NOT_FOUND` | Resource does not exist |
| 409 | `CONFLICT` | Record already exists |
| 422 | `VALIDATION_ERROR` | One or more fields failed validation |
| 500 | `INTERNAL_SERVER_ERROR` | Unexpected failure. Details are logged, not returned |

Clients should branch on `error_code`, not `message`.

## Local Development

### Option 1: Docker Compose (recommended)

Run the entire stack (Rust API, PostgreSQL 16, and Redis 7) with one command:

```bash
docker compose up --build
```

- API base URL: <http://localhost:8000/api/v1>
- Swagger UI: <http://localhost:8000/swagger-ui>

### Option 2: Native Cargo workflow

Use this if you prefer running PostgreSQL and Redis in Docker while iterating natively with Cargo. Migrations require [`sqlx-cli`](https://crates.io/crates/sqlx-cli).

1. Create a `.env` file in `backend/`:

   ```env
   DATABASE_URL=postgres://postgres:postgres@localhost:5432/ecommerce
   REDIS_URL=redis://127.0.0.1:6379
   JWT_SECRET=replace_with_a_strong_random_secret_at_least_32_chars
   ADMIN_NAME=Admin
   ADMIN_EMAIL=admin@example.com
   ADMIN_PASSWORD=StrongAdminPassword123
   ALLOWED_ORIGINS=http://localhost:3000
   APP_ENV=development
   PORT=8000
   ```

2. Run migrations and start the server:

   ```bash
   cd backend
   sqlx migrate run
   cargo run
   ```

## Docker Build and CI/CD

### Multi-stage Docker image (`backend/Dockerfile`)

- **Dependency caching:** `cargo-chef` compiles dependencies (`cargo chef cook --release`) separately from application code, so code-only changes avoid full rebuilds.
- **Slim runtime:** Only the release binary is copied into `debian:bookworm-slim` with `ca-certificates`, keeping the attack surface and image size small.

### Test-gated deployment to Render

Infrastructure is declared in `render.yaml` with `autoDeploy: false`, so pushes to `main` deploy only through GitHub Actions (`.github/workflows/deploy.yml`).

1. **Quality and security gates:** `cargo fmt --check`, `cargo clippy -- -W warnings`, and `cargo deny check advisories bans` catch formatting drift, lints, and vulnerable or banned crates.
2. **Integration tests:** `cargo test --all` runs against ephemeral PostgreSQL 16 and Redis 7 containers.
3. **Secret sync and deploy:** Production secrets are synced via the Render REST API, then a zero-downtime deployment is triggered and verified against `/api/v1/health`.

### Why these stages matter

#### 1. Quality and security gates

These are fast checks that catch problems before the slower test stage and before anything reaches production.

- **`cargo fmt --check`** fails if code isn't formatted to the Rust standard. Reviews and diffs stay focused on behavior instead of style.
- **`cargo clippy -- -W warnings`** flags common mistakes, unidiomatic code and avoidable overhead. With `-W`, warnings are reported but don't fail the build.
- **`cargo deny check advisories bans`** checks the dependency tree against known security advisories and a list of banned crates. This matters for a service that handles passwords and session tokens, where a flaw in a dependency is a flaw in the API.

#### 2. Integration tests

The hardest guarantees in this API depend on how real databases behave. Mocks can't reproduce row locks, transaction rollbacks or cache expiry, so `cargo test --all` runs against real PostgreSQL 16 and Redis 7 instances. Starting them fresh for each run prevents leftover data from hiding or causing failures.

#### 3. Secret sync and deploy

- **Secret sync** keeps GitHub Actions secrets as the single source for production configuration, which reduces manual edits and drift. Credentials stay out of the repository.
- **Zero-downtime deployment** keeps the previous version serving traffic until the new one is healthy, so a release doesn't interrupt checkouts.
- **Health verification** confirms that the deployed API responds and can reach PostgreSQL. It doesn't check Redis, so cache problems need separate monitoring.