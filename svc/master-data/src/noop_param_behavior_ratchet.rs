//! B380 棘轮：入参不得「收下即丢」。
//!
//! 背景：`scripts/ci/check-noop-param-discard.cjs` 只识别 `let _ = ident;` 这一种写法，
//! 一旦有人把它改写成 `let _ident = ...;` 或 `let _ = (a, b);`，门禁就失效。
//! 本棘轮把 B380 逐处修好的**真实行为**钉在源码里，防止回退成「收参不做事」：
//!
//! 1. wms 库位优化：`strategy` 必须参与校验与建议生成，不能只做变量赋值；
//! 2. master_data 分类规则：`PUT .../{id}` 的 path id 必须进 SQL，且冲突更新按租户守护；
//! 3. lims 条码扫描：未知 `scan_type` 必须 400，不能静默按「未知操作」登记；
//! 4. monitor 性能空态接口：既然真实数据未接入，就不得再把 tenant 取出来空转。
//!
//! 说明：断言全部基于源码文本，不连库；定位失败即视为行为回退。

#![cfg(test)]

const WMS_SLOTTING: &str = include_str!("../../wms/src/modules/slotting.rs");
const MDM_GOVERNANCE: &str = include_str!("modules/ai_governance_v59.rs");
const LIMS_BARCODE: &str = include_str!("../../lims/src/modules/sample_barcode.rs");
const MONITOR_METRICS: &str = include_str!("../../monitor/src/modules/monitor/metrics.rs");

#[test]
fn wms_optimize_strategy_is_validated_and_recorded() {
    // 未登记策略直接拒（否则「传 abc 按 frequency 跑」又是一次假成功）
    assert!(
        WMS_SLOTTING.contains("不支持的优化策略"),
        "wms 库位优化缺少 strategy 白名单校验"
    );
    // 白名单断言按「去空白与分隔符」归一化后匹配：`"frequency" | "abc" | "affinity"`
    // （matches! 内联写法）与 `["frequency", "abc", "affinity"]`（常量数组写法）都应被认。
    // 只要三个策略字面量仍在、顺序未变，就说明白名单没被削弱；这样断言钉的是「白名单内容」，
    // 而不是某种书写形态，避免正常重构（如抽成 OPTIMIZE_STRATEGIES 常量）把门禁误判成回退。
    let wms_strategies_normalized: String = WMS_SLOTTING
        .chars()
        .filter(|c| !c.is_whitespace() && *c != '|' && *c != ',')
        .collect();
    assert!(
        wms_strategies_normalized.contains(r#""frequency""abc""affinity""#),
        "wms 库位优化的策略白名单被改动或删除"
    );
    // 策略必须落进建议的 reason（rule_type:strategy），并有对应绑定占位
    assert!(
        WMS_SLOTTING.contains("r.rule_type || ':' || $5::text"),
        "wms 库位优化建议未记录 strategy"
    );
    assert!(
        WMS_SLOTTING.contains(".bind(&strategy)"),
        "wms 库位优化的 strategy 未参与 SQL 绑定"
    );
    assert!(
        WMS_SLOTTING.contains(r#""strategy": strategy"#),
        "wms 库位优化响应未回显 strategy"
    );
    // 反向：不得再出现「赋值后丢弃」
    assert!(
        !WMS_SLOTTING.contains("let _ = strategy;"),
        "wms 库位优化退回到「strategy 收下即丢」"
    );
}

#[test]
fn mdm_rule_update_uses_path_id_and_respects_tenant() {
    assert!(
        MDM_GOVERNANCE.contains("VALUES ($1, $2, $3)"),
        "分类规则更新未把 path id 作为主键写入"
    );
    assert!(
        MDM_GOVERNANCE
            .contains("WHERE master_data.mdm_classifier_rules.tenant_id = EXCLUDED.tenant_id"),
        "分类规则冲突更新缺少租户守护（可能改到别的租户同名规则）"
    );
    assert!(
        MDM_GOVERNANCE.contains("fetch_optional"),
        "分类规则更新未区分「写到了」与「没写到」"
    );
    assert!(
        MDM_GOVERNANCE.contains("分类规则不存在或不属于当前租户"),
        "分类规则更新未在跨租户/不存在时返回 404"
    );
    assert!(
        !MDM_GOVERNANCE.contains("let _ = id;"),
        "分类规则更新退回到「path id 收下即丢」"
    );
}

#[test]
fn lims_barcode_scan_rejects_unknown_scan_type() {
    assert!(
        LIMS_BARCODE.contains("不支持的扫码类型"),
        "条码扫描未拒绝未知 scan_type（会按「未知操作」静默登记）"
    );
    assert!(
        LIMS_BARCODE.contains("{scan_type_name}登记成功"),
        "条码扫描成功文案未使用已解析的扫描类型"
    );
    assert!(
        !LIMS_BARCODE.contains("let _ = scan_type_name;"),
        "条码扫描退回到「scan_type_name 收下即丢」"
    );
}

#[test]
fn monitor_empty_state_handlers_do_not_pretend_tenant_work() {
    // 四个空态接口不再取 tenant 做无效动作（曾用 `let _ = tenant_id;` 装点门面）
    assert!(
        !MONITOR_METRICS.contains("let _ = tenant_id;"),
        "monitor 性能接口退回「取 tenant 后丢弃」的空转写法"
    );
    assert!(
        !MONITOR_METRICS.contains("let _ = (tenant_id, period);"),
        "monitor 性能趋势退回「tenant_id/period 打包丢弃」的空转写法"
    );
    // 空态必须显式说明数据未接入，不能悄悄回空集
    // 2026-12-03：metrics.rs 已接入 Prometheus 文本聚合（/metrics 抓取），
    // 旧断言「接入前返回空集」已过时；现行要求是空态必须如实说明「无流量/无采集源」，
    // 不得静默回空集让前端误判为 0。
    assert!(
        MONITOR_METRICS.contains("无流量时如实返回空集")
            || MONITOR_METRICS.contains("无采集源")
            || MONITOR_METRICS.contains("如实返回空集"),
        "monitor 性能空态接口缺少「无流量/无采集源如实返回空集」的说明"
    );
}
