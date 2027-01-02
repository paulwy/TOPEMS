use chrono::{DateTime, Utc};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use sqlx::FromRow;
use utoipa::ToSchema;
use uuid::Uuid;

/// T47：供应商-物料供应关系（供应能力主数据）
///
/// MRP 运算按这张表给采购建议挑供应商，采购申请/订单也靠它带出参考单价。
/// 表此前只有 DB 与 srm 侧的一套同名表，SCM 页面既没有入口也没有 API。
#[derive(Debug, Clone, FromRow, Serialize, Deserialize)]
pub struct SupplierProduct {
    pub id: Uuid,
    /// 供应商侧产品编号（租户内唯一）
    pub product_no: String,
    pub supplier_id: Option<Uuid>,
    /// 展示名称（默认取物料名）
    pub name: String,
    pub description: Option<String>,
    pub category: Option<String>,
    pub unit: Option<String>,
    /// 金额：契约要求全链 Decimal（numeric 列），出网为字符串
    pub unit_price: Option<Decimal>,
    pub currency: String,
    pub min_order_qty: Option<i32>,
    pub lead_time_days: Option<i32>,
    /// 同一物料多家供应商时的优选顺序（1 最优）
    pub priority: i32,
    pub status: String,
    pub specifications: Option<String>,
    /// 关联的物料编码（MRP / 采购申请按它匹配供应商）
    pub material_code: Option<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,

    /// 列表 JOIN 出来的供应商编码与本地化名称（非表列）
    #[sqlx(default)]
    pub supplier_no: Option<String>,
    #[sqlx(default)]
    pub supplier_name: Option<String>,
}

#[derive(Debug, Clone, Deserialize, Serialize, ToSchema)]
pub struct CreateSupplierProductRequest {
    /// 留空则自动生成 SP-{8 位}
    #[serde(default)]
    pub product_no: Option<String>,
    pub supplier_id: Uuid,
    pub name: String,
    #[serde(default)]
    pub material_code: Option<String>,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub category: Option<String>,
    #[serde(default)]
    pub unit: Option<String>,
    #[serde(default)]
    pub unit_price: Option<Decimal>,
    #[serde(default)]
    pub currency: Option<String>,
    #[serde(default)]
    pub min_order_qty: Option<i32>,
    #[serde(default)]
    pub lead_time_days: Option<i32>,
    #[serde(default)]
    pub priority: Option<i32>,
    #[serde(default)]
    pub status: Option<String>,
    #[serde(default)]
    pub specifications: Option<String>,
}

#[derive(Debug, Clone, Deserialize, Serialize, Default, ToSchema)]
pub struct UpdateSupplierProductRequest {
    #[serde(default)]
    pub product_no: Option<String>,
    #[serde(default)]
    pub supplier_id: Option<Uuid>,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub material_code: Option<String>,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub category: Option<String>,
    #[serde(default)]
    pub unit: Option<String>,
    #[serde(default)]
    pub unit_price: Option<Decimal>,
    #[serde(default)]
    pub currency: Option<String>,
    #[serde(default)]
    pub min_order_qty: Option<i32>,
    #[serde(default)]
    pub lead_time_days: Option<i32>,
    #[serde(default)]
    pub priority: Option<i32>,
    #[serde(default)]
    pub status: Option<String>,
    #[serde(default)]
    pub specifications: Option<String>,
}
