//! 送货方式唯一值集。
//!
//! 落库列：`scm.supplier_delivery_appointments.delivery_method`（varchar，无 DB 默认）。
//! 值集与前端 `apps/web/src/schemas/scm/deliveryAppointment.ts` 一致：库内只存码值，
//! 展示文案走 i18n（`scm.delivery_appointment.k12/k14/...`）。

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeliveryMethod {
    Road,
    Rail,
    Sea,
    Air,
    Express,
    SelfPickup,
    Other,
}

impl DeliveryMethod {
    pub const DEFAULT: Self = Self::Road;

    pub const DB_VALUES: [&'static str; 7] = [
        "road",
        "rail",
        "sea",
        "air",
        "express",
        "self_pickup",
        "other",
    ];

    #[must_use]
    pub const fn as_db_str(self) -> &'static str {
        match self {
            Self::Road => "road",
            Self::Rail => "rail",
            Self::Sea => "sea",
            Self::Air => "air",
            Self::Express => "express",
            Self::SelfPickup => "self_pickup",
            Self::Other => "other",
        }
    }

    #[must_use]
    pub fn from_db_str(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "road" => Some(Self::Road),
            "rail" => Some(Self::Rail),
            "sea" => Some(Self::Sea),
            "air" => Some(Self::Air),
            "express" => Some(Self::Express),
            "self_pickup" | "self-pickup" | "pickup" => Some(Self::SelfPickup),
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
    fn defaults_and_values_are_stable() {
        assert_eq!(DeliveryMethod::DEFAULT.as_db_str(), "road");
        assert_eq!(
            DeliveryMethod::DB_VALUES,
            [
                "road",
                "rail",
                "sea",
                "air",
                "express",
                "self_pickup",
                "other"
            ]
        );
    }

    #[test]
    fn every_value_roundtrips() {
        for value in DeliveryMethod::DB_VALUES {
            assert_eq!(
                DeliveryMethod::from_db_str(value).map(|v| v.as_db_str()),
                Some(value)
            );
        }
        assert_eq!(DeliveryMethod::from_db_str("公路运输"), None);
    }
}
