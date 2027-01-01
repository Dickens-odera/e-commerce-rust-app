CREATE TABLE IF NOT EXISTS product_categories(
    id BIGSERIAL PRIMARY KEY,
    added_by BIGINT REFERENCES users(id) ON DELETE SET NULL,
    title TEXT NOT NULL DEFAULT '',
    description TEXT NOT NULL DEFAULT '',
    created_at TIMESTAMPTZ  NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ
);