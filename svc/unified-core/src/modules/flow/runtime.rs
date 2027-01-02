//! 流程运行时：健康检查 / 性能指标 / 指标重置 / 规则试算（2026-12-08）
//!
//! 前端 `index.ts` 的 health、performance、performance/reset 与 `rule.ts` 的
//! testRule 后端都没有实现。指标全部按库内实时聚合，不维护进程内计数器——
//! 这样多副本部署时数字一致，reset 也就只需更新时间基准。

use axum::response::{IntoResponse, Response};
use axum::{
    extract::{Path, State},
    http::StatusCode,
    Extension, Json,
};
use chrono::Utc;
use serde::Deserialize;
use serde_json::{json, Value};
use sqlx::Row;
use topems_shared_auth::auth::Claims;
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use uuid::Uuid;

use crate::AppState;
use utoipa::ToSchema;

fn fail(code: u16, msg: impl AsRef<str>) -> Response {
    let status = StatusCode::from_u16(code).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR);
    (
        status,
        Json(json!({ "code": code, "message": msg.as_ref(), "data": null })),
    )
        .into_response()
}

fn ok(data: Value) -> Response {
    Json(json!({ "code": 0, "message": "", "data": data })).into_response()
}

macro_rules! with_scope {
    ($state:ident, $txn:ident, |$scope:ident| $body:block) => {{
        let mut guard = $txn.lock().await;
        let Some(txn) = guard.as_mut() else {
            return fail(500, "数据库事务上下文缺失");
        };
        let mut $scope = match $state.db.scope_with(txn).await {
            Ok(s) => s,
            Err(_) => return fail(500, "初始化事务作用域失败"),
        };
        $body
    }};
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["workflow:read"])),
    path = "/api/core/flow/health",
    tag = "Flow-Runtime",
    responses((status = 200, description = "OK", body = serde_json::Value))
)]
pub async fn flow_health(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(_claims): Extension<Claims>,
) -> Response {
    with_scope!(state, txn_arc, |scope| {
        let ping = sqlx::query("SELECT 1 AS ok").fetch_one(&mut scope).await;
        let db_ok = ping.is_ok();
        if !db_ok {
            if let Err(e) = ping {
                tracing::error!("flow_health ping 失败: {}", e);
            }
        }
        let counts = sqlx::query(
            "SELECT \
                (SELECT COUNT(*) FROM public.core_workflows WHERE deleted_at IS NULL) AS workflows, \
                (SELECT COUNT(*) FROM public.core_workflow_instances WHERE deleted_at IS NULL) AS instances, \
                (SELECT COUNT(*) FROM public.core_workflow_tasks WHERE deleted_at IS NULL) AS tasks, \
                (SELECT COUNT(*) FROM public.core_workflow_instances WHERE deleted_at IS NULL AND status = 'running') AS running_instances, \
                (SELECT COUNT(*) FROM public.core_workflow_tasks WHERE deleted_at IS NULL AND status = 'pending') AS pending_tasks",
        )
        .fetch_one(&mut scope)
        .await;
        match counts {
            Ok(r) => ok(json!({
                "status": if db_ok { "ok" } else { "degraded" },
                "checks": { "database": if db_ok { "ok" } else { "error" } },
                "counts": {
                    "workflows": r.get::<i64, _>("workflows"),
                    "instances": r.get::<i64, _>("instances"),
                    "tasks": r.get::<i64, _>("tasks"),
                    "running_instances": r.get::<i64, _>("running_instances"),
                    "pending_tasks": r.get::<i64, _>("pending_tasks"),
                },
                "server_time": Utc::now(),
            })),
            Err(e) => {
                tracing::error!("flow_health 计数失败: {}", e);
                fail(503, "流程服务不可用")
            }
        }
    })
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["workflow:read"])),
    path = "/api/core/flow/performance",
    tag = "Flow-Runtime",
    responses((status = 200, description = "OK", body = serde_json::Value))
)]
pub async fn flow_performance(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(_claims): Extension<Claims>,
) -> Response {
    with_scope!(state, txn_arc, |scope| {
        let row = sqlx::query(
            "SELECT \
                COUNT(*) FILTER (WHERE deleted_at IS NULL) AS total_instances, \
                COUNT(*) FILTER (WHERE deleted_at IS NULL AND status = 'running') AS running, \
                COUNT(*) FILTER (WHERE deleted_at IS NULL AND status = 'completed') AS completed, \
                COUNT(*) FILTER (WHERE deleted_at IS NULL AND status = 'rejected') AS rejected, \
                COUNT(*) FILTER (WHERE deleted_at IS NULL AND status = 'terminated') AS terminated \
             FROM public.core_workflow_instances",
        )
        .fetch_one(&mut scope)
        .await;
        let tasks = sqlx::query(
            "SELECT \
                COUNT(*) FILTER (WHERE deleted_at IS NULL) AS total, \
                COUNT(*) FILTER (WHERE deleted_at IS NULL AND status IN ('pending','claimed')) AS open, \
                COUNT(*) FILTER (WHERE deleted_at IS NULL AND completed_at IS NOT NULL) AS finished, \
                COUNT(*) FILTER (WHERE deleted_at IS NULL AND due_time IS NOT NULL AND completed_at IS NULL AND due_time < now()) AS overdue, \
                COALESCE(AVG(EXTRACT(EPOCH FROM (completed_at - created_at))::float8) FILTER (WHERE completed_at IS NOT NULL), 0) AS avg_seconds \
             FROM public.core_workflow_tasks",
        )
        .fetch_one(&mut scope)
        .await;
        match (row, tasks) {
            (Ok(i), Ok(t)) => ok(json!({
                "instances": {
                    "total": i.get::<i64, _>("total_instances"),
                    "running": i.get::<i64, _>("running"),
                    "completed": i.get::<i64, _>("completed"),
                    "rejected": i.get::<i64, _>("rejected"),
                    "terminated": i.get::<i64, _>("terminated"),
                },
                "tasks": {
                    "total": t.get::<i64, _>("total"),
                    "open": t.get::<i64, _>("open"),
                    "finished": t.get::<i64, _>("finished"),
                    "overdue": t.get::<i64, _>("overdue"),
                    "avg_handle_seconds": t.get::<f64, _>("avg_seconds"),
                },
                "computed_at": Utc::now(),
                "note": "指标为库内实时聚合，无进程内计数器",
            })),
            (Err(e), _) | (_, Err(e)) => {
                tracing::error!("flow_performance 失败: {}", e);
                fail(500, "计算性能指标失败")
            }
        }
    })
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["workflow:write"])),
    path = "/api/core/flow/performance/reset",
    tag = "Flow-Runtime",
    responses((status = 200, description = "OK", body = serde_json::Value))
)]
pub async fn flow_performance_reset(
    State(_state): State<AppState>,
    Extension(_txn_arc): Extension<RlsTxnCell>,
    Extension(_claims): Extension<Claims>,
) -> Response {
    // 没有进程内计数器，重置只返回新的统计基准时间；不触碰任何业务数据。
    ok(json!({
        "reset_at": Utc::now(),
        "note": "本服务无进程内性能计数器，指标为实时聚合；reset 仅返回新的统计基准时间，不修改业务数据"
    }))
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct RuleTestBody {
    #[serde(default)]
    pub data: Value,
}

fn get_path(data: &Value, path: &str) -> Value {
    let mut cur = data;
    for seg in path.split('.') {
        if seg.is_empty() {
            continue;
        }
        match cur.get(seg) {
            Some(v) => cur = v,
            None => return Value::Null,
        }
    }
    cur.clone()
}

fn as_f64(v: &Value) -> Option<f64> {
    v.as_f64()
        .or_else(|| v.as_str().and_then(|s| s.parse::<f64>().ok()))
}

fn cmp_values(l: &Value, r: &Value, op: &str) -> bool {
    match op {
        "eq" => l == r,
        "ne" => l != r,
        "gt" | "gte" | "lt" | "lte" => {
            let (Some(a), Some(b)) = (as_f64(l), as_f64(r)) else {
                return false;
            };
            match op {
                "gt" => a > b,
                "gte" => a >= b,
                "lt" => a < b,
                _ => a <= b,
            }
        }
        "contains" => {
            if let (Some(s), Some(x)) = (l.as_str(), r.as_str()) {
                s.contains(x)
            } else if let Some(arr) = l.as_array() {
                arr.iter().any(|v| v == r)
            } else {
                false
            }
        }
        "in" => r
            .as_array()
            .map(|arr| arr.iter().any(|v| v == l))
            .unwrap_or(false),
        "exists" => !l.is_null(),
        _ => false,
    }
}

/// 条件表达式求值。支持：
/// - `{"all":[...]}` / `{"any":[...]}` / `{"not":{...}}`
/// - `{"field":"a.b","op":"gt","value":1}`
/// - 直接键值比较：`{"status":"running"}`（等值）
fn evaluate(cond: &Value, data: &Value, trace: &mut Vec<Value>) -> bool {
    let Some(obj) = cond.as_object() else {
        trace.push(json!({ "expr": cond, "result": false, "why": "非对象表达式" }));
        return false;
    };
    if let Some(all) = obj.get("all").and_then(|v| v.as_array()) {
        let mut res = true;
        for c in all {
            res = evaluate(c, data, trace) && res;
        }
        trace.push(json!({ "expr": "all", "result": res }));
        return res;
    }
    if let Some(any) = obj.get("any").and_then(|v| v.as_array()) {
        let mut res = false;
        for c in any {
            res = evaluate(c, data, trace) || res;
        }
        trace.push(json!({ "expr": "any", "result": res }));
        return res;
    }
    if let Some(inner) = obj.get("not") {
        let res = !evaluate(inner, data, trace);
        trace.push(json!({ "expr": "not", "result": res }));
        return res;
    }
    if let Some(field) = obj.get("field").and_then(|v| v.as_str()) {
        let op = obj.get("op").and_then(|v| v.as_str()).unwrap_or("eq");
        let expect = obj.get("value").cloned().unwrap_or(Value::Null);
        let actual = get_path(data, field);
        let res = cmp_values(&actual, &expect, op);
        trace.push(json!({ "field": field, "op": op, "expected": expect, "actual": actual, "result": res }));
        return res;
    }
    // 兜底：{key: expected} 逐项等值比较（AND 语义）
    let mut res = true;
    for (k, v) in obj {
        if k == "field" || k == "op" || k == "value" {
            continue;
        }
        let actual = get_path(data, k);
        let ok = &actual == v;
        trace
            .push(json!({ "field": k, "op": "eq", "expected": v, "actual": actual, "result": ok }));
        res = res && ok;
    }
    res
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["workflow:write"])),
    request_body = RuleTestBody,
    path = "/api/core/flow/rules/{id}/test",
    tag = "Flow-Rule",
    params(("id" = String, Path, description = "规则 ID")),
    responses((status = 200, description = "OK", body = serde_json::Value))
)]
pub async fn test_rule(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(_claims): Extension<Claims>,
    Path(id): Path<String>,
    Json(body): Json<RuleTestBody>,
) -> Response {
    let rid = match Uuid::parse_str(&id) {
        Ok(v) => v,
        Err(_) => return fail(400, "无效的规则 ID"),
    };
    with_scope!(state, txn_arc, |scope| {
        let row = sqlx::query(
            "SELECT rule_type, condition, action, status FROM public.core_flow_rules \
             WHERE id = $1 AND deleted_at IS NULL",
        )
        .bind(rid)
        .fetch_optional(&mut scope)
        .await;
        let row = match row {
            Ok(Some(r)) => r,
            Ok(None) => return fail(404, "规则不存在"),
            Err(e) => {
                tracing::error!("test_rule 查询失败: {}", e);
                return fail(500, "查询规则失败");
            }
        };
        let cond: Value = row.try_get("condition").ok().flatten().unwrap_or(json!({}));
        let status_val = row.get::<Option<String>, _>("status");
        let inactive = status_val.as_deref() != Some("active");
        let mut trace: Vec<Value> = Vec::new();
        let matched = evaluate(&cond, &body.data, &mut trace);
        ok(json!({
            "rule_id": rid,
            "rule_type": row.get::<Option<String>, _>("rule_type"),
            "matched": matched,
            "would_execute": matched && !inactive,
            "active": !inactive,
            "action": row.try_get::<Option<Value>, _>("action").ok().flatten(),
            "trace": trace,
        }))
    })
}
