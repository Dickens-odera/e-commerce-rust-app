ALTER TABLE items
    ADD COLUMN category_id BIGINT
    REFERENCES product_categories(id) ON DELETE SET NULL;

CREATE INDEX IF NOT EXISTS idx_items_category_id
    ON items (category_id);