use serde::{Deserialize, Serialize};
use sqlx::types::Json;
use sqlx::{FromRow, Row, postgres::PgRow};
use time::OffsetDateTime;
use utoipa::ToSchema;
use validator::{Validate, ValidationError};

#[derive(Debug, Serialize, Deserialize, sqlx::FromRow, ToSchema)]
pub struct Item {
    pub id: i64,
    pub vendor_id: Option<i64>,
    pub category_id: Option<i64>,
    pub title: String,
    pub description: String,
    pub price: f64, //Option<Decimal>,
    pub availability: String,
    pub quantity: Option<i64>,
    pub created_at: OffsetDateTime,
    pub updated_at: Option<OffsetDateTime>,
}

#[derive(Debug, Default, Validate, Deserialize, ToSchema)]
#[serde(default)]
pub struct ItemRequestInput {
    #[validate(custom(function = "validate_not_blank", message = "Title is required"))]
    pub title: String,
    #[validate(custom(
        function = "validate_not_blank",
        message = "Item description is required"
    ))]
    pub description: String,
    #[validate(range(exclusive_min = 0.0, message = "Price must be greater than 0"))]
    pub price: f64,
    #[validate(range(min = 1, message = "Quantity must be at least 1"))]
    pub quantity: i64,
    #[validate(range(min = 1, message = "A valid category ID is required"))]
    pub category_id: i64,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct ItemUpdateRequest {
    pub title: Option<String>,
    pub description: Option<String>,
    pub price: Option<i64>,
    pub quantity: Option<i64>,
    pub availability: Option<String>,
}

impl ItemUpdateRequest {
    pub fn has_no_updates(&self) -> bool {
        let is_blank =
            |opt: &Option<String>| opt.as_deref().map(str::trim).is_none_or(str::is_empty);

        is_blank(&self.title)
            && is_blank(&self.description)
            && is_blank(&self.availability)
            && self.price.is_none()
            && self.quantity.is_none()
    }
}

//Orders
#[derive(Debug, Serialize, Deserialize, sqlx::FromRow, ToSchema)]
pub struct Order {
    pub id: i64,
    pub customer_id: i64,
    pub item_id: i64,
    pub status: String,
    pub created_at: OffsetDateTime,
    pub updated_at: Option<OffsetDateTime>,
}

#[derive(Debug, Deserialize, sqlx::FromRow, ToSchema)]
pub struct OrderRequest {
    pub item_id: i64,
}

//users
#[derive(Debug, Serialize, Deserialize, sqlx::FromRow, ToSchema)]
pub struct User {
    pub id: i64,
    pub name: String,
    pub email: String,
    pub phone: String,
    pub role: String,
    pub created_at: OffsetDateTime,
}

#[derive(Debug, Default, Deserialize, Validate, ToSchema)]
#[serde(default)]
pub struct UserSignUpRequest {
    #[validate(custom(function = "validate_not_blank", message = "Name is required"))]
    pub name: String,

    #[validate(email(message = "Invalid email format"))]
    pub email: String,

    #[validate(custom(function = "validate_not_blank", message = "Phone is required"))]
    pub phone: String,

    #[validate(length(min = 8, message = "Password must be at least 8 characters"))]
    pub password: String,

    #[validate(must_match(other = "password", message = "Passwords do not match"))]
    pub password_confirmation: String,
}

fn validate_not_blank(value: &str) -> Result<(), ValidationError> {
    if value.trim().is_empty() {
        return Err(ValidationError::new("blank"));
    }
    Ok(())
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct EmailVerificationRequest {
    pub email: String,
}

#[derive(Deserialize, ToSchema)]
pub struct NewUser {
    pub name: String,
    pub email: String,
    pub role: String,
    pub phone: String,
    pub password: String, //temporary password -> to be changed by user once they login
}

//Auth
//what the login form sends
#[derive(Deserialize, ToSchema)]
pub struct LoginIput {
    pub email: String,
    pub password: String,
}

//Send as JSON
#[derive(Serialize, ToSchema)]
//what a successful login sends back
pub struct LoginResponse {
    pub token: String,
    //who the user is
    pub user: User,
}

#[derive(sqlx::FromRow)]
//what login needs to check the password
pub struct UserWithHash {
    pub id: i64,
    pub role: String,
    pub password_hash: String,
}

//Read from JSON
#[derive(Deserialize, ToSchema)]
pub struct ChangePasswordInput {
    pub current_password: String,
    pub new_password: String,
}

#[derive(Deserialize, ToSchema)]
pub struct NameUpdateInput {
    pub name: String,
}

#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct OrderDetails {
    pub id: i64,
    pub status: String,
    pub created_at: OffsetDateTime,
    pub updated_at: Option<OffsetDateTime>,
    pub customer: UserSummary,
    pub item: ItemSummary,
}

#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct UserSummary {
    pub id: i64,
    pub name: String,
    pub email: String,
    pub phone: String,
    pub created_at: OffsetDateTime,
    pub updated_at: Option<OffsetDateTime>,
}

#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct ProductDetail {
    pub id: i64,
    pub title: String,
    pub price: f64,
    pub description: String,
    pub availability: String,
    pub quantity: i64,
    pub created_at: OffsetDateTime,
    pub updated_at: Option<OffsetDateTime>,
    pub category: Option<CategoryDetail>,
    pub vendor: Option<UserSummary>,
}

