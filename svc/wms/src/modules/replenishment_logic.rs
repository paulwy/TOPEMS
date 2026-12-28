//! 补货计算库（纯函数，无 IO）。
//!
//! 口径约定（2026-12-28 收敛）：
//! - 所有输入先做**非负有限化**：负数、NaN、±∞ 一律按 0 处理。负可用库存来自未确认出库的
//!   账面欠账，不能当成「缺口更大」去放大补货量；负提前期 / 负服务水平 / 负日均消耗会算出
//!   负安全库存和负补货点，都属输入异常，钳到 0 比把异常值一路传下去更安全。
//! - 输出再钳一次，保证调用方拿到的永远是 `>= 0` 的量。
//!
//! 注意：本模块是**计算库**，不是 handler，不要给它挂 `#[utoipa::path]`。
//! 历史的 `calculate_safety_stock` 挂过
//! `path = "/api/wms/smart-replenishment/safety-stock/calculate"`，与
//! `smart_replenishment::safety_stock::calculate_safety_stock`（真实 handler）同 path + method
//! 在 spec 里注册了两次，那条接口最终长什么样取决于合并顺序。

/// 非负有限化：负数、NaN、±∞ → 0。
fn non_negative(value: f64) -> f64 {
    if value.is_finite() && value > 0.0 {
        value
    } else {
        0.0
    }
}

/// 建议补货量。
///
/// - 配了最大库存（`max_stock > 0`）：min-max 策略，补到最大库存为止；
/// - 没配最大库存：按 `补货点 + 日均消耗 × 提前期 - 可用库存` 兜底。
///
/// 负可用库存按 0 计：否则 `max_stock - (-100)` 会让建议量比最大库存还多 100，
/// 补完直接超储（旧实现直接相减，旧测试把 600 写成了预期）。
#[allow(clippy::as_conversions)]
pub fn calculate_suggested_quantity(
    available_stock: f64,
    max_stock: f64,
    reorder_point: f64,
    consumption_rate: f64,
    lead_time_days: i32,
) -> f64 {
    let available = non_negative(available_stock);
    let max_stock = non_negative(max_stock);
    if max_stock > 0.0 {
        non_negative(max_stock - available)
    } else {
        let lead_time_demand = non_negative(consumption_rate) * f64::from(lead_time_days.max(0));
        non_negative(non_negative(reorder_point) + lead_time_demand - available)
    }
}

/// 补货优先级：低于安全库存 → urgent，低于补货点 → high，否则 medium。
pub fn calculate_priority(available_stock: f64, safety_stock: f64, reorder_point: f64) -> String {
    let available = non_negative(available_stock);
    let safety = non_negative(safety_stock);
    let reorder = non_negative(reorder_point);
    if available < safety {
        "urgent".to_string()
    } else if available < reorder {
        "high".to_string()
    } else {
        "medium".to_string()
    }
}

pub fn calculate_trigger_type(rule_id_exists: bool) -> String {
    if rule_id_exists {
        "rule_based".to_string()
    } else {
        "stock_based".to_string()
    }
}

/// 安全库存 = 日均消耗 × 提前期 × 服务水平系数。
#[allow(clippy::as_conversions)]
pub fn calculate_safety_stock(
    avg_daily_consumption: f64,
    lead_time_days: i32,
    safety_factor: f64,
) -> f64 {
    non_negative(
        non_negative(avg_daily_consumption)
            * f64::from(lead_time_days.max(0))
            * non_negative(safety_factor),
    )
}

/// 补货点 = 提前期消耗 + 安全库存。
#[allow(clippy::as_conversions)]
pub fn calculate_reorder_point(
    avg_daily_consumption: f64,
    lead_time_days: i32,
    safety_stock: f64,
) -> f64 {
    non_negative(
        non_negative(avg_daily_consumption) * f64::from(lead_time_days.max(0))
            + non_negative(safety_stock),
    )
}

