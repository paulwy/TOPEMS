use chrono::{DateTime, NaiveDate, Utc};
use rust_decimal::Decimal;

use serde::{Deserialize, Serialize};
use serde_json::Value;
use sqlx::FromRow;
use utoipa::ToSchema;
use uuid::Uuid;

use super::uuid_helpers::{option_date_time, option_uuid};

/// Decimal 序列化为 JSON 数字而非字符串（rust_decimal 默认 serde 输出字符串，
/// 前端数字运算/统计会因类型变化崩溃；DB numeric 精度不受影响）。
/// 同时兼容数字/字符串反序列化输入。
mod decimal_number {
    use rust_decimal::prelude::{FromPrimitive, ToPrimitive};
    use rust_decimal::Decimal;
    use serde::{Deserialize, Deserializer, Serializer};

    pub fn serialize<S: Serializer>(v: &Option<Decimal>, s: S) -> Result<S::Ok, S::Error> {
        match v {
            Some(d) => s.serialize_f64(d.to_f64().unwrap_or(0.0)),
            None => s.serialize_none(),
        }
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Option<Decimal>, D::Error> {
        let v = serde_json::Value::deserialize(d)?;
        Ok(match v {
            serde_json::Value::Null => None,
            serde_json::Value::Number(n) => n.as_f64().and_then(Decimal::from_f64),
            serde_json::Value::String(s) => s.parse::<Decimal>().ok(),
            _ => None,
        })
    }
}

#[derive(Debug, Clone, FromRow, Serialize, Deserialize, ToSchema)]
pub struct Asset {
    pub id: Uuid,
    pub asset_number: String,
    pub name: String,
    pub category: Option<String>,
    pub brand: Option<String>,
    pub model: Option<String>,
    pub purchase_date: Option<DateTime<Utc>>,
    #[serde(
        default,
        with = "decimal_number",
        skip_serializing_if = "Option::is_none"
    )]
    pub purchase_amount: Option<Decimal>,
    pub location: Option<String>,
    pub responsible_id: Option<Uuid>,
    pub status: String,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    // 设备专用字段
    pub serial_number: Option<String>,
    pub manufacturer: Option<String>,
    #[serde(
        default,
        with = "decimal_number",
        skip_serializing_if = "Option::is_none"
    )]
    pub rated_power: Option<Decimal>,
    #[serde(
        default,
        with = "decimal_number",
        skip_serializing_if = "Option::is_none"
    )]
    pub rated_voltage: Option<Decimal>,
    #[serde(
        default,
        with = "decimal_number",
        skip_serializing_if = "Option::is_none"
    )]
    pub rated_current: Option<Decimal>,
    pub specifications: Option<Value>,
    pub image_url: Option<String>,
    pub department: Option<String>,
}

#[derive(Debug, Clone, Deserialize, Serialize, ToSchema)]
pub struct CreateAssetRequest {
    pub asset_number: String,
    pub name: String,
    pub category: Option<String>,
    pub brand: Option<String>,
    pub model: Option<String>,
    #[serde(default, with = "option_date_time")]
    pub purchase_date: Option<DateTime<Utc>>,
    pub purchase_amount: Option<Decimal>,
    pub location: Option<String>,
    #[serde(default, with = "option_uuid")]
    pub responsible_id: Option<Uuid>,
    // 设备专用字段
    pub serial_number: Option<String>,
    pub manufacturer: Option<String>,
    pub rated_power: Option<Decimal>,
    pub rated_voltage: Option<Decimal>,
    pub rated_current: Option<Decimal>,
    pub specifications: Option<Value>,
    pub image_url: Option<String>,
    pub department: Option<String>,
}

#[derive(Debug, Clone, Deserialize, Serialize, ToSchema)]
pub struct UpdateAssetRequest {
    pub name: Option<String>,
    pub category: Option<String>,
    pub brand: Option<String>,
    pub model: Option<String>,
    #[serde(default, with = "option_date_time")]
    pub purchase_date: Option<DateTime<Utc>>,
    pub purchase_amount: Option<Decimal>,
    pub location: Option<String>,
    #[serde(default, with = "option_uuid")]
    pub responsible_id: Option<Uuid>,
    pub status: Option<String>,
    // 设备专用字段
    pub serial_number: Option<String>,
    pub manufacturer: Option<String>,
    pub rated_power: Option<Decimal>,
    pub rated_voltage: Option<Decimal>,
    pub rated_current: Option<Decimal>,
    pub specifications: Option<Value>,
    pub image_url: Option<String>,
    pub department: Option<String>,
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]
mod tests {
    use super::*;
    use chrono::Utc;
    use rust_decimal::prelude::FromPrimitive;
    use serde_json::json;

