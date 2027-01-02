//! V45.0 Track A: Finance 事件管理 HTTP 端点
//!
//! 事件管道 / Saga 的管理与查询接口。
//!
//! ## 当前状态：8 个端点全部 501
//!
//! | 端点 | 行为 |
//! |------|------|
//! | GET `/api/finance/events/handlers` | 501 |
//! | POST `/api/finance/events/process` | 501 |
//! | GET `/api/finance/sagas` | 501 |
//! | GET `/api/finance/sagas/{saga_id}` | 501 |
//! | POST `/api/finance/sagas/start` | 501 |
//! | POST `/api/finance/sagas/{saga_id}/compensate` | 501 |
//! | GET `/api/finance/sagas/stats` | 501 |
//! | GET `/api/finance/pipeline/stats` | 501 |
//!
//! 原因见 [`EVENT_PIPELINE_INMEMORY_NOT_IMPLEMENTED`]：`domain::event_pipeline` 与
//! `domain::saga` 是进程内模拟——事件只发到内存发布器，副作用（同步 / 缓存失效 /
//! 通知）只记录不执行，Saga 步骤不发起真实调用也不落库，重启即丢。返回「处理完成」
//! 会让调用方据此认为对账/凭证已投递，因此整体下线。
//!
//! 下线不等于不限权：路由仍挂 `finance:event:read`（读）与全局
//! `require_scope_write("finance", WRITE_SCOPES)` 的 `event` 域写门，读端点要求
//! `finance:event:read` 而非模块粗码 `finance:read`——注解按真实门槛写。

use axum::{
    extract::Path,
    routing::{get, post},
    Json, Router,
};
use serde::{Deserialize, Serialize};

use crate::domain::event_pipeline::{PipelineResult, PipelineStats};
use crate::domain::events::FinanceDomainEvent;
use crate::domain::saga::{SagaInstance, SagaStats, SagaStatus};
use crate::shared::AppState;

use topems_shared_core::response::ApiResponse;
use utoipa::ToSchema;

const EVENT_PIPELINE_INMEMORY_NOT_IMPLEMENTED: &str =
    "Finance 事件管道与 Saga 协调器当前是进程内模拟：事件只发布到内存发布器、副作用（同步/缓存失效/通知）只被记录不执行，Saga 步骤不发起真实调用也不落库，重启即丢；为避免返回「处理完成/执行成功」而实际无任何投递，已下线";

/// 单次 `events/process` 允许的最多事件数。管道是逐条处理的，一次提交上千条
/// 会把请求线程和下游投递队列一起拖长，这里按批上限挡在入口。
const MAX_PROCESS_EVENTS: usize = 500;

/// `saga_type` 最大长度（对应 `SagaInstance.saga_type` 的语义长度，如 `VoucherPosting`）。
const MAX_SAGA_TYPE_LEN: usize = 64;

// =============================================================================
// 入参校验
// =============================================================================

fn validate_saga_type(raw: &str) -> Result<(), String> {
    let t = raw.trim();
    if t.is_empty() {
        return Err("saga_type 不能为空".to_string());
    }
    if t.len() > MAX_SAGA_TYPE_LEN {
        return Err(format!("saga_type 长度不能超过 {MAX_SAGA_TYPE_LEN}"));
    }
    if !t
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
    {
        return Err("saga_type 只允许字母、数字、下划线与连字符".to_string());
    }
    Ok(())
}

fn validate_process_events(events: &[(FinanceDomainEvent, String)]) -> Result<(), String> {
    if events.is_empty() {
        return Err("events 不能为空".to_string());
    }
    if events.len() > MAX_PROCESS_EVENTS {
        return Err(format!("events 一次最多 {MAX_PROCESS_EVENTS} 条"));
    }
    for (i, (_, tenant)) in events.iter().enumerate() {
        let t = tenant.trim();
        if t.is_empty() {
            return Err(format!("events[{i}].tenant 不能为空"));
        }
        if uuid::Uuid::parse_str(t).is_err() {
            return Err(format!("events[{i}].tenant 必须是 UUID"));
        }
    }
    Ok(())
}

fn validate_saga_id(raw: &str) -> Result<(), String> {
    let t = raw.trim();
    if t.is_empty() {
        return Err("saga_id 不能为空".to_string());
    }
    if uuid::Uuid::parse_str(t).is_err() {
        return Err("saga_id 必须是 UUID".to_string());
    }
    Ok(())
}

// =============================================================================
// 响应模型
// =============================================================================