/// (min_stock, max_stock)：min 取安全库存，max 取「日均消耗 × 覆盖天数」。
///
/// 不在这里替调用方纠正 `max < min` 的配置错误（服务水平过高或覆盖天数过短），
/// 这种情况应在配置层校验，避免把错误参数静默改成看似合理的结果。
#[allow(clippy::as_conversions)]
pub fn calculate_min_max_stock(
    avg_daily_consumption: f64,
    lead_time_days: i32,
    safety_factor: f64,
    days_of_stock: i32,
) -> (f64, f64) {
    let min_stock = calculate_safety_stock(avg_daily_consumption, lead_time_days, safety_factor);
    let max_stock =
        non_negative(non_negative(avg_daily_consumption) * f64::from(days_of_stock.max(0)));
    (min_stock, max_stock)
}

/// 是否该生成补货需求。
///
/// 触发口径（原实现是 `available < reorder_point || suggested > 0`，等于「低于最大库存就触发」，
/// 补货点形同虚设，min-max 策略天天出建议）：
/// - 配了补货点（`reorder_point > 0`）：**只有跌破补货点才触发**，建议量只决定补多少；
/// - 没配补货点（纯 min-max）：`suggested > 0`（低于最大库存）即触发；
/// - `suggested <= 0` 且未跌破补货点：不触发。
pub fn determine_replenishment_needed(
    available_stock: f64,
    reorder_point: f64,
    suggested_quantity: f64,
    rule_based_only: bool,
    rule_exists: bool,
) -> bool {
    if rule_based_only && !rule_exists {
        return false;
    }
    let available = non_negative(available_stock);
    let reorder_point = non_negative(reorder_point);
    let suggested = non_negative(suggested_quantity);
    if reorder_point > 0.0 {
        // 跌破补货点即触发；此时若建议量为 0，说明 max_stock 配得比当前库存还低，
        // 属配置错误，由调用方把 suggested_quantity 一起暴露给用户。
        available < reorder_point
    } else {
        suggested > 0.0
    }
}

/// 安全库存试算入参。全部字段都可缺省（业务默认值由调用方决定），
/// 关键项缺失由调用方报 400，不要在这里猜。
#[derive(Debug, Clone, Copy, Default)]
pub struct SafetyStockInputs {
    pub available_stock: f64,
    pub avg_daily_consumption: f64,
    pub lead_time_days: i32,
    pub safety_factor: f64,
    /// 覆盖天数；<= 0 表示未配置，此时 max_stock 取入参 `max_stock`
    pub days_of_stock: i32,
    pub max_stock: f64,
}

/// 安全库存试算结果（不落库，只回显）。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SafetyStockPreview {
    pub safety_stock: f64,
    pub reorder_point: f64,
    pub min_stock: f64,
    pub max_stock: f64,
    pub suggested_quantity: f64,
}

/// 按公式试算安全库存 / 补货点 / min-max / 建议补货量。
///
/// 覆盖天数没配（`days_of_stock <= 0`）时 `max_stock` 退回入参值，
/// 避免「试算结果 max=0」让建议补货量直接归零、看起来像一切正常。
pub fn preview_safety_stock(inputs: &SafetyStockInputs) -> SafetyStockPreview {
    let safety_stock = calculate_safety_stock(
        inputs.avg_daily_consumption,
        inputs.lead_time_days,
        inputs.safety_factor,
    );
    let reorder_point = calculate_reorder_point(
        inputs.avg_daily_consumption,
        inputs.lead_time_days,
        safety_stock,
    );
    let (min_stock, max_from_days) = calculate_min_max_stock(
        inputs.avg_daily_consumption,
        inputs.lead_time_days,
        inputs.safety_factor,
        inputs.days_of_stock,
    );
    let max_stock = if max_from_days > 0.0 {
        max_from_days
    } else {
        non_negative(inputs.max_stock)
    };
    let suggested_quantity = calculate_suggested_quantity(
        inputs.available_stock,
        max_stock,
        reorder_point,
        inputs.avg_daily_consumption,
        inputs.lead_time_days,
    );
    SafetyStockPreview {
        safety_stock,
        reorder_point,
        min_stock,
        max_stock,
        suggested_quantity,
    }
}

#[cfg(test)]
#[allow(clippy::as_conversions)]
mod tests {
    use super::*;

