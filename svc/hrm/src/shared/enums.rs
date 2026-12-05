//! HRM 标准业务枚举集合（单一口径源）。
//!
//! 前后端枚举值必须与这里一致；新增取值需先在此登记，避免自由文本漂移。

/// 标准合同类型（kebab-case）。
pub const CONTRACT_TYPES: [&str; 5] = [
    "labor",       // 劳动合同
    "probation",   // 试用期合同
    "part-time",   // 非全日制协议
    "project",     // 项目合同
    "consulting",  // 顾问 / 劳务合同
];

/// 标准用工类型（kebab-case）。
pub const EMPLOYMENT_TYPES: [&str; 4] = ["full-time", "part-time", "contractor", "intern"];

/// 标准员工在职状态。
pub const EMPLOYEE_STATUS: [&str; 3] = ["active", "probation", "resigned"];

/// 校验合同类型是否属于标准枚举。
pub fn is_valid_contract_type(value: &str) -> bool {
    CONTRACT_TYPES.contains(&value.trim())
}

/// 校验用工类型是否属于标准枚举。
pub fn is_valid_employment_type(value: &str) -> bool {
    EMPLOYMENT_TYPES.contains(&value.trim())
}

/// 校验员工在职状态是否属于标准枚举。
pub fn is_valid_employee_status(value: &str) -> bool {
    EMPLOYEE_STATUS.contains(&value.trim())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn contract_type_accepts_standard_values() {
        for v in CONTRACT_TYPES {
            assert!(is_valid_contract_type(v));
        }
        assert!(!is_valid_contract_type(""));
        assert!(!is_valid_contract_type("full_time"));
        assert!(!is_valid_contract_type("outsourcing"));
    }

    #[test]
    fn employment_type_accepts_standard_values() {
        for v in EMPLOYMENT_TYPES {
            assert!(is_valid_employment_type(v));
        }
        assert!(!is_valid_employment_type(""));
        assert!(!is_valid_employment_type("full_time"));
    }

    #[test]
    fn employee_status_accepts_standard_values() {
        for v in EMPLOYEE_STATUS {
            assert!(is_valid_employee_status(v));
        }
        assert!(!is_valid_employee_status(""));
        assert!(!is_valid_employee_status("inactive"));
        assert!(!is_valid_employee_status("leave"));
    }
}
