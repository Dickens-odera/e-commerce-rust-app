-- Remove the old vendors/customers tables and the foreign keys pointing at them.

-- 1. Drop the FKs first
ALTER TABLE items DROP CONSTRAINT IF EXISTS items_vendor_id_fkey;
ALTER TABLE sales DROP CONSTRAINT IF EXISTS sales_customer_id_fkey;

-- 2. Existing ids point at rows that are about to disappear, so unlink them.
--    (Rows are kept; re-link them after reseeding.)
UPDATE items SET vendor_id = NULL;
UPDATE sales SET customer_id = NULL;

-- 3. Drop the tables (their created_at indexes go with them)
DROP TABLE IF EXISTS vendors;
DROP TABLE IF EXISTS customers;