    fn approx_eq(a: f64, b: f64) -> bool {
        (a - b).abs() < 0.001
    }

    // -----------------------------------------------------------------------
    // calculate_suggested_quantity
    // -----------------------------------------------------------------------

    #[test]
    fn test_suggested_qty_with_max_stock_below() {
        // max_stock 分支: max(0, 500 - 200) = 300
        assert!(approx_eq(
            calculate_suggested_quantity(200.0, 500.0, 100.0, 10.0, 5),
            300.0
        ));
    }

    #[test]
    fn test_suggested_qty_with_max_stock_exceeds() {
        // available_stock >= max_stock → 0
        assert_eq!(
            calculate_suggested_quantity(600.0, 500.0, 100.0, 10.0, 5),
            0.0
        );
        assert_eq!(
            calculate_suggested_quantity(500.0, 500.0, 100.0, 10.0, 5),
            0.0
        );
    }

    #[test]
    fn test_suggested_qty_without_max_stock_fallback_formula() {
        // max_stock <= 0 → fallback: reorder_point + consumption*leadtime - available
        // 100 + 10*5 - 80 = 70
        assert!(approx_eq(
            calculate_suggested_quantity(80.0, 0.0, 100.0, 10.0, 5),
            70.0
        ));
        // negative → clamp to 0
        assert_eq!(
            calculate_suggested_quantity(300.0, 0.0, 100.0, 10.0, 5),
            0.0
        );
    }

    #[test]
    fn test_suggested_qty_with_negative_max_stock() {
        // max_stock < 0 → 视为未配置，走 fallback：100 + 50 - 300 < 0 → 0
        assert_eq!(
            calculate_suggested_quantity(300.0, -10.0, 100.0, 10.0, 5),
            0.0
        );
    }

    #[test]
    fn test_suggested_qty_negative_available_counts_as_zero() {
        // 负可用库存按 0 计：补到最大库存为止，不会补出 600（超储）
        assert!(approx_eq(
            calculate_suggested_quantity(-100.0, 500.0, 100.0, 10.0, 5),
            500.0
        ));
        // fallback 分支同理：100 + 50 - 0 = 150
        assert!(approx_eq(
            calculate_suggested_quantity(-100.0, 0.0, 100.0, 10.0, 5),
            150.0
        ));
    }

    #[test]
    fn test_suggested_qty_zero_consumption_with_fallback() {
        // max_stock=0 fallback: reorder + 0*lt - available
        let r = calculate_suggested_quantity(50.0, 0.0, 100.0, 0.0, 5);
        assert!(approx_eq(r, 50.0));
    }

    #[test]
    fn test_suggested_qty_non_finite_inputs_are_zeroed() {
        // NaN / ±∞ 一律按 0：max 落 0 → fallback 100 + 10*5 - 0 = 150
        assert!(approx_eq(
            calculate_suggested_quantity(f64::NAN, f64::INFINITY, 100.0, 10.0, 5),
            150.0
        ));
        assert!(approx_eq(
            calculate_suggested_quantity(f64::NEG_INFINITY, 500.0, 100.0, 10.0, 5),
            500.0
        ));
    }

    #[test]
    fn test_suggested_qty_negative_lead_time_is_zeroed() {
        // 负提前期按 0：fallback 100 + 0 - 80 = 20
        assert!(approx_eq(
            calculate_suggested_quantity(80.0, 0.0, 100.0, 10.0, -5),
            20.0
        ));
    }

    // -----------------------------------------------------------------------
    // calculate_priority
    // -----------------------------------------------------------------------

    #[test]
    fn test_priority_urgent() {
        // available_stock < safety_stock
        assert_eq!(calculate_priority(5.0, 20.0, 50.0), "urgent");
        assert_eq!(calculate_priority(19.0, 20.0, 50.0), "urgent");
    }

    #[test]
    fn test_priority_high() {
        // safety_stock <= available < reorder_point
        assert_eq!(calculate_priority(20.0, 20.0, 50.0), "high"); // exactly safety_stock
        assert_eq!(calculate_priority(35.0, 20.0, 50.0), "high");
        assert_eq!(calculate_priority(49.0, 20.0, 50.0), "high");
    }

