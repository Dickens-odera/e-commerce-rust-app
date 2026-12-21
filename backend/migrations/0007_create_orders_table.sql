CREATE TABLE orders(
    id BIGSERIAL NOT NULL PRIMARY KEY,
    customer_id BIGINT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    item_id BIGINT NOT NULL REFERENCES items(id) ON DELETE CASCADE,
    status TEXT NOT NULL DEFAULT 'Created' CHECK(status IN('Created', 'Accepted', 'Cancelled', 'Completed', 'Disputed')),
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ
);

CREATE INDEX idx_orders_by_id ON orders(id);

CREATE INDEX idx_orders_by_created_at ON orders(created_at);

CREATE INDEX idx_orders_by_customer ON orders(customer_id);

CREATE INDEX idx_orders_by_item ON orders(item_id);
