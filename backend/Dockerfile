# Stage 1: Plan dependencies
FROM lukemathwalker/cargo-chef:latest-rust-1 AS chef
WORKDIR /app

FROM chef AS planner
COPY . .
RUN cargo chef prepare --recipe-path recipe.json

# Stage 2: Build dependencies & application
FROM chef AS builder
COPY --from=planner /app/recipe.json recipe.json
RUN cargo chef cook --release --recipe-path recipe.json

COPY . .
# Note: If you use compile-time sqlx::query! macros, run `cargo sqlx prepare`,
# commit backend/.sqlx/, and uncomment the line below:
# ENV SQLX_OFFLINE=true
RUN cargo build --release --bin e-commerce-backend

# Stage 3: Minimal Runtime Image
FROM debian:bookworm-slim AS runtime
WORKDIR /app

RUN apt-get update && apt-get install -y --no-install-recommends \
    ca-certificates \
    && rm -rf /var/lib/apt/lists/*

COPY --from=builder /app/target/release/e-commerce-backend /usr/local/bin/e-commerce-backend

ENV PORT=10000
EXPOSE 10000

CMD ["e-commerce-backend"]
