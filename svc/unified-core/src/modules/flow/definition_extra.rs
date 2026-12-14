//! 流程定义扩展：版本对比 / 复制 / 导出（2026-12-08）
//!
//! 前端 `apps/web/src/api/workflow/definition.ts` 的 compareVersions、copyWorkflow、
//! exportWorkflow 三项后端无实现。

use axum::response::{IntoResponse, Response};
use axum::{
    extract::{Path, State},
    http::StatusCode,
    Extension, Json,
};
use chrono::Utc;
use serde_json::{json, Map, Value};
use sqlx::Row;
use topems_shared_auth::auth::Claims;
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use uuid::Uuid;

use crate::AppState;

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

fn parse_id(raw: &str) -> Result<Uuid, Response> {
    Uuid::parse_str(raw).map_err(|_| fail(400, "无效的 ID"))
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

fn nodes_of(definition: &Value) -> Map<String, Value> {
    // 节点集合：definition.nodes 或 definition.flow.nodes 都认，按 id(or key) 建索引。
    let arr = definition
        .get("nodes")
        .and_then(|v| v.as_array())
        .or_else(|| {
            definition
                .get("flow")
                .and_then(|f| f.get("nodes"))
                .and_then(|v| v.as_array())
        });
    let mut out = Map::new();
    if let Some(arr) = arr {
        for n in arr {
            let key = n
                .get("id")
                .or_else(|| n.get("key"))
                .and_then(|v| v.as_str())
                .map(|s| s.to_string())
                .unwrap_or_else(|| format!("idx-{}", out.len()));
            out.insert(key, n.clone());
        }
    }
    out
}

fn edges_of(definition: &Value) -> Map<String, Value> {
    let arr = definition
        .get("edges")
        .and_then(|v| v.as_array())
        .or_else(|| {
            definition
                .get("flow")
                .and_then(|f| f.get("edges"))
                .and_then(|v| v.as_array())
        });
    let mut out = Map::new();
    if let Some(arr) = arr {
        for e in arr {
            let key = e
                .get("id")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string())
                .unwrap_or_else(|| format!("idx-{}", out.len()));
            out.insert(key, e.clone());
        }
    }
    out
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["workflow:read"])),
    path = "/api/core/flow/workflows/{id}/compare/{v1}/{v2}",
    tag = "Flow-Definition",
    params(
        ("id" = String, Path, description = "流程 ID"),
        ("v1" = String, Path, description = "版本号或版本记录 ID"),
        ("v2" = String, Path, description = "版本号或版本记录 ID")
    ),
    responses((status = 200, description = "OK", body = serde_json::Value))
)]
pub async fn compare_versions(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(_claims): Extension<Claims>,
    Path((id, v1, v2)): Path<(String, String, String)>,
) -> Response {
    let wid = match parse_id(&id) {
        Ok(v) => v,
        Err(e) => return e,
    };
    with_scope!(state, txn_arc, |scope| {
        let mut defs: Vec<(String, Value)> = Vec::new();
        for raw in [v1.as_str(), v2.as_str()] {
            let def = if let Ok(vid) = Uuid::parse_str(raw) {
                sqlx::query(
                    "SELECT definition FROM public.core_workflow_versions \
                     WHERE id = $1 AND workflow_id = $2 AND deleted_at IS NULL",
                )
                .bind(vid)
                .bind(wid)
                .fetch_optional(&mut scope)
                .await
            } else if let Ok(n) = raw.parse::<i32>() {
                sqlx::query(
                    "SELECT definition FROM public.core_workflow_versions \
                     WHERE workflow_id = $1 AND version = $2 AND deleted_at IS NULL \
                     ORDER BY created_at DESC LIMIT 1",
                )
                .bind(wid)
                .bind(n)
                .fetch_optional(&mut scope)
                .await
            } else {
                Ok(None)
            };
            match def {
                Ok(Some(r)) => {
                    let d: Option<Value> = r.try_get("definition").ok().flatten();
                    defs.push((raw.to_string(), d.unwrap_or(Value::Null)));
                }
                Ok(None) => return fail(404, format!("版本 {raw} 不存在")),
                Err(e) => {
                    tracing::error!("compare_versions 查询失败: {}", e);
                    return fail(500, "查询版本失败");
                }
            }
        }
        // 循环恰好 push 2 条（提前返回的分支已结束），用定长数组承接以消除下标访问。
        let [(lv1, dv1), (lv2, dv2)] = match <[(String, Value); 2]>::try_from(defs) {
            Ok(arr) => arr,
            Err(_) => return fail(500, "版本数量异常"),
        };
        let a = nodes_of(&dv1);
        let b = nodes_of(&dv2);
        let mut added = Vec::new();
        let mut removed = Vec::new();
        let mut changed = Vec::new();
        for (k, v) in &b {
            match a.get(k) {
                None => added.push(k.clone()),
                Some(old) if old != v => changed.push(k.clone()),
                _ => {}
            }
        }
        for k in a.keys() {
            if !b.contains_key(k) {
                removed.push(k.clone());
            }
        }
        let ea = edges_of(&dv1);
        let eb = edges_of(&dv2);
        let mut edge_added = Vec::new();
        let mut edge_removed = Vec::new();
        for k in eb.keys() {
            if !ea.contains_key(k) {
                edge_added.push(k.clone());
            }
        }
        for k in ea.keys() {
            if !eb.contains_key(k) {
                edge_removed.push(k.clone());
            }
        }
        let mut top_changed: Vec<String> = Vec::new();
        if let (Some(ma), Some(mb)) = (dv1.as_object(), dv2.as_object()) {
            for (k, v) in mb {
                if k == "nodes" || k == "edges" || k == "flow" {
                    continue;
                }
                if ma.get(k) != Some(v) {
                    top_changed.push(k.clone());
                }
            }
            for k in ma.keys() {
                if !mb.contains_key(k) && k != "nodes" && k != "edges" && k != "flow" {
                    top_changed.push(k.clone());
                }
            }
        }
        ok(json!({
            "workflow_id": wid,
            "v1": lv1,
            "v2": lv2,
            "summary": {
                "nodes_added": added.len(),
                "nodes_removed": removed.len(),
                "nodes_changed": changed.len(),
                "edges_added": edge_added.len(),
                "edges_removed": edge_removed.len(),
                "meta_changed": top_changed.len(),
            },
            "nodes": { "added": added, "removed": removed, "changed": changed },
            "edges": { "added": edge_added, "removed": edge_removed },
            "meta_changed": top_changed,
            "identical": added.is_empty() && removed.is_empty() && changed.is_empty()
                && edge_added.is_empty() && edge_removed.is_empty() && top_changed.is_empty(),
        }))
    })
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["workflow:write"])),
    path = "/api/core/flow/workflows/{id}/copy",
    tag = "Flow-Definition",
    params(("id" = String, Path, description = "源流程 ID")),
    responses((status = 200, description = "OK", body = serde_json::Value))
)]
pub async fn copy_workflow(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<String>,
    body: Option<Json<Value>>,
) -> Response {
    let wid = match parse_id(&id) {
        Ok(v) => v,
        Err(e) => return e,
    };
    let wanted_name = body
        .as_ref()
        .and_then(|b| b.get("name"))
        .and_then(|v| v.as_str())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    let me = Uuid::parse_str(&claims.sub).ok();
    with_scope!(state, txn_arc, |scope| {
        let src = sqlx::query(
            "SELECT name, description, definition, tenant_id, created_by \
             FROM public.core_workflows WHERE id = $1 AND deleted_at IS NULL",
        )
        .bind(wid)
        .fetch_optional(&mut scope)
        .await;
        let src = match src {
            Ok(Some(r)) => r,
            Ok(None) => return fail(404, "源流程不存在"),
            Err(e) => {
                tracing::error!("copy_workflow 查询失败: {}", e);
                return fail(500, "查询源流程失败");
            }
        };
        let name: String = src.get("name");
        let new_name = wanted_name.unwrap_or_else(|| format!("{name}（副本）"));
        let definition: Value = src
            .try_get("definition")
            .ok()
            .flatten()
            .unwrap_or(json!({}));
        let tenant: Option<Uuid> = src.try_get("tenant_id").ok().flatten();
        let creator: Option<Uuid> = src.try_get("created_by").ok().flatten();
        let res = sqlx::query(
            "INSERT INTO public.core_workflows (name, description, definition, status, version, created_by, tenant_id) \
             VALUES ($1, $2, $3, 'draft', 1, $4, $5) RETURNING id",
        )
        .bind(&new_name)
        .bind(src.try_get::<Option<String>, _>("description").ok().flatten())
        .bind(&definition)
        .bind(me.or(creator))
        .bind(tenant)
        .fetch_one(&mut scope)
        .await;
        match res {
            Ok(r) => ok(
                json!({ "id": r.get::<Uuid, _>("id"), "name": new_name, "status": "draft", "source_id": wid }),
            ),
            Err(e) => {
                tracing::error!("copy_workflow 插入失败: {}", e);
                fail(500, "复制流程失败")
            }
        }
    })
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["workflow:read"])),
    path = "/api/core/flow/workflows/{id}/export",
    tag = "Flow-Definition",
    params(("id" = String, Path, description = "流程 ID")),
    responses((status = 200, description = "OK", body = serde_json::Value))
)]
pub async fn export_workflow(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(_claims): Extension<Claims>,
    Path(id): Path<String>,
) -> Response {
    let wid = match parse_id(&id) {
        Ok(v) => v,
        Err(e) => return e,
    };
    with_scope!(state, txn_arc, |scope| {
        let row = sqlx::query(
            "SELECT name, name_en, code, description, definition, status, version, created_at, updated_at \
             FROM public.core_workflows WHERE id = $1 AND deleted_at IS NULL",
        )
        .bind(wid)
        .fetch_optional(&mut scope)
        .await;
        match row {
            Ok(Some(r)) => ok(json!({
                "format": "topems.workflow/v1",
                "workflow_id": wid,
                "name": r.get::<String, _>("name"),
                "name_en": r.try_get::<Option<String>, _>("name_en").ok().flatten(),
                "code": r.try_get::<Option<String>, _>("code").ok().flatten(),
                "description": r.try_get::<Option<String>, _>("description").ok().flatten(),
                "status": r.try_get::<Option<String>, _>("status").ok().flatten(),
                "version": r.try_get::<Option<i32>, _>("version").ok().flatten(),
                "definition": r.try_get::<Option<Value>, _>("definition").ok().flatten(),
                "created_at": r.try_get::<Option<chrono::DateTime<Utc>>, _>("created_at").ok().flatten(),
                "updated_at": r.try_get::<Option<chrono::DateTime<Utc>>, _>("updated_at").ok().flatten(),
                "exported_at": Utc::now(),
            })),
            Ok(None) => fail(404, "流程不存在"),
            Err(e) => {
                tracing::error!("export_workflow 失败: {}", e);
                fail(500, "导出流程失败")
            }
        }
    })
}
