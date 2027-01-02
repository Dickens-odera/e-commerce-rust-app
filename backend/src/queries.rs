use std::sync::LazyLock;

use crate::constants::{
    IN_STOCK, ITEM_COLUMNS, OUT_OF_STOCK, PRODUCT_CATEGORY_COLUMNS, PRODUCT_ORDER_COLUMNS,
    USER_COLUMNS,
};

pub const ITEM_DETAIL_COLUMNS: &str = "
    i.id, \
    i.title, \
    i.description, \
    i.quantity, \
    i.availability, \
    i.price, \
    i.created_at, \
    i.updated_at, \
    u.id AS vendor_id, \
    u.name as vendor_name, \
    u.email AS vendor_email, \
    u.phone AS vendor_phone, \
    u.created_at AS vendor_created_at, \
    u.updated_at AS vendor_updated_at, \
    c.id AS category_id, \
    c.title AS category_title, \
    c.description AS category_description, \
    c.created_at AS category_created_at, \
    c.updated_at AS category_updated_at, \
    cb.name AS category_added_by";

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
    v.phone AS vendor_phone, \
    pc.id AS category_id, \
    pc.title AS category_title, \
    pc.description AS category_description, \
    pc.added_by AS category_added_by, \
    pc.created_at AS category_created_at, \
    pc.updated_at AS category_updated_at";

pub static PRODUCTS_LIST_QUERY: LazyLock<String> = LazyLock::new(|| {
    format!(
        "SELECT {ITEM_DETAIL_COLUMNS} \
        FROM items i \
        LEFT JOIN users u ON i.vendor_id = u.id \
        LEFT JOIN product_categories c ON i.category_id = c.id \
        LEFT JOIN users cb ON c.added_by = cb.id \
        ORDER BY i.created_at DESC"
    )
});

pub static PRODUCT_DETAIL_QUERY: LazyLock<String> = LazyLock::new(|| {
    format!(
        "SELECT {ITEM_DETAIL_COLUMNS} \
        FROM items i \
        LEFT JOIN users u ON i.vendor_id = u.id \
        LEFT JOIN product_categories c ON i.category_id = c.id \
        LEFT JOIN users cb ON c.added_by = cb.id \
        WHERE i.id = $1"
    )
});

// Static query allocated once on first use
pub static GET_ORDER_BY_ID_QUERY: LazyLock<String> = LazyLock::new(|| {
    format!(
        "SELECT {ORDER_DETAILS_COLUMNS} \
         FROM orders o \
         JOIN users u ON o.customer_id = u.id \
         JOIN items i ON o.item_id = i.id \
         LEFT JOIN users v ON i.vendor_id = v.id \
         LEFT JOIN product_categories pc ON i.category_id = pc.id \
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
         LEFT JOIN product_categories pc ON i.category_id = pc.id \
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
         LEFT JOIN product_categories pc ON i.category_id = pc.id \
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
         LEFT JOIN product_categories pc ON i.category_id = pc.id \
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
         LEFT JOIN product_categories pc ON i.category_id = pc.id \
         WHERE i.vendor_id = $1 \
         ORDER BY o.created_at DESC"
    )
});

pub static NEW_PRODUCT_QUERY: LazyLock<String> = LazyLock::new(|| {
    format!(
        "WITH i AS ( \
            INSERT INTO items(vendor_id, title, description, price, availability, quantity, category_id) \
            VALUES($1, $2, $3, $4, $5, $6, $7) \
            RETURNING * \
        ) \
        SELECT {ITEM_DETAIL_COLUMNS} \
        FROM i \
        LEFT JOIN users u ON i.vendor_id = u.id \
        LEFT JOIN product_categories c ON i.category_id = c.id
        LEFT JOIN users cb ON c.added_by = cb.id"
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
        LEFT JOIN users v ON i.vendor_id = v.id \
        LEFT JOIN product_categories pc ON i.category_id = pc.id"
    )
});

pub static ORDER_STATUS_UPDATE_QUERY: LazyLock<String> = LazyLock::new(|| {
    format!("UPDATE orders SET status = $1 WHERE id = $2 RETURNING {ORDER_DETAILS_COLUMNS}")
});

pub static PRODUCT_DETAIL_BY_OWNER_QUERY: LazyLock<String> =
    LazyLock::new(|| format!("SELECT {ITEM_COLUMNS} FROM items WHERE id = $1 AND vendor_id = $2"));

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
        LEFT JOIN users v ON i.vendor_id = v.id
        LEFT JOIN product_categories pc ON i.category_id = pc.id"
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

pub static ALL_CUSTOMERS_WITH_ORDERS_QUERY: LazyLock<String> = LazyLock::new(|| {
    "SELECT \
        u.id, \
        u.name, \
        u.email, \
        u.phone, \
        u.role, \
        u.created_at, \
        COALESCE( \
            json_agg( \
                json_build_object( \
                    'id', o.id, \
                    'status', o.status, \
                    'created_at', o.created_at, \
                    'updated_at', o.updated_at, \
                    'item', json_build_object( \
                        'id', i.id, \
                        'title', i.title, \
                        'price', i.price, \
                        'description', i.description, \
                        'availability', i.availability, \
                        'quantity', i.quantity, \
                        'created_at', i.created_at, \
                        'updated_at', i.updated_at, \
                        'vendor', CASE \
                            WHEN v.id IS NOT NULL THEN json_build_object( \
                                'id', v.id, \
                                'name', v.name, \
                                'email', v.email, \
                                'phone', v.phone, \
                                'created_at', v.created_at, \
                                'updated_at', v.updated_at \
                            ) \
                            ELSE NULL \
                        END \
                    ) \
                ) ORDER BY o.created_at DESC \
            ) FILTER (WHERE o.id IS NOT NULL), \
            '[]'::json \
        ) AS orders \
     FROM users u \
     LEFT JOIN orders o ON o.customer_id = u.id \
     LEFT JOIN items i ON o.item_id = i.id \
     LEFT JOIN users v ON i.vendor_id = v.id \
     LEFT JOIN product_categories pc ON i.category_id = pc.id \
     WHERE u.role = 'customer' \
     GROUP BY u.id \
     ORDER BY u.created_at DESC"
        .to_string()
});

pub static ALL_PRODUCT_CATEGORIES: LazyLock<String> = LazyLock::new(|| {
    format!("SELECT {PRODUCT_CATEGORY_COLUMNS} FROM product_categories ORDER BY created_at DESC")
});

pub static NEW_PRODUCT_CATEGORY_QUERY: LazyLock<String> = LazyLock::new(|| {
    format!(
        "INSERT INTO product_categories(added_by, title, description) \
        VALUES($1, $2, $3)\
        RETURNING {PRODUCT_CATEGORY_COLUMNS}"
    )
});

pub static QUERY_PRODUCT_CATEGORY: LazyLock<String> = LazyLock::new(|| {
    format!("SELECT {PRODUCT_CATEGORY_COLUMNS} FROM product_categories WHERE id = $1")
});
