//! 职级档位（P/M）与员工工号号段的通用规范单一映射源。
//!
//! 两套规则在数据治理中拍板（一步到位、通用、典型、规范）：
//!
//! ## 职级档位映射（岗位 level → 档位码 joblevel）
//!
//! 双通道：`P` 专业序列、`M` 管理序列。标准岗位 `level`（1 基层 … 5 高管）
//! 单调映射到一个默认档位；`P7/P8` 为专业专家通道预留，标准岗位暂不映射。
//!
//! | level | 层级含义   | 档位码 | 序列   |
//! |-------|------------|--------|--------|
//! | 1     | 基层/专员  | P5     | 专业   |
//! | 2     | 骨干专员   | P6     | 专业   |
//! | 3     | 部门经理   | M1     | 管理   |
//! | 4     | 总监       | M2     | 管理   |
//! | 5     | 高管       | M2     | 管理   |
//!
//! ## 员工工号号段规范（一次性规整后统一）
//!
//! 工号仅作为员工主数据的展示属性存于 `hrm.employees.employee_number`；
//! 合同/考勤/薪资/绩效/培训等历史单据全部通过 `employee_id`（UUID）外键关联，
//! 不冗余存储工号。因此工号规整不切断历史关联，存量可一次性归入规范号段。
//!
//! 号段分层（4 位顺序号）：
//!
//! | 段           | 号段        | 用途                                   |
//! |--------------|-------------|----------------------------------------|
//! | 系统保留段   | `EMP0000`   | 系统账号（Administrator）隔离，不占员工段、不进人力/薪资统计 |
//! | 正式员工段   | `EMP1001`+  | 在职员工连续递增，新入职取段内最大号 +1 |
//!
//! - 格式：`EMP` + 4 位顺序号（如 `EMP1001`），正则 `^EMP\d{4}$`。
//! - 续号：仅在正式员工段（序号 ≥1001）取现有最大号 +1；系统保留段不参与续号计算。
//! - 已归档（软删）记录工号保持原样、不回收不重排，作为历史痕迹；其不在存活行唯一索引范围内。

/// 系统账号保留工号（隔离段首位）。
pub const SYSTEM_EMPLOYEE_NUMBER: &str = "EMP0000";

/// 正式员工段起始顺序号。
pub const EMPLOYEE_NUMBER_START: i64 = 1001;

/// 全部合法档位码（专业 P5–P8，管理 M1–M2）。
///
/// **字典为权威源**：档位以 `public.core_dict_types.code = 'employee_grade'`
/// 维护（见 [`super::grade_dict`]），本常量只作字典未播种时的兜底与工号/绩效
/// 一类的纯规则映射，不再作为唯一的合法性判据。
pub const GRADES: [&str; 6] = ["P5", "P6", "P7", "P8", "M1", "M2"];

/// 内置档位码的默认中文名（字典缺失时的兜底展示名）。
pub fn grade_default_name(code: &str) -> Option<&'static str> {
    match code.trim() {
        "P5" => Some("专业5级"),
        "P6" => Some("专业6级"),
        "P7" => Some("专业7级"),
        "P8" => Some("专业8级"),
        "M1" => Some("管理1级"),
        "M2" => Some("管理2级"),
        _ => None,
    }
}

/// 岗位 `level` → 默认档位码；无 level 或越界返回 `None`。
pub fn level_to_grade(level: Option<i32>) -> Option<&'static str> {
    match level {
        Some(1) => Some("P5"),
        Some(2) => Some("P6"),
        Some(3) => Some("M1"),
        Some(4) | Some(5) => Some("M2"),
        _ => None,
    }
}

/// 岗位 level 下限（基层/专员）。
pub const POSITION_LEVEL_MIN: i32 = 1;
/// 岗位 level 上限（高管）。
pub const POSITION_LEVEL_MAX: i32 = 5;

/// 校验岗位 level 是否在合法范围（1–5）；未填（None）视为可选、通过。
pub fn is_valid_position_level(level: Option<i32>) -> bool {
    match level {
        Some(l) => (POSITION_LEVEL_MIN..=POSITION_LEVEL_MAX).contains(&l),
        None => true,
    }
}

/// 档位所属序列：`P` 专业、`M` 管理；非法档位返回 `None`。
pub fn grade_track(grade: &str) -> Option<&'static str> {
    match grade {
        g if g.starts_with('P') => Some("P"),
        g if g.starts_with('M') => Some("M"),
        _ => None,
    }
}

/// 校验档位码是否属于合法全集（P5/P6/P7/P8/M1/M2）。
pub fn is_valid_grade(grade: &str) -> bool {
    GRADES.contains(&grade.trim())
}

/// 校验工号是否符合规范格式 `EMPdddd`。
pub fn is_valid_employee_number(s: &str) -> bool {
    let s = s.trim();
    let parts: Vec<&str> = s.split('-').collect();
    match parts.as_slice() {
        // 标准工号：EMP + 3~6 位数字（兼容历史 EMP1001 与短号 EMP001）
        [core] => {
            core.starts_with("EMP")
                && core.len() >= 6
                && core.len() <= 9
                && core[3..].chars().all(|c| c.is_ascii_digit())
        }
        // 带租户前缀：QA26-EMP-014（前缀 2~8 位大写字母/数字）
        [prefix, "EMP", num] => {
            !prefix.is_empty()
                && prefix.len() <= 8
                && prefix
                    .chars()
                    .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit())
                && num.len() >= 3
                && num.len() <= 6
                && num.chars().all(|c| c.is_ascii_digit())
        }
        _ => false,
    }
}