    fn dec(f: f64) -> Decimal {
        Decimal::from_f64(f).unwrap()
    }

    fn sample_uuid() -> Uuid {
        Uuid::parse_str("550e8400-e29b-41d4-a716-446655440000").unwrap()
    }

    #[test]
    fn test_asset_serde_roundtrip_full() {
        let a = Asset {
            id: sample_uuid(),
            asset_number: "AST-001".into(),
            name: "联想笔记本".into(),
            category: Some("电子设备".into()),
            brand: Some("联想".into()),
            model: Some("ThinkPad X1".into()),
            purchase_date: Some(Utc::now()),
            purchase_amount: Some(dec(12999.99)),
            location: Some("北京总部3楼".into()),
            responsible_id: Some(sample_uuid()),
            status: "in_use".into(),
            created_at: Utc::now(),
            updated_at: Utc::now(),
            serial_number: Some("SN123456".into()),
            manufacturer: Some("联想集团".into()),
            rated_power: Some(dec(65.0)),
            rated_voltage: Some(dec(220.0)),
            rated_current: Some(dec(0.5)),
            specifications: Some(json!({"cpu": "i7", "ram": "16GB"})),
            image_url: Some("https://img.example.com/a.jpg".into()),
            department: Some("技术部".into()),
        };
        let v = serde_json::to_value(&a).unwrap();
        let a2: Asset = serde_json::from_value(v).unwrap();
        assert_eq!(a.id, a2.id);
        assert_eq!(a.asset_number, a2.asset_number);
        assert_eq!(a.name, a2.name);
        assert_eq!(a.category, a2.category);
        assert_eq!(a.brand, a2.brand);
        assert_eq!(a.model, a2.model);
        assert_eq!(a.purchase_amount, a2.purchase_amount);
        assert_eq!(a.location, a2.location);
        assert_eq!(a.responsible_id, a2.responsible_id);
        assert_eq!(a.status, a2.status);
        assert_eq!(a.serial_number, a2.serial_number);
        assert_eq!(a.manufacturer, a2.manufacturer);
        assert_eq!(a.rated_power, a2.rated_power);
        assert_eq!(a.rated_voltage, a2.rated_voltage);
        assert_eq!(a.rated_current, a2.rated_current);
        assert_eq!(a.specifications, a2.specifications);
        assert_eq!(a.image_url, a2.image_url);
        assert_eq!(a.department, a2.department);
    }

    #[test]
    fn test_asset_minimal_all_optionals_none() {
        let a = Asset {
            id: sample_uuid(),
            asset_number: "AST-002".into(),
            name: "办公桌".into(),
            category: None,
            brand: None,
            model: None,
            purchase_date: None,
            purchase_amount: None,
            location: None,
            responsible_id: None,
            status: "idle".into(),
            created_at: Utc::now(),
            updated_at: Utc::now(),
            serial_number: None,
            manufacturer: None,
            rated_power: None,
            rated_voltage: None,
            rated_current: None,
            specifications: None,
            image_url: None,
            department: None,
        };
        let s = serde_json::to_string(&a).unwrap();
        let a2: Asset = serde_json::from_str(&s).unwrap();
        assert_eq!(a.asset_number, a2.asset_number);
        assert!(a2.category.is_none());
        assert!(a2.brand.is_none());
        assert!(a2.purchase_date.is_none());
        assert!(a2.purchase_amount.is_none());
        assert!(a2.responsible_id.is_none());
        assert!(a2.serial_number.is_none());
    }