    #[test]
    fn test_priority_medium() {
        // available >= reorder_point
        assert_eq!(calculate_priority(50.0, 20.0, 50.0), "medium"); // exactly reorder
        assert_eq!(calculate_priority(100.0, 20.0, 50.0), "medium");
    }

    #[test]
    fn test_priority_all_zero() {
        // 0 >= 0 → medium
        assert_eq!(calculate_priority(0.0, 0.0, 0.0), "medium");
    }

    #[test]
    fn test_priority_with_negative_available() {
        // 负可用库存按 0 → 低于安全库存 → urgent
        assert_eq!(calculate_priority(-10.0, 20.0, 50.0), "urgent");
    }

    #[test]
    fn test_priority_negative_thresholds_are_zeroed() {
        // 负安全库存 / 负补货点按 0：available=0 时既不 urgent 也不 high
        assert_eq!(calculate_priority(0.0, -20.0, -50.0), "medium");
        // 只要补货点为正，0 库存仍判 high
        assert_eq!(calculate_priority(0.0, -20.0, 50.0), "high");
    }

    // -----------------------------------------------------------------------
    // calculate_trigger_type
    // -----------------------------------------------------------------------

    #[test]
    fn test_trigger_type_rule_based() {
        assert_eq!(calculate_trigger_type(true), "rule_based");
    }

    #[test]
    fn test_trigger_type_stock_based() {
        assert_eq!(calculate_trigger_type(false), "stock_based");
    }

    // -----------------------------------------------------------------------
    // calculate_safety_stock
    // -----------------------------------------------------------------------

    #[test]
    fn test_safety_stock_normal() {
        // 20 * 5 * 1.5 = 150
        assert!(approx_eq(calculate_safety_stock(20.0, 5, 1.5), 150.0));
    }

    #[test]
    fn test_safety_stock_zero_any() {
        assert_eq!(calculate_safety_stock(0.0, 5, 1.5), 0.0);
        assert_eq!(calculate_safety_stock(20.0, 0, 1.5), 0.0);
        assert_eq!(calculate_safety_stock(20.0, 5, 0.0), 0.0);
    }

    #[test]
    fn test_safety_stock_negative_inputs_are_zeroed() {
        // 任一项为负 → 0（旧实现直接相乘得到负安全库存，会把补货点拖成负数）
        assert_eq!(calculate_safety_stock(-10.0, 5, 1.5), 0.0);
        assert_eq!(calculate_safety_stock(10.0, -5, 1.5), 0.0);
        assert_eq!(calculate_safety_stock(10.0, 5, -1.5), 0.0);
    }

    #[test]
    fn test_safety_stock_typical_service_levels() {
        // z = 1.28 → 90% service level
        // z = 1.65 → 95%
        // z = 2.33 → 99%
        let base = 10.0 * 7_f64; // 70
        assert!(approx_eq(
            calculate_safety_stock(10.0, 7, 1.28),
            base * 1.28
        ));
        assert!(approx_eq(
            calculate_safety_stock(10.0, 7, 1.65),
            base * 1.65
        ));
        assert!(approx_eq(
            calculate_safety_stock(10.0, 7, 2.33),
            base * 2.33
        ));
    }

    // -----------------------------------------------------------------------
    // calculate_reorder_point
    // -----------------------------------------------------------------------

    #[test]
    fn test_reorder_point_normal() {
        // 10*7 + 50 = 70 + 50 = 120
        assert!(approx_eq(calculate_reorder_point(10.0, 7, 50.0), 120.0));
    }

    #[test]
    fn test_reorder_point_no_safety() {
        // no safety stock → just leadtime demand
        assert!(approx_eq(calculate_reorder_point(10.0, 7, 0.0), 70.0));
    }

    #[test]
    fn test_reorder_point_zero_consumption() {
        assert_eq!(calculate_reorder_point(0.0, 7, 50.0), 50.0);
    }

    #[test]
    fn test_reorder_point_with_negative_safety_stock() {
        // 负安全库存按 0：只剩提前期消耗 10*7 = 70（旧实现直接相加得 20）
        assert!(approx_eq(calculate_reorder_point(10.0, 7, -50.0), 70.0));
    }

