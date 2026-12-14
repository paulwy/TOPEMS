// ==================== V44.0 AC-16: MDM 服务注册与健康检查 ====================

use axum::extract::{Path, Query, State};
use axum::Json;
use serde::Deserialize;

use topems_shared_core::response::ApiResponse;

use super::ApiState;

#[derive(Debug, Clone, serde::Serialize, Deserialize)]
pub struct MdmServiceInfo {
    pub service_id: String,
    pub service_name: String,
    pub endpoint: String,
    pub domains: Vec<String>,
    pub status: String,
    pub last_heartbeat: String,
    pub capabilities: Vec<String>,
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct ServiceRegistryV2 {
    pub services: Vec<MdmServiceInfo>,
    pub health_check_interval: i32,
}

#[derive(Debug, Deserialize)]
pub struct MdmServiceRegisterRequest {
    pub service_id: Option<String>,
    pub service_name: String,
    pub endpoint: String,
    pub domains: Vec<String>,
    pub capabilities: Option<Vec<String>>,
}

#[derive(Debug, Deserialize)]
pub struct MdmServiceQuery {
    pub status: Option<String>,
    pub domain: Option<String>,
}

// 本模块 6 条端点在进程内 SERVICE_REGISTRY（lazy_static Mutex<ServiceRegistryStore>）里跑，
// 文件内 sqlx 出现 0 次；ServiceRegistryStore::new() 预置 4 个服务（svc-erp / svc-crm /
// svc-finance / svc-hr，endpoint 写死 http://erp:8080 等，状态一律 "healthy"），
// 注册、注销、心跳、健康检查全部只改内存，重启即丢，没有真实服务发现与健康探测。
// 现统一诚实 501，store 与种子删除；类型与请求 DTO 保留待整模块下线清理。

const SERVICE_REGISTRY_NOT_IMPLEMENTED: &str = "MDM 服务注册未接入真实数据：服务清单是启动时按硬编码名单预置的 4 条（svc-erp/svc-crm/svc-finance/svc-hr，endpoint 与 domains 都写死在代码里），注册、注销、心跳、健康检查只改进程内 HashMap，重启即丢，没有任何真实的服务发现或探测。";

// gate: admin-only
#[utoipa::path(
    post,
    security(("BearerAuth" = ["erp:mdm:admin"])),
    path = "/erp/master-data/services/register",
    tag = "Master Data",
    responses((status = 200, description = "（当前未实现）"),(status = 501, description = "内存服务清单：4 个服务按硬编码名单预置，心跳只改内存时间戳"),(status = 500, description = "服务内部错误"))
)]
pub async fn mdm_service_register(
    State(_state): State<ApiState>,
    Json(_req): Json<MdmServiceRegisterRequest>,
) -> ApiResponse<MdmServiceInfo> {
    ApiResponse::not_implemented(SERVICE_REGISTRY_NOT_IMPLEMENTED)
}

// gate: admin-only
#[utoipa::path(
    delete,
    security(("BearerAuth" = ["erp:mdm:admin"])),
    path = "/master-data/services/{service_id}/deregister",
    tag = "Master Data",
    params(("serviceId" = String, Path, description = "服务ID")),
    responses((status = 200, description = "（当前未实现）"),(status = 501, description = "内存服务清单：4 个服务按硬编码名单预置，心跳只改内存时间戳"),(status = 500, description = "服务内部错误"))
)]
pub async fn mdm_service_deregister_delete(
    _state: State<ApiState>,
    _path: Path<String>,
) -> ApiResponse<serde_json::Value> {
    ApiResponse::not_implemented(SERVICE_REGISTRY_NOT_IMPLEMENTED)
}

// gate: admin-only
#[utoipa::path(
    post,
    security(("BearerAuth" = ["erp:mdm:admin"])),
    path = "/master-data/services/{service_id}/deregister",
    tag = "Master Data",
    params(("serviceId" = String, Path, description = "服务ID")),
    responses((status = 200, description = "（当前未实现）"),(status = 501, description = "内存服务清单：4 个服务按硬编码名单预置，心跳只改内存时间戳"),(status = 500, description = "服务内部错误"))
)]
pub async fn mdm_service_deregister(
    State(_state): State<ApiState>,
    Path(_service_id): Path<String>,
) -> ApiResponse<serde_json::Value> {
    ApiResponse::not_implemented(SERVICE_REGISTRY_NOT_IMPLEMENTED)
}

