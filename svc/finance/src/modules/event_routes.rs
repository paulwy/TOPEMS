// V45.0 Track A: Finance 事件管理 HTTP 端点
// =============================================================================
// 事件管道 / Saga 的管理与查询接口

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
const EVENT_PIPELINE_INMEMORY_NOT_IMPLEMENTED: &str =
    "Finance 事件管道与 Saga 协调器当前是进程内模拟：事件只发布到内存发布器、副作用（同步/缓存失效/通知）只被记录不执行，Saga 步骤不发起真实调用也不落库，重启即丢；为避免返回「处理完成/执行成功」而实际无任何投递，已下线";

use topems_shared_core::response::ApiResponse;
use utoipa::ToSchema;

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
    security(("BearerAuth" = ["finance:read"])),
    path = "/events/handlers",
    responses(
        (status = 501, description = "事件管道与 Saga 为进程内模拟实现，未接线真实投递与持久化"),
        (status = 401, description = "未授权"),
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
    security(("BearerAuth" = ["finance:event:write"])),
    request_body = ProcessEventsRequest,
    path = "/api/finance/events/process",
    tag = "Auto-Backfill",
    responses((status = 501, description = "事件管道与 Saga 为进程内模拟实现，未接线真实投递与持久化"), (status = 401, description = "未授权")),
)]
pub async fn process_events(Json(_req): Json<ProcessEventsRequest>) -> ApiResponse<PipelineResult> {
    ApiResponse::not_implemented(EVENT_PIPELINE_INMEMORY_NOT_IMPLEMENTED)
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["finance:event:read"])),
    path = "/api/finance/sagas",
    tag = "Auto-Backfill",
    responses((status = 501, description = "事件管道与 Saga 为进程内模拟实现，未接线真实投递与持久化"), (status = 401, description = "未授权")),
)]
pub async fn list_sagas() -> ApiResponse<SagasListResponse> {
    ApiResponse::not_implemented(EVENT_PIPELINE_INMEMORY_NOT_IMPLEMENTED)
}
#[utoipa::path(
    get,
    security(("BearerAuth" = ["finance:read"])),
    path = "/sagas/{saga_id}",
    responses(
        (status = 501, description = "事件管道与 Saga 为进程内模拟实现，未接线真实投递与持久化"),
        (status = 401, description = "未授权"),
    ),
    params(
        ("saga_id" = String, Path, description = "资源 ID"),
    ),
    tag = "Finance Events & Sagas",
    operation_id = "get_saga",
)]

pub async fn get_saga(Path(_saga_id): Path<String>) -> ApiResponse<SagaInstance> {
    ApiResponse::not_implemented(EVENT_PIPELINE_INMEMORY_NOT_IMPLEMENTED)
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["finance:event:write"])),
    request_body = StartSagaRequest,
    path = "/api/finance/sagas/start",
    tag = "Auto-Backfill",
    responses((status = 501, description = "事件管道与 Saga 为进程内模拟实现，未接线真实投递与持久化"), (status = 401, description = "未授权")),
)]
pub async fn start_saga(Json(_req): Json<StartSagaRequest>) -> ApiResponse<StartSagaResponse> {
    ApiResponse::not_implemented(EVENT_PIPELINE_INMEMORY_NOT_IMPLEMENTED)
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["finance:event:write"])),
    path = "/api/finance/sagas/{saga_id}/compensate",
    tag = "Auto-Backfill",
    params(
        ("saga_id" = String, Path, description = "saga_id"),
    ),
    responses((status = 501, description = "事件管道与 Saga 为进程内模拟实现，未接线真实投递与持久化"), (status = 401, description = "未授权")),
)]
pub async fn compensate_saga(Path(_saga_id): Path<String>) -> ApiResponse<CompensateSagaResponse> {
    ApiResponse::not_implemented(EVENT_PIPELINE_INMEMORY_NOT_IMPLEMENTED)
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["finance:event:read"])),
    path = "/api/finance/sagas/stats",
    tag = "Auto-Backfill",
    responses((status = 501, description = "事件管道与 Saga 为进程内模拟实现，未接线真实投递与持久化"), (status = 401, description = "未授权")),
)]
pub async fn saga_stats() -> ApiResponse<SagaStats> {
    ApiResponse::not_implemented(EVENT_PIPELINE_INMEMORY_NOT_IMPLEMENTED)
}
#[utoipa::path(
    get,
    security(("BearerAuth" = ["finance:read"])),
    path = "/pipeline/stats",
    responses(
        (status = 501, description = "事件管道与 Saga 为进程内模拟实现，未接线真实投递与持久化"),
        (status = 401, description = "未授权"),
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
        // 写端点在网关层 require_finance_write 已要求 finance:admin）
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
        let evt = FinanceDomainEvent::VoucherCreated(VoucherCreatedEvent {
            voucher_id: uid(),
            voucher_no: "V-1".into(),
            voucher_type: "journal".into(),
            total_amount: 1.0,
            created_by: "u".into(),
            occurred_at: now(),
        });
        roundtrip(&ProcessEventsRequest {
            events: vec![(evt, uid())],
        });
    }
}
