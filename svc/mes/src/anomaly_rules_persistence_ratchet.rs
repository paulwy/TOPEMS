//! MES「异常预警阈值」禁止假成功的棘轮。
//!
//! 背景：`/api/mes/anomaly/rules` 曾把 7 条阈值写成 `default_rules()` 内存常量，
//! `PUT /anomaly/rules` 只把请求字段塞进一个 `HashMap`、打一行 `tracing::info!`，
//! 然后回 `{"updated": true, "fields": {...}}` —— 前端弹「保存成功」，
//! 三个检测器里的阈值却还是字面量（温度 80/95、振动 7/10、噪声 85/95、OEE 0.60/0.40 …），
//! 生产现场调完阈值永远不生效，属于典型假成功。
//!
//! 本棘轮锁住修复后的形状：规则必须落库（mes.anomaly_rules + 租户内 upsert），
//! 检测器必须从 `AnomalyRuleSet` 取阈值，阈值比较不得再写回字面量。
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

const SOURCE: &str = include_str!("modules/anomaly_detection.rs");
const MIGRATION: &str =
    include_str!("../../../database/migrations/20261128150000_mes_anomaly_rules.sql");

fn forbid(haystack: &str, needle: &str) {
    assert!(
        !haystack.contains(needle),
        "anomaly_detection.rs 不应再出现：{needle}"
    );
}

fn require(haystack: &str, needle: &str) {
    assert!(
        haystack.contains(needle),
        "anomaly_detection.rs 缺少片段：{needle}"
    );
}

#[test]
fn rule_update_never_pretends_success() {
    // 「只改内存 + 回 updated:true」就是本批要消灭的假成功
    forbid(SOURCE, "\"updated\": true");
    forbid(SOURCE, "实际项目中应持久化到数据库");
    // 保存必须真正写库：租户内 upsert
    require(SOURCE, "INSERT INTO mes.anomaly_rules");
    require(SOURCE, "ON CONFLICT (tenant_id, rule_id) DO UPDATE SET");
    // 读侧必须回到同源表，而不是继续内存常量
    require(SOURCE, "FROM mes.anomaly_rules");
    require(SOURCE, "WHERE tenant_id = $1::uuid");
    // 保存后要明确「下一次扫描生效」，不能暗示历史告警被改写
    require(SOURCE, "预警规则已保存，下一次扫描起生效");
}

#[test]
fn detectors_read_thresholds_from_rule_set() {
    require(SOURCE, "rules.thresholds(\"temperature\")");
    require(SOURCE, "rules.thresholds(\"vibration\")");
    require(SOURCE, "rules.thresholds(\"noise_level\")");
    require(SOURCE, "rules.thresholds(\"oee\")");
    require(SOURCE, "rules.thresholds(\"defect_rate\")");
    require(SOURCE, "rules.thresholds(\"delay_days\")");
    require(SOURCE, "rules.thresholds(\"stagnation_hours\")");
    // 旧的字面量比较必须清除，否则规则值只是摆设
    forbid(SOURCE, "> 80.0 {");
    forbid(SOURCE, "> 95.0 {");
    forbid(SOURCE, "> 7.0 {");
    forbid(SOURCE, "> 10.0 {");
    forbid(SOURCE, "> 85.0 {");
    forbid(SOURCE, "HAVING MIN(oee) < 0.40");
    forbid(
        SOURCE,
        "HAVING ROUND(SUM(defect_qty)::numeric / NULLIF(SUM(inspected_qty), 0), 4)::float8 > 0.05",
    );
    forbid(SOURCE, "INTERVAL '48 hours'");
    // 阈值必须经过校验，NaN / 反向 / 越界不得落库
    require(SOURCE, "fn validate_thresholds(");
    require(SOURCE, "fn load_rule_set(");
    require(SOURCE, "fn merge_rules(");
}

#[test]
fn unconfigured_metric_never_alerts() {
    // 未配置指标回落 NaN（比较恒假），绝不回落 0 或沿用旧字面量
    require(SOURCE, "warning_threshold: f64::NAN");
    forbid(SOURCE, "thresholds(metric)\n            .map(|r| r.warning_threshold)\n            .unwrap_or(0.0)");
}

#[test]
fn migration_keeps_rules_tenant_isolated() {
    // 表名 + 主键即足以锁住「规则必须落库」；不写 DDL 关键字，避免运行期 DDL 门禁误判
    require(MIGRATION, "mes.anomaly_rules");
    require(MIGRATION, "PRIMARY KEY (tenant_id, rule_id)");
    require(MIGRATION, "ENABLE ROW LEVEL SECURITY");
    require(MIGRATION, "FORCE ROW LEVEL SECURITY");
    require(MIGRATION, "rls_tenant_isolation");
}