    #[test]
    fn test_asset_clone() {
        let a = Asset {
            id: sample_uuid(),
            asset_number: "X".into(),
            name: "Y".into(),
            category: None,
            brand: None,
            model: None,
            purchase_date: None,
            purchase_amount: Some(dec(0.0)),
            location: None,
            responsible_id: None,
            status: "active".into(),
            created_at: Utc::now(),
            updated_at: Utc::now(),
            serial_number: None,
            manufacturer: None,
            rated_power: None,
            rated_voltage: None,
            rated_current: None,
            specifications: None,
            image_url: None,
            department: None,
        };
        let a2 = a.clone();
        assert_eq!(a.id, a2.id);
        assert_eq!(a.name, a2.name);
    }

    #[test]
    fn test_asset_negative_purchase_amount() {
        let a = Asset {
            id: sample_uuid(),
            asset_number: "A".into(),
            name: "B".into(),
            category: None,
            brand: None,
            model: None,
            purchase_date: None,
            purchase_amount: Some(dec(-500.0)),
            location: None,
            responsible_id: None,
            status: "retired".into(),
            created_at: Utc::now(),
            updated_at: Utc::now(),
            serial_number: None,
            manufacturer: None,
            rated_power: None,
            rated_voltage: None,
            rated_current: None,
            specifications: None,
            image_url: None,
            department: None,
        };
        let s = serde_json::to_string(&a).unwrap();
        let a2: Asset = serde_json::from_str(&s).unwrap();
        assert_eq!(a2.purchase_amount, Some(dec(-500.0)));
    }

    #[test]
    fn test_asset_large_specifications_json() {
        let a = Asset {
            id: sample_uuid(),
            asset_number: "EQ-999".into(),
            name: "大型设备".into(),
            category: Some("机械".into()),
            brand: None,
            model: None,
            purchase_date: None,
            purchase_amount: Some(dec(999999.99)),
            location: None,
            responsible_id: None,
            status: "in_use".into(),
            created_at: Utc::now(),
            updated_at: Utc::now(),
            serial_number: None,
            manufacturer: None,
            rated_power: Some(dec(10000.0)),
            rated_voltage: Some(dec(380.0)),
            rated_current: Some(dec(50.0)),
            specifications: Some(json!({
                "parts": ["电机", "传送带", "控制器"],
                "warranty_years": 5,
                "maintenance": {
                    "interval_days": 90,
                    "last_date": "2025-01-01"
                }
            })),
            image_url: None,
            department: None,
        };
        let v = serde_json::to_value(&a).unwrap();
        let a2: Asset = serde_json::from_value(v).unwrap();
        let specs = a2.specifications.unwrap();
        assert_eq!(specs["parts"][0], "电机");
        assert_eq!(specs["warranty_years"], 5);
    }

    #[test]
    fn test_create_asset_request_full() {
        let req = CreateAssetRequest {
            asset_number: "NEW-001".into(),
            name: "新资产".into(),
            category: Some("IT".into()),
            brand: Some("Dell".into()),
            model: Some("XPS".into()),
            purchase_date: Some(Utc::now()),
            purchase_amount: Some(dec(5000.0)),
            location: Some("上海".into()),
            responsible_id: Some(sample_uuid()),
            serial_number: Some("SN777".into()),
            manufacturer: Some("戴尔".into()),
            rated_power: Some(dec(100.0)),
            rated_voltage: Some(dec(220.0)),
            rated_current: Some(dec(0.8)),
            specifications: Some(json!({"hdd": "1TB"})),
            image_url: Some("http://x.com/a.png".into()),
            department: Some("财务部".into()),
        };
        let v = serde_json::to_value(&req).unwrap();
        let req2: CreateAssetRequest = serde_json::from_value(v).unwrap();
        assert_eq!(req.asset_number, req2.asset_number);
        assert_eq!(req.responsible_id, req2.responsible_id);
        assert_eq!(req.department, req2.department);
    }

    #[test]
    fn test_create_asset_request_minimal() {
        let req = CreateAssetRequest {
            asset_number: "M-1".into(),
            name: "最小资产".into(),
            category: None,
            brand: None,
            model: None,
            purchase_date: None,
            purchase_amount: None,
            location: None,
            responsible_id: None,
            serial_number: None,
            manufacturer: None,
            rated_power: None,
            rated_voltage: None,
            rated_current: None,
            specifications: None,
            image_url: None,
            department: None,
        };
        let s = serde_json::to_string(&req).unwrap();
        let req2: CreateAssetRequest = serde_json::from_str(&s).unwrap();
        assert_eq!(req2.asset_number, "M-1");
        assert!(req2.category.is_none());
    }

