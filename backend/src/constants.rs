use jsonwebtoken::Algorithm;

pub const USER_COLUMNS: &str = "id, name, email, role, phone, created_at";
pub const ITEM_COLUMNS: &str =
    "id, vendor_id, title, description, price, availability, created_at, updated_at, quantity, category_id";
pub const PRODUCT_ORDER_COLUMNS: &str = "id, item_id, customer_id, status, created_at, updated_at";
pub const PRODUCT_CATEGORY_COLUMNS: &str =
    "id, added_by, title, description, created_at, updated_at";
pub const IN_STOCK: &str = "In Stock";
pub const OUT_OF_STOCK: &str = "Out of Stock";

pub const ORDER_STATUS_CANCELLED: &str = "Cancelled";
pub const ORDER_STATUS_ACCEPTED: &str = "Accepted";
pub const ORDER_STATUS_COMPLETED: &str = "Completed";
pub const ORDER_STATUS_DISPUTED: &str = "Disputed";
pub const ORDER_STATUS_CREATED: &str = "Created";

pub const ROLE_ADMIN: &str = "admin";
pub const ROLE_CUSTOMER: &str = "customer";
pub const ROLE_VENDOR: &str = "vendor";

pub const JWT_ALGORITHM: Algorithm = Algorithm::HS256;
pub const ACCESS_TOKEN_MINUTES: i64 = 15;
pub const REFRESH_TOKEN_DAYS: i64 = 14;
pub const REFRESH_COOKIE_NAME: &str = "refresh_token";
pub const AUTH_COOKIE_PATH: &str = "/api/v1/auth";

pub const CACHE_TTL_SEC: u64 = 300; //5 Minutes
pub const TOKEN_LIFETIME_HOURS: i64 = 24; // 1 day