    #[test]
    fn test_reorder_point_negative_lead_time_is_zeroed() {
        assert!(approx_eq(calculate_reorder_point(10.0, -7, 50.0), 50.0));
    }

    // -----------------------------------------------------------------------
    // calculate_min_max_stock
    // -----------------------------------------------------------------------

    #[test]
    fn test_min_max_stock_happy_path() {
        // safety_stock = 20 * 5 * 1.5 = 150
        // min_stock = 150
        // max_stock = 20 * 30 = 600
        let (min_s, max_s) = calculate_min_max_stock(20.0, 5, 1.5, 30);
        assert!(approx_eq(min_s, 150.0));
        assert!(approx_eq(max_s, 600.0));
    }

    #[test]
    fn test_min_max_stock_zero_values() {
        let (min_s, max_s) = calculate_min_max_stock(0.0, 5, 1.5, 30);
        assert_eq!(min_s, 0.0);
        assert_eq!(max_s, 0.0); // 0 * 30 = 0
        let (min_s, max_s) = calculate_min_max_stock(20.0, 0, 0.0, 0);
        assert_eq!(min_s, 0.0);
        assert_eq!(max_s, 0.0);
    }

    #[test]
    fn test_min_max_stock_formula_coherence() {
        // min equals safety_stock, max equals consumption * days_of_stock
        let cons = 15.0;
        let lt = 3;
        let sf = 2.0;
        let dos = 14;
        let expected_min = calculate_safety_stock(cons, lt, sf);
        let expected_max = cons * dos as f64;
        let (min_s, max_s) = calculate_min_max_stock(cons, lt, sf, dos);
        assert!(approx_eq(min_s, expected_min));
        assert!(approx_eq(max_s, expected_max));
    }

    #[test]
    fn test_calculate_min_max_stock_negative_days_of_stock() {
        // 负覆盖天数按 0：min 仍是 150，max 归 0（旧实现返回负 max_stock）
        let (min_s, max_s) = calculate_min_max_stock(20.0, 5, 1.5, -10);
        assert!(approx_eq(min_s, 150.0));
        assert_eq!(max_s, 0.0);
    }

    // -----------------------------------------------------------------------
    // determine_replenishment_needed
    // -----------------------------------------------------------------------

    #[test]
    fn test_replenishment_rule_based_only_requires_rule() {
        // rule_based_only=true, rule_exists=false → always false
        // (even if stock is way below reorder point)
        assert!(!determine_replenishment_needed(
            10.0, 100.0, 500.0, true, false
        ));
    }

    #[test]
    fn test_replenishment_rule_based_passes_with_rule() {
        // rule_exists → evaluates standard condition
        assert!(determine_replenishment_needed(
            10.0, 100.0, 500.0, true, true
        )); // stock < reorder_point
    }

    #[test]
    fn test_replenishment_triggered_by_stock_level() {
        // default mode (not rule-based only), below reorder point
        assert!(determine_replenishment_needed(
            50.0, 100.0, 0.0, false, false
        ));
    }

    #[test]
    fn test_suggested_qty_alone_does_not_trigger_when_reorder_point_set() {
        // 配了补货点（100）：库存 200 已高于补货点，即便 max_stock 还没补满（suggested=50）
        // 也不该触发——否则 min-max 策略下「低于 max」就天天出建议。
        assert!(!determine_replenishment_needed(
            200.0, 100.0, 50.0, false, false
        ));
        assert!(!determine_replenishment_needed(
            500.0, 100.0, 1.0, false, false
        ));
    }

    #[test]
    fn test_suggested_qty_triggers_only_without_reorder_point() {
        // 纯 min-max（未配补货点）：低于最大库存 → suggested > 0 即触发
        assert!(determine_replenishment_needed(
            200.0, 0.0, 50.0, false, false
        ));
        // 已补满 → suggested = 0 → 不触发
        assert!(!determine_replenishment_needed(
            200.0, 0.0, 0.0, false, false
        ));
    }