#[derive(Debug, Clone, Serialize, Deserialize, utoipa::ToSchema)]
pub struct HandlersResponse {
    pub handlers: Vec<String>,
    pub count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct StartSagaRequest {
    pub saga_type: String,
    pub payload: serde_json::Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StartSagaResponse {
    pub saga_id: String,
    pub status: SagaStatus,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CompensateSagaResponse {
    pub saga_id: String,
    pub status: SagaStatus,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SagasListResponse {
    pub items: Vec<SagaInstance>,
    pub total: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct ProcessEventsRequest {
    /// 数组元素是 `[事件, 租户]` 二元组（serde 把 tuple 序列化成两元数组），
    /// utoipa 不支持 tuple 的 schema，这里显式声明成 object 数组。
    #[schema(value_type = Vec<Object>)]
    pub events: Vec<(FinanceDomainEvent, String)>,
}

// =============================================================================
// 处理器
// =============================================================================

#[utoipa::path(
    get,
    security(("BearerAuth" = ["finance:event:read"])),
    path = "/api/finance/events/handlers",
    responses(
        (status = 501, description = "事件管道与 Saga 为进程内模拟实现，未接线真实投递与持久化"),
        (status = 401, description = "未授权"),
        (status = 403, description = "缺少 finance:event:read"),
    ),
    tag = "Finance Events & Sagas",
    operation_id = "list_event_handlers",
)]
/// 事件管道诊断自省（已下线）：进程内管道的处理器名列表不具业务意义，统一 501
pub async fn list_handlers() -> ApiResponse<HandlersResponse> {
    ApiResponse::not_implemented(EVENT_PIPELINE_INMEMORY_NOT_IMPLEMENTED)
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["finance:event:read", "finance:event:write"])),
    request_body = ProcessEventsRequest,
    path = "/api/finance/events/process",
    tag = "Finance Events & Sagas",
    operation_id = "process_events",
    responses(
        (status = 501, description = "事件管道与 Saga 为进程内模拟实现，未接线真实投递与持久化"),
        (status = 400, description = "events 为空 / 超过 500 条 / tenant 不是 UUID"),
        (status = 401, description = "未授权"),
        (status = 403, description = "缺少 finance:event:read 或 finance:event:write"),
    ),
)]
pub async fn process_events(Json(req): Json<ProcessEventsRequest>) -> ApiResponse<PipelineResult> {
    if let Err(msg) = validate_process_events(&req.events) {
        return ApiResponse::bad_request(&msg);
    }
    ApiResponse::not_implemented(EVENT_PIPELINE_INMEMORY_NOT_IMPLEMENTED)
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["finance:event:read"])),
    path = "/api/finance/sagas",
    tag = "Finance Events & Sagas",
    operation_id = "list_sagas",
    responses(
        (status = 501, description = "事件管道与 Saga 为进程内模拟实现，未接线真实投递与持久化"),
        (status = 401, description = "未授权"),
        (status = 403, description = "缺少 finance:event:read"),
    ),
)]
pub async fn list_sagas() -> ApiResponse<SagasListResponse> {
    ApiResponse::not_implemented(EVENT_PIPELINE_INMEMORY_NOT_IMPLEMENTED)
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["finance:event:read"])),
    path = "/api/finance/sagas/{saga_id}",
    responses(
        (status = 501, description = "事件管道与 Saga 为进程内模拟实现，未接线真实投递与持久化"),
        (status = 400, description = "saga_id 不是 UUID"),
        (status = 401, description = "未授权"),
        (status = 403, description = "缺少 finance:event:read"),
    ),
    params(
        ("saga_id" = String, Path, description = "saga 实例 ID（UUID）"),
    ),
    tag = "Finance Events & Sagas",
    operation_id = "get_saga",
)]
pub async fn get_saga(Path(saga_id): Path<String>) -> ApiResponse<SagaInstance> {
    if let Err(msg) = validate_saga_id(&saga_id) {
        return ApiResponse::bad_request(&msg);
    }
    ApiResponse::not_implemented(EVENT_PIPELINE_INMEMORY_NOT_IMPLEMENTED)
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["finance:event:read", "finance:event:write"])),
    request_body = StartSagaRequest,
    path = "/api/finance/sagas/start",
    tag = "Finance Events & Sagas",
    operation_id = "start_saga",
    responses(
        (status = 501, description = "事件管道与 Saga 为进程内模拟实现，未接线真实投递与持久化"),
        (status = 400, description = "saga_type 为空 / 超过 64 字符 / 含非法字符"),
        (status = 401, description = "未授权"),
        (status = 403, description = "缺少 finance:event:read 或 finance:event:write"),
    ),
)]
pub async fn start_saga(Json(req): Json<StartSagaRequest>) -> ApiResponse<StartSagaResponse> {
    if let Err(msg) = validate_saga_type(&req.saga_type) {
        return ApiResponse::bad_request(&msg);
    }
    ApiResponse::not_implemented(EVENT_PIPELINE_INMEMORY_NOT_IMPLEMENTED)
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["finance:event:read", "finance:event:write"])),
    path = "/api/finance/sagas/{saga_id}/compensate",
    tag = "Finance Events & Sagas",
    operation_id = "compensate_saga",
    params(
        ("saga_id" = String, Path, description = "saga 实例 ID（UUID）"),
    ),
    responses(
        (status = 501, description = "事件管道与 Saga 为进程内模拟实现，未接线真实投递与持久化"),
        (status = 400, description = "saga_id 不是 UUID"),
        (status = 401, description = "未授权"),
        (status = 403, description = "缺少 finance:event:read 或 finance:event:write"),
    ),
)]
pub async fn compensate_saga(Path(saga_id): Path<String>) -> ApiResponse<CompensateSagaResponse> {
    if let Err(msg) = validate_saga_id(&saga_id) {
        return ApiResponse::bad_request(&msg);
    }
    ApiResponse::not_implemented(EVENT_PIPELINE_INMEMORY_NOT_IMPLEMENTED)
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["finance:event:read"])),
    path = "/api/finance/sagas/stats",
    tag = "Finance Events & Sagas",
    operation_id = "saga_stats",
    responses(
        (status = 501, description = "事件管道与 Saga 为进程内模拟实现，未接线真实投递与持久化"),
        (status = 401, description = "未授权"),
        (status = 403, description = "缺少 finance:event:read"),
    ),
)]
pub async fn saga_stats() -> ApiResponse<SagaStats> {
    ApiResponse::not_implemented(EVENT_PIPELINE_INMEMORY_NOT_IMPLEMENTED)
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["finance:event:read"])),
    path = "/api/finance/pipeline/stats",
    responses(
        (status = 501, description = "事件管道与 Saga 为进程内模拟实现，未接线真实投递与持久化"),
        (status = 401, description = "未授权"),
        (status = 403, description = "缺少 finance:event:read"),
    ),
    tag = "Finance Events & Sagas",
    operation_id = "pipeline_stats",
)]
pub async fn pipeline_stats() -> ApiResponse<PipelineStats> {
    ApiResponse::not_implemented(EVENT_PIPELINE_INMEMORY_NOT_IMPLEMENTED)
}