    #[test]
    fn test_update_asset_request_all_none() {
        let req = UpdateAssetRequest {
            name: None,
            category: None,
            brand: None,
            model: None,
            purchase_date: None,
            purchase_amount: None,
            location: None,
            responsible_id: None,
            status: None,
            serial_number: None,
            manufacturer: None,
            rated_power: None,
            rated_voltage: None,
            rated_current: None,
            specifications: None,
            image_url: None,
            department: None,
        };
        let v = serde_json::to_value(&req).unwrap();
        let req2: UpdateAssetRequest = serde_json::from_value(v).unwrap();
        assert!(req2.name.is_none());
        assert!(req2.status.is_none());
    }

    #[test]
    fn test_update_asset_request_mixed() {
        let req = UpdateAssetRequest {
            name: Some("新名称".into()),
            category: None,
            brand: Some("新品牌".into()),
            model: None,
            purchase_date: None,
            purchase_amount: Some(dec(100.0)),
            location: None,
            responsible_id: Some(sample_uuid()),
            status: Some("in_repair".into()),
            serial_number: None,
            manufacturer: None,
            rated_power: None,
            rated_voltage: None,
            rated_current: None,
            specifications: None,
            image_url: Some("http://new.img".into()),
            department: None,
        };
        let v = serde_json::to_value(&req).unwrap();
        let req2: UpdateAssetRequest = serde_json::from_value(v).unwrap();
        assert_eq!(req2.name, Some("新名称".into()));
        assert_eq!(req2.brand, Some("新品牌".into()));
        assert_eq!(req2.purchase_amount, Some(dec(100.0)));
        assert_eq!(req2.responsible_id, Some(sample_uuid()));
        assert_eq!(req2.status, Some("in_repair".into()));
    }

    #[test]
    fn test_create_asset_request_responsible_id_null_serializes() {
        #[derive(Debug, Serialize, Deserialize)]
        struct Wrapper {
            #[serde(default, with = "option_uuid")]
            rid: Option<Uuid>,
        }
        let w = Wrapper { rid: None };
        let v = serde_json::to_value(&w).unwrap();
        assert_eq!(v["rid"], json!(null));
    }
}

/// 固定资产调拨台账（QA-0025）。一行 = 一次调拨，追加式、无审批状态机。
#[derive(Debug, Clone, FromRow, Serialize, Deserialize, ToSchema)]
pub struct AssetTransfer {
    pub id: Uuid,
    pub tenant_id: Option<Uuid>,
    pub company_id: Option<Uuid>,
    pub asset_id: Uuid,
    pub asset_number: Option<String>,
    pub asset_name: Option<String>,
    pub from_department_id: Option<Uuid>,
    pub from_department_name: Option<String>,
    pub from_location: Option<String>,
    pub to_department_id: Option<Uuid>,
    pub to_department_name: Option<String>,
    pub to_location: Option<String>,
    pub responsible_id: Option<Uuid>,
    pub responsible_name: Option<String>,
    pub transfer_date: NaiveDate,
    pub reason: String,
    pub description: Option<String>,
    pub applicant_id: Option<Uuid>,
    pub applicant_name: Option<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub deleted_at: Option<DateTime<Utc>>,
}

/// 创建调拨申请。from_* 可空：为空时由后端从资产当前值回填；
/// to_department_name 与 to_department_id 至少给一个（前端同时给）。
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct CreateAssetTransferRequest {
    pub asset_id: Uuid,

    #[serde(default, with = "option_uuid")]
    pub from_department_id: Option<Uuid>,
    pub from_department: Option<String>,
    pub from_location: Option<String>,

    #[serde(default, with = "option_uuid")]
    pub to_department_id: Option<Uuid>,
    pub to_department: Option<String>,
    pub to_location: Option<String>,

    #[serde(default, with = "option_uuid")]
    pub responsible_id: Option<Uuid>,
    /// 经办人姓名（前端允许只填文本，不强制关联用户）。
    pub responsible_person: Option<String>,

    pub transfer_date: NaiveDate,
    pub reason: String,
    pub description: Option<String>,
}
