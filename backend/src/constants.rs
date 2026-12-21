pub const USER_COLUMNS: &str = "id, name, email, role, phone, created_at";
pub const ITEM_COLUMNS: &str = "id, vendor_id, title, description, price, availability, created_at, updated_at, quantity";
pub const PRODUCT_ORDER_COLUMNS: &str = "id, item_id, customer_id, status, created_at, updated_at";
pub const IN_STOCK: &str = "In Stock";
pub const OUT_OF_STOCK: &str = "Out of Stock";
pub const CACHE_TTL_SEC: u64 = 300; //5 Minutes
pub const TOKEN_LIFETIME_HOURS: i64 = 24; // 1 day