/// 绩效评级字母 → 标准分映射（单一映射源）。
///
/// 评核结果以字母等级展示，落库 `overall_rating/self_rating/manager_rating/final_rating`
/// 为数值分（`BigDecimal`）。下表为各等级的代表标准分（区间下限），区间口径：
///
/// | 评级 | 含义   | 标准分 | 分数区间 |
/// |------|--------|--------|----------|
/// | S    | 卓越   | 95     | 95–100   |
/// | A    | 优秀   | 85     | 85–94    |
/// | B    | 合格   | 75     | 75–84    |
/// | C    | 待改进 | 60     | 60–74    |
/// | D    | 不合格 | 50     | <60      |
pub const PERFORMANCE_RATING_SCORES: [(&str, u32); 5] =
    [("S", 95), ("A", 85), ("B", 75), ("C", 60), ("D", 50)];

/// 全部合法绩效评级字母（规范大写）。
pub const PERFORMANCE_RATING_LETTERS: [&str; 5] = ["S", "A", "B", "C", "D"];

/// 绩效评级字母 → 标准分；忽略大小写与首尾空白，非法字母返回 `None`。
pub fn rating_letter_to_score(letter: &str) -> Option<u32> {
    let key = letter.trim().to_uppercase();
    PERFORMANCE_RATING_SCORES
        .iter()
        .find(|(l, _)| *l == key)
        .map(|(_, score)| *score)
}

/// 判断是否为系统账号保留工号（隔离段）。
pub fn is_system_account_number(s: &str) -> bool {
    s.trim() == SYSTEM_EMPLOYEE_NUMBER
}

/// 依据现有工号列表计算下一个规范员工工号：仅在正式员工段（序号 ≥1001）取最大号 +1，
/// 4 位补零；系统保留段与非规范历史工号不参与计算。无员工号时从段首 `EMP1001` 起。
pub fn next_employee_number(existing: &[&str]) -> String {
    let max = existing
        .iter()
        .filter_map(|s| {
            let s = s.trim();
            if s.len() == 7 && s.starts_with("EMP") {
                let n = s[3..].parse::<i64>().ok()?;
                if n >= EMPLOYEE_NUMBER_START {
                    Some(n)
                } else {
                    None
                }
            } else {
                None
            }
        })
        .max()
        .unwrap_or(EMPLOYEE_NUMBER_START - 1);
    format!("EMP{:04}", max + 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn level_maps_to_grade_monotonically() {
        assert_eq!(level_to_grade(Some(1)), Some("P5"));
        assert_eq!(level_to_grade(Some(2)), Some("P6"));
        assert_eq!(level_to_grade(Some(3)), Some("M1"));
        assert_eq!(level_to_grade(Some(4)), Some("M2"));
        assert_eq!(level_to_grade(Some(5)), Some("M2"));
        assert_eq!(level_to_grade(None), None);
        assert_eq!(level_to_grade(Some(0)), None);
        assert_eq!(level_to_grade(Some(9)), None);
    }

    #[test]
    fn grade_track_classifies() {
        assert_eq!(grade_track("P6"), Some("P"));
        assert_eq!(grade_track("M1"), Some("M"));
        assert_eq!(grade_track("X9"), None);
    }

    #[test]
    fn employee_number_format_validates() {
        assert!(is_valid_employee_number("EMP1001"));
        assert!(!is_valid_employee_number("002"));
        assert!(!is_valid_employee_number("EMP1"));
        assert!(!is_valid_employee_number("EMPABCD"));
        assert!(!is_valid_employee_number(""));
    }

    #[test]
    fn next_number_continuously_increments() {
        assert_eq!(next_employee_number(&[]), "EMP1001");
        assert_eq!(next_employee_number(&["EMP1001", "EMP1006"]), "EMP1007");
        // 非规范历史号不参与计算
        assert_eq!(next_employee_number(&["002", "EMP1003"]), "EMP1004");
        // 系统保留段不参与员工续号
        assert_eq!(next_employee_number(&["EMP0000", "EMP1002"]), "EMP1003");
        assert!(is_system_account_number("EMP0000"));
        assert!(!is_system_account_number("EMP1001"));
    }

    #[test]
    fn rating_letter_maps_to_standard_score() {
        assert_eq!(rating_letter_to_score("S"), Some(95));
        assert_eq!(rating_letter_to_score("A"), Some(85));
        assert_eq!(rating_letter_to_score("B"), Some(75));
        assert_eq!(rating_letter_to_score("C"), Some(60));
        assert_eq!(rating_letter_to_score("D"), Some(50));
        // 忽略大小写与空白
        assert_eq!(rating_letter_to_score(" a "), Some(85));
        // 非法字母返回 None
        assert_eq!(rating_letter_to_score("E"), None);
        assert_eq!(rating_letter_to_score(""), None);
    }

    #[test]
    fn position_level_range_validates() {
        assert!(is_valid_position_level(Some(1)));
        assert!(is_valid_position_level(Some(5)));
        assert!(is_valid_position_level(None));
        assert!(!is_valid_position_level(Some(0)));
        assert!(!is_valid_position_level(Some(6)));
    }

    #[test]
    fn grade_code_validates_against_full_set() {
        for g in GRADES {
            assert!(is_valid_grade(g));
        }
        assert!(!is_valid_grade("P4"));
        assert!(!is_valid_grade("M3"));
        assert!(!is_valid_grade(""));
    }
}
