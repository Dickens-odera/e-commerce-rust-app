use std::sync::LazyLock;
use jsonwebtoken::{Algorithm};

pub const USER_COLUMNS: &str = "id, name, email, role, phone, created_at";
pub const ITEM_COLUMNS: &str = "id, vendor_id, title, description, price, availability, created_at, updated_at, quantity";
pub const PRODUCT_ORDER_COLUMNS: &str = "id, item_id, customer_id, status, created_at, updated_at";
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

// Reusable column list for joined order queries
pub const ORDER_DETAILS_COLUMNS: &str = "\
    o.id, \
    o.status, \
    o.created_at, \
    o.updated_at, \
    u.id AS customer_id, \
    u.name AS customer_name, \
    u.email AS customer_email, \
    u.phone AS customer_phone, \
    u.created_at AS customer_created_at, \
    u.updated_at AS customer_updated_at, \
    i.id AS item_id, \
    i.title AS item_title, \
    i.description AS item_description, \
    i.quantity AS item_quantity, \
    i.availability AS item_availability, \
    i.price AS item_price, \
    i.created_at AS item_created_at, \
    i.updated_at AS item_updated_at, \
    v.id AS vendor_id, \
    v.name AS vendor_name, \
    v.email AS vendor_email, \
    v.created_at AS vendor_created_at, \
    v.updated_at AS vendor_updated_at, \
    v.phone AS vendor_phone";

// Static query allocated once on first use
pub static GET_ORDER_BY_ID_QUERY: LazyLock<String> = LazyLock::new(|| {
    format!(
        "SELECT {ORDER_DETAILS_COLUMNS} \
         FROM orders o \
         JOIN users u ON o.customer_id = u.id \
         JOIN items i ON o.item_id = i.id \
         LEFT JOIN users v ON i.vendor_id = v.id \
         WHERE o.id = $1"
    )
});

pub static LIST_ORDERS_QUERY: LazyLock<String> = LazyLock::new(|| {
    format!(
        "SELECT {ORDER_DETAILS_COLUMNS} \
         FROM orders o \
         JOIN users u ON o.customer_id = u.id \
         JOIN items i ON o.item_id = i.id \
         LEFT JOIN users v ON i.vendor_id = v.id \
         ORDER BY o.created_at DESC"
    )
});

pub static LIST_ALL_ORDERS_QUERY: LazyLock<String> = LazyLock::new(|| {
    format!(
        "SELECT {ORDER_DETAILS_COLUMNS} \
         FROM orders o \
         JOIN users u ON o.customer_id = u.id \
         JOIN items i ON o.item_id = i.id \
         LEFT JOIN users v ON i.vendor_id = v.id \
         ORDER BY o.created_at DESC"
    )
});

pub static LIST_CUSTOMER_ORDERS_QUERY: LazyLock<String> = LazyLock::new(|| {
    format!(
        "SELECT {ORDER_DETAILS_COLUMNS} \
         FROM orders o \
         JOIN users u ON o.customer_id = u.id \
         JOIN items i ON o.item_id = i.id \
         LEFT JOIN users v ON i.vendor_id = v.id \
         WHERE o.customer_id = $1 \
         ORDER BY o.created_at DESC"
    )
});

pub static LIST_VENDOR_ORDERS_QUERY: LazyLock<String> = LazyLock::new(|| {
    format!(
        "SELECT {ORDER_DETAILS_COLUMNS} \
         FROM orders o \
         JOIN users u ON o.customer_id = u.id \
         JOIN items i ON o.item_id = i.id \
         LEFT JOIN users v ON i.vendor_id = v.id \
         WHERE i.vendor_id = $1 \
         ORDER BY o.created_at DESC"
    )
});

pub static PRODUCT_UPDATE_QUERY: LazyLock<String> = LazyLock::new(|| {
    format!(
        "UPDATE items 
            SET title = COALESCE(NULLIF(TRIM($1), ''), title),
                description = COALESCE(NULLIF(TRIM($2), ''), description),
                quantity = COALESCE($3, quantity),
                price = COALESCE($4, price),
                availability = COALESCE(NULLIF(TRIM($5), ''), availability),
                updated_at = NOW() 
            WHERE id = $6 AND (vendor_id = $7 OR $8 = 'admin')
            RETURNING {ITEM_COLUMNS}"
    )
});

//merges the stock decrement and order insertion into a single atomic CTE query.
pub static NEW_ORDER_QUERY: LazyLock<String> = LazyLock::new(|| {
    format!(
        "WITH updated_item AS ( \
            UPDATE items \
            SET quantity = quantity - 1, \
                availability = CASE WHEN quantity - 1 <= 0 THEN '{OUT_OF_STOCK}' ELSE availability END, \
                updated_at = NOW() \
            WHERE id = $2 \
              AND (vendor_id IS NULL OR vendor_id != $1) \
              AND availability = '{IN_STOCK}' \
              AND quantity > 0 \
            RETURNING id \
        ), \
        o AS ( \
            INSERT INTO orders (customer_id, item_id) \
            SELECT $1, id FROM updated_item \
            RETURNING {PRODUCT_ORDER_COLUMNS} \
        ) \
        SELECT {ORDER_DETAILS_COLUMNS} \
        FROM o \
        JOIN users u ON o.customer_id = u.id \
        JOIN items i ON o.item_id = i.id \
        LEFT JOIN users v ON i.vendor_id = v.id"
    )
});

pub static ORDER_STATUS_UPDATE_QUERY: LazyLock<String> = LazyLock::new(||{
    format!(
        "UPDATE orders SET status = $1 WHERE id = $2 RETURNING {ORDER_DETAILS_COLUMNS}"
    )
});

pub static PRODUCT_DETAIL_BY_OWNER_QUERY: LazyLock<String> = LazyLock::new(|| {
    format!("SELECT {ITEM_COLUMNS} FROM items WHERE id = $1 AND vendor_id = $2")
}); 

pub static PRODUCT_DETAIL_QUERY: LazyLock<String> = LazyLock::new(|| {
    format!(
        "SELECT {ITEM_COLUMNS} FROM items WHERE id = $1"
    )
});

pub static CANCEL_ORDER_QUERY: LazyLock<String> = LazyLock::new(|| {
    format!(
        "WITH updated_order AS (
            UPDATE orders
            SET status = 'Cancelled', updated_at = NOW()
            WHERE id = $1 AND status NOT IN ('Completed', 'Disputed', 'Cancelled')
            RETURNING {PRODUCT_ORDER_COLUMNS}
        ),
        restored_item AS (
            UPDATE items
            SET quantity = quantity + 1,
                availability = '{IN_STOCK}',
                updated_at = NOW()
            WHERE id = (SELECT item_id FROM updated_order)
            RETURNING {ITEM_COLUMNS}
        )
        SELECT {ORDER_DETAILS_COLUMNS}
        FROM updated_order o
        JOIN users u ON o.customer_id = u.id
        JOIN restored_item i ON o.item_id = i.id
        LEFT JOIN users v ON i.vendor_id = v.id"
    )
});

pub static USER_REGISTRATION_QUERY: LazyLock<String> = LazyLock::new(|| {
    format!(
        "INSERT INTO users (name, email, phone, password_hash) \
        VALUES($1, $2, $3, $4)
        RETURNING {USER_COLUMNS}
        "
    )
});