// gate: admin-only
#[utoipa::path(
    post,
    security(("BearerAuth" = ["erp:mdm:admin"])),
    path = "/api/erp/master-data/services/{service_id}/heartbeat",
    tag = "Master Data",
    params(("serviceId" = String, Path, description = "服务ID")),
    responses((status = 200, description = "（当前未实现）"),(status = 501, description = "内存服务清单：4 个服务按硬编码名单预置，心跳只改内存时间戳"),(status = 500, description = "服务内部错误"))
)]
pub async fn mdm_service_heartbeat(
    State(_state): State<ApiState>,
    Path(_service_id): Path<String>,
) -> ApiResponse<MdmServiceInfo> {
    ApiResponse::not_implemented(SERVICE_REGISTRY_NOT_IMPLEMENTED)
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["erp:mdm:read"])),
    path = "/erp/master-data/services",
    tag = "Master Data",
    responses((status = 200, description = "（当前未实现）"),(status = 501, description = "内存服务清单：4 个服务按硬编码名单预置，心跳只改内存时间戳"),(status = 500, description = "服务内部错误"))
)]
pub async fn mdm_service_list(
    State(_state): State<ApiState>,
    Query(_params): Query<MdmServiceQuery>,
) -> ApiResponse<Vec<MdmServiceInfo>> {
    ApiResponse::not_implemented(SERVICE_REGISTRY_NOT_IMPLEMENTED)
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["erp:mdm:read"])),
    path = "/api/erp/master-data/services/{service_id}/health",
    tag = "Master Data",
    params(("serviceId" = String, Path, description = "服务ID")),
    responses((status = 200, description = "（当前未实现）"),(status = 501, description = "内存服务清单：4 个服务按硬编码名单预置，心跳只改内存时间戳"),(status = 500, description = "服务内部错误"))
)]
pub async fn mdm_service_health(
    State(_state): State<ApiState>,
    Path(_service_id): Path<String>,
) -> ApiResponse<MdmServiceInfo> {
    ApiResponse::not_implemented(SERVICE_REGISTRY_NOT_IMPLEMENTED)
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]
mod tests {
    use super::*;

    #[test]
    fn test_mdm_service_info_serialization() {
        let info = MdmServiceInfo {
            service_id: "svc-erp".to_string(),
            service_name: "ERP 服务".to_string(),
            endpoint: "http://erp:8080".to_string(),
            domains: vec!["customer".to_string(), "supplier".to_string()],
            status: "active".to_string(),
            last_heartbeat: "2024-01-01T00:00:00Z".to_string(),
            capabilities: vec!["read".to_string(), "write".to_string()],
        };
        let json = serde_json::to_value(&info).unwrap();
        assert_eq!(json["service_id"], "svc-erp");
        assert_eq!(json["service_name"], "ERP 服务");
        assert_eq!(json["endpoint"], "http://erp:8080");
        assert_eq!(json["domains"][0], "customer");
        assert_eq!(json["status"], "active");
        assert_eq!(json["last_heartbeat"], "2024-01-01T00:00:00Z");
        assert_eq!(json["capabilities"][0], "read");
    }

    #[test]
    fn test_mdm_service_info_deserialize() {
        let json = r#"{
            "service_id": "svc-crm",
            "service_name": "CRM 服务",
            "endpoint": "http://crm:8080",
            "domains": ["customer"],
            "status": "inactive",
            "last_heartbeat": "2024-01-02T00:00:00Z",
            "capabilities": ["read"]
        }"#;
        let info: MdmServiceInfo = serde_json::from_str(json).unwrap();
        assert_eq!(info.service_id, "svc-crm");
        assert_eq!(info.service_name, "CRM 服务");
        assert_eq!(info.status, "inactive");
        assert_eq!(info.domains.len(), 1);
    }

    #[test]
    fn test_service_registry_v2_serialization() {
        let registry = ServiceRegistryV2 {
            services: vec![],
            health_check_interval: 30,
        };
        let json = serde_json::to_value(&registry).unwrap();
        assert_eq!(json["health_check_interval"], 30);
        assert!(json["services"].as_array().unwrap().is_empty());
    }

    #[test]
    fn test_mdm_service_register_request_deserialize() {
        let json = r#"{
            "service_id": "svc-wms",
            "service_name": "WMS 服务",
            "endpoint": "http://wms:8080",
            "domains": ["product", "inventory"],
            "capabilities": ["read", "write", "sync"]
        }"#;
        let request: MdmServiceRegisterRequest = serde_json::from_str(json).unwrap();
        assert_eq!(request.service_id.as_deref(), Some("svc-wms"));
        assert_eq!(request.service_name, "WMS 服务");
        assert_eq!(request.endpoint, "http://wms:8080");
        assert_eq!(request.domains.len(), 2);
        assert_eq!(request.capabilities.as_ref().unwrap().len(), 3);
    }

    #[test]
    fn test_mdm_service_register_request_minimal() {
        let json = r#"{
            "service_name": "新服务",
            "endpoint": "http://new:8080",
            "domains": ["customer"]
        }"#;
        let request: MdmServiceRegisterRequest = serde_json::from_str(json).unwrap();
        assert!(request.service_id.is_none());
        assert_eq!(request.service_name, "新服务");
        assert!(request.capabilities.is_none());
    }

    #[test]
    fn test_mdm_service_query_deserialize() {
        let query = "status=active&domain=customer";
        let params: MdmServiceQuery = serde_urlencoded::from_str(query).unwrap();
        assert_eq!(params.status.as_deref(), Some("active"));
        assert_eq!(params.domain.as_deref(), Some("customer"));
    }

    #[test]
    fn test_mdm_service_query_default() {
        let query = "";
        let params: MdmServiceQuery = serde_urlencoded::from_str(query).unwrap();
        assert!(params.status.is_none());
        assert!(params.domain.is_none());
    }
}
