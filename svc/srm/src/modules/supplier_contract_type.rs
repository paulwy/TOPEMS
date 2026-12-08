//! 供应商合同类型唯一值集。
//!
//! 落库列：`srm.supplier_contracts.contract_type`（varchar NOT NULL，无 DB 默认）。
//! 值集与前端 `apps/web/src/schemas/srm/contract.ts` 一致：库内只存码值，
//! 展示文案走 i18n（`srm.contract.k7/k9/k11/k13/k15`）。

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SupplierContractType {
    Purchase,
    Sales,
    Service,
    Framework,
    Other,
}

impl SupplierContractType {
    pub const DEFAULT: Self = Self::Purchase;

    pub const DB_VALUES: [&'static str; 5] =
        ["purchase", "sales", "service", "framework", "other"];

    #[must_use]
    pub const fn as_db_str(self) -> &'static str {
        match self {
            Self::Purchase => "purchase",
            Self::Sales => "sales",
            Self::Service => "service",
            Self::Framework => "framework",
            Self::Other => "other",
        }
    }

    #[must_use]
    pub fn from_db_str(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "purchase" => Some(Self::Purchase),
            "sales" => Some(Self::Sales),
            "service" => Some(Self::Service),
            "framework" => Some(Self::Framework),
            "other" => Some(Self::Other),
            _ => None,
        }
    }

    #[must_use]
    pub fn allowed_hint() -> String {
        Self::DB_VALUES.join("/")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_value_roundtrips() {
        for value in SupplierContractType::DB_VALUES {
            assert_eq!(
                SupplierContractType::from_db_str(value).map(|v| v.as_db_str()),
                Some(value)
            );
        }
        assert_eq!(SupplierContractType::from_db_str("采购合同"), None);
    }

    #[test]
    fn default_is_purchase() {
        assert_eq!(SupplierContractType::DEFAULT.as_db_str(), "purchase");
    }
}
