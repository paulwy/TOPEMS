//! SCM 询价单（`scm.purchase_inquiries` + `scm.purchase_inquiry_items`）的数据结构。
//!
//! 这两张表此前只有建表语句，没有任何读写端点，导致询价 → 报价 → 比价链路
//! 在第一步就断掉（比价页的 `inquiry_id` 永远只能选到空）。
//!
//! 约定：
//! - `quantity` 在库里是 `numeric(10,2)`，用 `Decimal` 解码，输出为 JSON number；
//! - 所有列表/详情响应同时给 snake_case 与 camelCase 两套键，兼容前端两代写法。

use chrono::{DateTime, Utc};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use sqlx::FromRow;
use utoipa::ToSchema;
use uuid::Uuid;

#[derive(Debug, Clone, FromRow)]
pub struct PurchaseInquiryRow {
    pub id: Uuid,
    pub inquiry_no: String,
    pub title: String,
    pub description: Option<String>,
    pub inquiry_date: DateTime<Utc>,
    pub deadline: Option<DateTime<Utc>>,
    pub status: String,
    pub created_by: Option<Uuid>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, FromRow)]
pub struct PurchaseInquiryItemRow {
    pub id: Uuid,
    pub inquiry_id: Uuid,
    pub item_name: String,
    pub specification: Option<String>,
    pub unit: Option<String>,
    pub quantity: Decimal,
    pub target_price: Option<Decimal>,
    pub remarks: Option<String>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct InquiryItemInput {
    pub item_name: String,
    pub specification: Option<String>,
    pub unit: Option<String>,
    pub quantity: f64,
    pub target_price: Option<f64>,
    pub remarks: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct CreatePurchaseInquiryRequest {
    pub title: String,
    pub description: Option<String>,
    /// 兼容 `YYYY-MM-DD` / RFC3339 / `YYYY-MM-DD HH:MM:SS`
    pub deadline: Option<String>,
    #[serde(default, alias = "item_list", alias = "itemList")]
    pub items: Vec<InquiryItemInput>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct UpdatePurchaseInquiryRequest {
    pub title: Option<String>,
    pub description: Option<String>,
    pub deadline: Option<String>,
    #[serde(default, alias = "item_list", alias = "itemList")]
    pub items: Option<Vec<InquiryItemInput>>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct PurchaseInquiryQueryParams {
    pub page: Option<i64>,
    #[serde(alias = "pageSize")]
    pub page_size: Option<i64>,
    pub search: Option<String>,
    pub status: Option<String>,
}