    #[test]
    fn test_replenishment_not_needed_normal() {
        // above reorder_point AND no suggested qty
        assert!(!determine_replenishment_needed(
            200.0, 100.0, 0.0, false, false
        ));
        assert!(!determine_replenishment_needed(
            100.0, 100.0, 0.0, false, false
        )); // exactly reorder_point (= not <)
    }

    #[test]
    fn test_replenishment_zero_suggested_negative_stock_not_less() {
        // available = 200, reorder = 100 (above) + suggested_qty=0 → false
        assert!(!determine_replenishment_needed(
            200.0, 100.0, 0.0, false, true
        ));
        // available = 100 (equal) → not <, suggested=0 → false
        assert!(!determine_replenishment_needed(
            100.0, 100.0, 0.0, false, true
        ));
    }

    #[test]
    fn test_replenishment_truth_table_last_two_rows() {
        // Rule-based only with rule present but below reorder: true
        assert!(determine_replenishment_needed(5.0, 100.0, 0.0, true, true));
        // Rule-based only with rule present, above reorder, suggested=0: false
        assert!(!determine_replenishment_needed(
            200.0, 100.0, 0.0, true, true
        ));
    }

    #[test]
    fn test_determine_replenishment_with_negative_stock() {
        // 负库存按 0：0 < reorder 100 → true
        assert!(determine_replenishment_needed(
            -5.0, 100.0, 0.0, false, false
        ));
        // 负建议量按 0：未配补货点 → 没有可补的量 → false
        assert!(!determine_replenishment_needed(
            -5.0, 0.0, -20.0, false, false
        ));
    }

    #[test]
    fn test_determine_replenishment_below_reorder_but_zero_suggestion() {
        // 配置错误场景：max_stock 低于当前库存导致 suggested = 0，
        // 但确实跌破补货点 → 仍要标记需要补货，让调用方把「建议量 0」暴露出来
        assert!(determine_replenishment_needed(
            50.0, 100.0, 0.0, false, false
        ));
    }

    // -----------------------------------------------------------------------
    // preview_safety_stock
    // -----------------------------------------------------------------------

    #[test]
    fn test_preview_uses_formulas_and_days_of_stock() {
        // avg 20 / lt 5 / z 1.5 → safety 150，reorder 100+150=250，max 20*30=600
        let inputs = SafetyStockInputs {
            available_stock: 80.0,
            avg_daily_consumption: 20.0,
            lead_time_days: 5,
            safety_factor: 1.5,
            days_of_stock: 30,
            max_stock: 0.0,
        };
        let p = preview_safety_stock(&inputs);
        assert!(approx_eq(p.safety_stock, 150.0));
        assert!(approx_eq(p.reorder_point, 250.0));
        assert!(approx_eq(p.min_stock, 150.0));
        assert!(approx_eq(p.max_stock, 600.0));
        assert!(approx_eq(p.suggested_quantity, 520.0)); // 600 - 80
    }

    #[test]
    fn test_preview_falls_back_to_given_max_stock() {
        // 没配覆盖天数 → max 退回入参 500
        let inputs = SafetyStockInputs {
            available_stock: 200.0,
            avg_daily_consumption: 20.0,
            lead_time_days: 5,
            safety_factor: 1.5,
            days_of_stock: 0,
            max_stock: 500.0,
        };
        let p = preview_safety_stock(&inputs);
        assert!(approx_eq(p.max_stock, 500.0));
        assert!(approx_eq(p.suggested_quantity, 300.0)); // 500 - 200
    }

    #[test]
    fn test_preview_zeroes_negative_inputs() {
        let inputs = SafetyStockInputs {
            available_stock: -50.0,
            avg_daily_consumption: -20.0,
            lead_time_days: -5,
            safety_factor: -1.5,
            days_of_stock: -30,
            max_stock: -500.0,
        };
        let p = preview_safety_stock(&inputs);
        assert_eq!(p.safety_stock, 0.0);
        assert_eq!(p.reorder_point, 0.0);
        assert_eq!(p.max_stock, 0.0);
        assert_eq!(p.suggested_quantity, 0.0);
    }
}