// =============================================================================
// 路由
// =============================================================================

pub fn event_routes() -> Router<AppState> {
    Router::new()
        .route("/events/handlers", get(list_handlers))
        .route("/events/process", post(process_events))
        .route("/sagas", get(list_sagas))
        .route("/sagas/stats", get(saga_stats))
        .route("/sagas/start", post(start_saga))
        .route("/sagas/{saga_id}", get(get_saga))
        .route("/sagas/{saga_id}/compensate", post(compensate_saga))
        .route("/pipeline/stats", get(pipeline_stats))
        // 批 41：事件/Saga 观测路由统一挂 finance:event:read 细码（纵深防御；
        // 写端点另有服务内全局写门 require_scope_write("finance", WRITE_SCOPES)
        // 的 event 域要求 finance:event:write，见 main.rs）。
        // 因此写端点（POST）的真实门槛是「读码 + 写码」两个都要，注解按 AND 语义写成两码数组。
        .layer(axum::middleware::from_fn(
            topems_shared_auth::middleware::require_permission("finance:event:read"),
        ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::events::VoucherCreatedEvent;
    use crate::domain::saga::{SagaAction, SagaActionType, SagaInstance, SagaStep, SagaStepStatus};
    use chrono::Utc;
    use serde::{Deserialize, Serialize};
    use serde_json::{from_value, to_value, Value};

    fn uid() -> String {
        uuid::Uuid::new_v4().to_string()
    }
    fn now() -> chrono::DateTime<Utc> {
        Utc::now()
    }

    fn roundtrip<T: Serialize + for<'de> Deserialize<'de>>(v: &T) {
        let a = to_value(v).unwrap();
        let b: T = from_value(a.clone()).unwrap();
        let c = to_value(&b).unwrap();
        assert_eq!(a, c);
    }

    fn evt() -> FinanceDomainEvent {
        FinanceDomainEvent::VoucherCreated(VoucherCreatedEvent {
            voucher_id: uid(),
            voucher_no: "V-1".into(),
            voucher_type: "journal".into(),
            total_amount: 1.0,
            created_by: "u".into(),
            occurred_at: now(),
        })
    }

    #[test]
    fn handlers_response_roundtrip() {
        roundtrip(&HandlersResponse {
            handlers: vec!["h1".into(), "h2".into()],
            count: 2,
        });
        roundtrip(&HandlersResponse {
            handlers: vec![],
            count: 0,
        });
    }

    #[test]
    fn start_saga_request_roundtrip() {
        roundtrip(&StartSagaRequest {
            saga_type: "VoucherPosting".into(),
            payload: Value::from(uid()),
        });
    }

    #[test]
    fn start_saga_response_roundtrip() {
        roundtrip(&StartSagaResponse {
            saga_id: uid(),
            status: SagaStatus::Running,
        });
        roundtrip(&StartSagaResponse {
            saga_id: uid(),
            status: SagaStatus::Completed,
        });
    }

    #[test]
    fn compensate_saga_response_roundtrip() {
        roundtrip(&CompensateSagaResponse {
            saga_id: uid(),
            status: SagaStatus::Compensated,
        });
    }

    #[test]
    fn sagas_list_response_roundtrip() {
        roundtrip(&SagasListResponse {
            items: vec![],
            total: 0,
        });
        let step = SagaStep {
            id: uid(),
            name: "step-1".into(),
            action: SagaAction {
                action_type: SagaActionType::HttpPost,
                target_service: "fin".into(),
                endpoint: "/do".into(),
                payload: Value::Null,
            },
            compensation: SagaAction {
                action_type: SagaActionType::HttpPost,
                target_service: "fin".into(),
                endpoint: "/undo".into(),
                payload: Value::Null,
            },
            status: SagaStepStatus::Completed,
            started_at: Some(now()),
            completed_at: Some(now()),
            error: None,
        };
        let inst = SagaInstance {
            id: uid(),
            saga_type: "VoucherPosting".into(),
            status: SagaStatus::Completed,
            steps: vec![step],
            current_step: 1,
            started_at: now(),
            completed_at: Some(now()),
            correlation_id: uid(),
            payload: Value::from(42),
            result: Some(Value::from("ok")),
            error: None,
        };
        roundtrip(&SagasListResponse {
            items: vec![inst],
            total: 1,
        });
    }

    #[test]
    fn process_events_request_roundtrip() {
        roundtrip(&ProcessEventsRequest {
            events: vec![(evt(), uid())],
        });
    }

    #[test]
    fn validate_saga_type_rejects_bad_values() {
        assert!(validate_saga_type("VoucherPosting").is_ok());
        assert!(validate_saga_type("  Voucher_Posting-2  ").is_ok());
        assert!(validate_saga_type("").is_err());
        assert!(validate_saga_type("   ").is_err());
        assert!(validate_saga_type(&"A".repeat(MAX_SAGA_TYPE_LEN + 1)).is_err());
        assert!(validate_saga_type("Voucher Posting").is_err());
        assert!(validate_saga_type("Voucher;DROP").is_err());
    }

    #[test]
    fn validate_saga_id_rejects_non_uuid() {
        assert!(validate_saga_id(&uid()).is_ok());
        assert!(validate_saga_id("").is_err());
        assert!(validate_saga_id("not-a-uuid").is_err());
        assert!(validate_saga_id("' OR 1=1 --").is_err());
    }

    #[test]
    fn validate_process_events_bounds() {
        assert!(validate_process_events(&[]).is_err());

        let too_many: Vec<(FinanceDomainEvent, String)> =
            (0..=MAX_PROCESS_EVENTS).map(|_| (evt(), uid())).collect();
        assert!(validate_process_events(&too_many).is_err());

        let ok: Vec<(FinanceDomainEvent, String)> =
            (0..MAX_PROCESS_EVENTS).map(|_| (evt(), uid())).collect();
        assert!(validate_process_events(&ok).is_ok());

        assert!(validate_process_events(&[(evt(), String::new())]).is_err());
        assert!(validate_process_events(&[(evt(), "   ".into())]).is_err());
        assert!(validate_process_events(&[(evt(), "tenant-a".into())]).is_err());
    }
}
