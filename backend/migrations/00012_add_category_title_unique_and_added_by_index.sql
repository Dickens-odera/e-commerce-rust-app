ALTER TABLE product_categories
    ADD CONSTRAINT product_categories_title_key UNIQUE (title);

CREATE INDEX IF NOT EXISTS idx_product_categories_added_by
    ON product_categories (added_by);