impl<'r> FromRow<'r, PgRow> for ProductDetail {
    fn from_row(row: &'r PgRow) -> Result<Self, sqlx::Error> {
        let category = match row.try_get::<Option<i64>, _>("category_id")? {
            Some(id) => Some(CategoryDetail {
                id,
                title: row.try_get("category_title")?,
                description: row.try_get("category_description")?,
                added_by: row.try_get("category_added_by")?,
                created_at: row.try_get("category_created_at")?,
                updated_at: row.try_get("category_updated_at")?,
            }),
            None => None,
        };

        let vendor = match row.try_get::<Option<i64>, _>("vendor_id")? {
            Some(id) => Some(UserSummary {
                id,
                name: row.try_get("vendor_name")?,
                email: row.try_get("vendor_email")?,
                phone: row.try_get("vendor_phone")?,
                created_at: row.try_get("vendor_created_at")?,
                updated_at: row.try_get("vendor_updated_at")?,
            }),
            None => None,
        };

        Ok(Self {
            id: row.try_get("id")?,
            title: row.try_get("title")?,
            description: row.try_get("description")?,
            availability: row.try_get("availability")?,
            price: row.try_get("price")?,
            quantity: row.try_get("quantity")?,
            created_at: row.try_get("created_at")?,
            updated_at: row.try_get("updated_at")?,
            category,
            vendor,
        })
    }
}
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct ItemSummary {
    pub id: i64,
    pub title: String,
    pub price: f64,
    pub description: String,
    pub availability: String,
    pub quantity: i64,
    pub created_at: OffsetDateTime,
    pub updated_at: Option<OffsetDateTime>,
    pub category: Option<ProductCategory>,
    pub vendor: Option<UserSummary>,
}

// Map flat joined row into nested structs
impl<'r> FromRow<'r, PgRow> for OrderDetails {
    fn from_row(row: &'r PgRow) -> Result<Self, sqlx::Error> {
        let vendor = match row.try_get::<Option<i64>, _>("vendor_id")? {
            Some(id) => Some(UserSummary {
                id,
                name: row.try_get("vendor_name")?,
                email: row.try_get("vendor_email")?,
                phone: row.try_get("vendor_phone")?,
                created_at: row.try_get("vendor_created_at")?,
                updated_at: row.try_get("vendor_updated_at")?,
            }),
            None => None,
        };

        let product_category = match row.try_get::<Option<i64>, _>("category_id")? {
            Some(id) => Some(ProductCategory {
                id,
                added_by: row.try_get("category_added_by")?,
                title: row.try_get("category_title")?,
                description: row.try_get("category_description")?,
                created_at: row.try_get("category_created_at")?,
                updated_at: row.try_get("category_updated_at")?,
            }),
            None => None,
        };

        Ok(Self {
            id: row.try_get("id")?,
            status: row.try_get("status")?,
            created_at: row.try_get("created_at")?,
            updated_at: row.try_get("updated_at")?,
            customer: UserSummary {
                id: row.try_get("customer_id")?,
                name: row.try_get("customer_name")?,
                email: row.try_get("customer_email")?,
                phone: row.try_get("customer_phone")?,
                created_at: row.try_get("customer_created_at")?,
                updated_at: row.try_get("customer_updated_at")?,
            },
            item: ItemSummary {
                id: row.try_get("item_id")?,
                title: row.try_get("item_title")?,
                description: row.try_get("item_description")?,
                price: row.try_get("item_price")?,
                availability: row.try_get("item_availability")?,
                quantity: row.try_get("item_quantity")?,
                created_at: row.try_get("item_created_at")?,
                updated_at: row.try_get("item_updated_at")?,
                category: product_category,
                vendor,
            },
        })
    }
}

#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct CustomerOrderDetails {
    pub id: i64,
    pub status: String,
    pub created_at: OffsetDateTime,
    pub updated_at: Option<OffsetDateTime>,
    pub item: ItemSummary,
}

#[derive(Debug, Serialize, Deserialize, sqlx::FromRow, ToSchema)]
pub struct CustomerWithOrders {
    #[serde(flatten)]
    #[sqlx(flatten)]
    pub customer: User,
    #[schema(value_type = Vec<CustomerOrderDetails>)]
    pub orders: Json<Vec<CustomerOrderDetails>>,
}

#[derive(Debug, Serialize, Deserialize, sqlx::FromRow, ToSchema)]

pub struct ProductCategory {
    pub id: i64,
    pub added_by: i64,
    pub title: String,
    pub description: String,
    pub created_at: OffsetDateTime,
    pub updated_at: Option<OffsetDateTime>,
}

#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct CategoryDetail {
    pub id: i64,
    pub added_by: Option<String>,
    pub title: String,
    pub description: String,
    pub created_at: OffsetDateTime,
    pub updated_at: Option<OffsetDateTime>,
}

#[derive(Debug, Default, Deserialize, Validate, ToSchema)]
#[serde(default)]
pub struct ProductCategoryRequest {
    #[validate(custom(function = "validate_not_blank", message = "Title is required"))]
    pub title: String,
    #[validate(custom(function = "validate_not_blank", message = "Description is required"))]
    pub description: String,
}
