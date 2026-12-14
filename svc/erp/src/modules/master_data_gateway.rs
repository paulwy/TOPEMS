// ==================== V44.0 AC-16: MDM API 网关层 ====================
// 网关把请求真实转发到后端聚合入口（MONOLITH_SERVICE_URL，未配置时回落到本服务端口），
// 下游状态码 / 响应体 / 耗时原样回传；统计为进程内计数器（重启清零）。
// 聚合查询（aggregate）缺少可核实的多服务聚合数据源，返回 501。

use axum::extract::{Json, State};
use axum::http::HeaderValue;
use serde::Deserialize;
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::LazyLock;
use std::time::{Duration, Instant};

use topems_shared_core::response::ApiResponse;

use super::ApiState;

#[derive(Debug, Clone, serde::Serialize, Deserialize)]
pub struct GatewayRequest {
    pub path: String,
    pub method: String,
    pub headers: HashMap<String, String>,
    pub body: Option<serde_json::Value>,
    pub tenant_id: Option<String>,
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct GatewayResponse {
    pub status: i32,
    pub body: Option<serde_json::Value>,
    pub headers: HashMap<String, String>,
    pub latency_ms: u64,
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct GatewayError {
    pub code: String,
    pub message: String,
    pub details: Option<serde_json::Value>,
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct GatewayRoute {
    pub path: String,
    pub target_service: String,
    pub methods: Vec<String>,
    pub transformations: Vec<String>,
    pub rate_limit: i32,
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct MdmApiGateway {
    pub routes: Vec<GatewayRoute>,
    pub transformations: Vec<String>,
    pub aggregations: Vec<String>,
    pub rate_limits: HashMap<String, i32>,
}

#[derive(Debug, Deserialize)]
pub struct GatewayRouteRequest {
    pub path: String,
    pub method: String,
    pub body: Option<serde_json::Value>,
    pub headers: Option<HashMap<String, String>>,
}

#[derive(Debug, Deserialize)]
pub struct GatewayBatchRequest {
    pub requests: Vec<GatewayRouteRequest>,
}

#[derive(Debug, Deserialize)]
pub struct GatewayAggregateRequest {
    pub entities: Vec<String>,
    pub fields: Option<Vec<String>>,
}

const GATEWAY_PATH_PREFIX: &str = "/api/";
const GATEWAY_RECURSIVE_PREFIX: &str = "/api/erp/master-data/gateway";
const GATEWAY_FORWARD_TIMEOUT_SECS: u64 = 30;
const GATEWAY_BODY_TRUNCATE_BYTES: usize = 8192;
const GATEWAY_AGGREGATE_NOT_IMPLEMENTED: &str =
    "聚合查询尚未实现：当前没有可核实的多服务聚合数据源，请直接查询各服务实体端点";

/// 可转发的目标前缀（`/api/<service>/` 段），仅用于 stats 的只读展示。
const GATEWAY_TARGET_PREFIXES: &[&str] = &[
    "erp", "crm", "finance", "hrm", "mes", "scm", "wms", "aps", "pm", "ehs", "admin",
];

const GATEWAY_FORWARD_METHODS: &[&str] = &["GET", "POST", "PUT", "PATCH", "DELETE"];

static GATEWAY_CLIENT: LazyLock<reqwest::Client> = LazyLock::new(|| {
    reqwest::Client::builder()
        .timeout(Duration::from_secs(GATEWAY_FORWARD_TIMEOUT_SECS))
        .build()
        .unwrap_or_else(|_| reqwest::Client::new())
});

#[derive(Default)]
struct GatewayCounters {
    request_count: AtomicU64,
    error_count: AtomicU64,
    total_latency_ms: AtomicU64,
}

static GATEWAY_COUNTERS: LazyLock<GatewayCounters> = LazyLock::new(GatewayCounters::default);

/// 转发目标：优先 `MONOLITH_SERVICE_URL`（模块化单体统一入口），否则回落本服务端口。
fn gateway_base_url() -> String {
    if let Some(url) = std::env::var("MONOLITH_SERVICE_URL")
        .ok()
        .map(|v| v.trim().trim_end_matches('/').to_string())
        .filter(|v| !v.is_empty())
    {
        return url;
    }
    let port = std::env::var("ERP_PORT")
        .ok()
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty())
        .unwrap_or_else(|| "8010".to_string());
    format!("http://localhost:{port}")
}

fn parse_forward_method(method: &str) -> Option<reqwest::Method> {
    match method.trim().to_ascii_uppercase().as_str() {
        "GET" => Some(reqwest::Method::GET),
        "POST" => Some(reqwest::Method::POST),
        "PUT" => Some(reqwest::Method::PUT),
        "PATCH" => Some(reqwest::Method::PATCH),
        "DELETE" => Some(reqwest::Method::DELETE),
        _ => None,
    }
}

fn validate_forward_path(path: &str) -> Result<&str, &'static str> {
    let trimmed = path.trim();
    if !trimmed.starts_with(GATEWAY_PATH_PREFIX) {
        return Err("转发路径必须以 /api/ 开头");
    }
    if trimmed.contains("://") || trimmed.contains("..") {
        return Err("转发路径不允许包含协议或上级目录");
    }
    if trimmed.starts_with(GATEWAY_RECURSIVE_PREFIX) {
        return Err("网关不允许转发到自身端点");
    }
    Ok(trimmed)
}

fn passthrough_header(name: &str) -> Option<reqwest::header::HeaderName> {
    match name.trim().to_ascii_lowercase().as_str() {
        "authorization" => Some(reqwest::header::AUTHORIZATION),
        "content-type" => Some(reqwest::header::CONTENT_TYPE),
        "accept" => Some(reqwest::header::ACCEPT),
        "x-tenant-id" => Some(reqwest::header::HeaderName::from_static("x-tenant-id")),
        "x-request-id" => Some(reqwest::header::HeaderName::from_static("x-request-id")),
        _ => None,
    }
}

fn record_forward(latency_ms: u64, failed: bool) {
    GATEWAY_COUNTERS
        .request_count
        .fetch_add(1, Ordering::Relaxed);
    GATEWAY_COUNTERS
        .total_latency_ms
        .fetch_add(latency_ms, Ordering::Relaxed);
    if failed {
        GATEWAY_COUNTERS.error_count.fetch_add(1, Ordering::Relaxed);
    }
}

fn derived_routes() -> Vec<GatewayRoute> {
    GATEWAY_TARGET_PREFIXES
        .iter()
        .map(|service| GatewayRoute {
            path: format!("{GATEWAY_PATH_PREFIX}{service}/"),
            target_service: (*service).to_string(),
            methods: GATEWAY_FORWARD_METHODS
                .iter()
                .map(|m| (*m).to_string())
                .collect(),
            transformations: Vec::new(),
            rate_limit: 0,
        })
        .collect()
}

/// 真实转发单条请求。Err 携带 (http 状态码, 说明)，用于 400 / 502。
#[allow(clippy::as_conversions, clippy::cast_possible_truncation)]
async fn forward_request(req: &GatewayRouteRequest) -> Result<GatewayResponse, (u16, String)> {
    let method = parse_forward_method(&req.method)
        .ok_or((400u16, format!("不支持的方法 {}", req.method)))?;
    let path = validate_forward_path(&req.path).map_err(|m| (400u16, m.to_string()))?;
    let url = format!("{}{}", gateway_base_url(), path);

    let started = Instant::now();
    let mut builder = GATEWAY_CLIENT.request(method, &url);
    if let Some(headers) = &req.headers {
        for (name, value) in headers {
            if let (Some(header_name), Ok(header_value)) =
                (passthrough_header(name), HeaderValue::from_str(value))
            {
                builder = builder.header(header_name, header_value);
            }
        }
    }
    if let Some(body) = &req.body {
        builder = builder.json(body);
    }

    let upstream = builder
        .send()
        .await
        .map_err(|e| (502u16, format!("转发下游失败：{e}")))?;

    let status = i32::from(upstream.status().as_u16());
    let upstream_headers = upstream.headers().clone();
    let bytes = upstream
        .bytes()
        .await
        .map_err(|e| (502u16, format!("读取下游响应失败：{e}")))?;

    let body = if bytes.is_empty() {
        None
    } else {
        match serde_json::from_slice::<serde_json::Value>(&bytes) {
            Ok(value) => Some(value),
            Err(_) => {
                let slice = bytes.get(..GATEWAY_BODY_TRUNCATE_BYTES).unwrap_or(&bytes);
                Some(serde_json::Value::String(
                    String::from_utf8_lossy(slice).to_string(),
                ))
            }
        }
    };

    let mut headers = HashMap::new();
    if let Some(content_type) = upstream_headers.get(reqwest::header::CONTENT_TYPE) {
        if let Ok(text) = content_type.to_str() {
            headers.insert("Content-Type".to_string(), text.to_string());
        }
    }

    let latency_ms = started.elapsed().as_millis() as u64;
    record_forward(latency_ms, status >= 400);

    Ok(GatewayResponse {
        status,
        body,
        headers,
        latency_ms,
    })
}

// gate: admin-only
#[utoipa::path(
    post,
    security(("BearerAuth" = ["erp:mdm:admin"])),
    path = "/erp/master-data/gateway/route",
    tag = "Master Data",
    responses(
        (status = 200, description = "网关完成转发，下游状态码与响应体在 body.status / body.body 中", body = ApiResponse<serde_json::Value>),
        (status = 400, description = "方法或转发路径不合法"),
        (status = 502, description = "下游不可达或超时"),
        (status = 500, description = "内部错误"),
    )
)]
pub async fn mdm_gateway_route(
    State(_state): State<ApiState>,
    Json(req): Json<GatewayRouteRequest>,
) -> ApiResponse<GatewayResponse> {
    match forward_request(&req).await {
        Ok(response) => ApiResponse::success(response, "已转发到下游"),
        Err((400, message)) => ApiResponse::bad_request(&message),
        Err((code, message)) => ApiResponse::error(code, &message),
    }
}

// gate: admin-only
#[utoipa::path(
    post,
    security(("BearerAuth" = ["erp:mdm:admin"])),
    path = "/erp/master-data/gateway/batch",
    tag = "Master Data",
    responses(
        (status = 200, description = "批量转发完成，每项含独立下游状态码", body = ApiResponse<serde_json::Value>),
        (status = 500, description = "内部错误"),
    )
)]
pub async fn mdm_gateway_batch(
    State(_state): State<ApiState>,
    Json(req): Json<GatewayBatchRequest>,
) -> ApiResponse<Vec<GatewayResponse>> {
    let mut responses = Vec::with_capacity(req.requests.len());
    for item in &req.requests {
        match forward_request(item).await {
            Ok(response) => responses.push(response),
            Err((code, message)) => {
                record_forward(0, true);
                responses.push(GatewayResponse {
                    status: i32::from(code),
                    body: Some(serde_json::json!({
                        "code": code,
                        "success": false,
                        "message": message,
                        "path": item.path,
                    })),
                    headers: HashMap::new(),
                    latency_ms: 0,
                });
            }
        }
    }
    ApiResponse::success(responses, "批量转发完成")
}

// gate: admin-only
#[utoipa::path(
    post,
    security(("BearerAuth" = ["erp:mdm:admin"])),
    path = "/api/erp/master-data/gateway/aggregate",
    tag = "Master Data",
    operation_id = "mdm_gateway_aggregate",
    responses(
        (status = 200, description = "OK"),
        (status = 501, description = "聚合查询尚未实现（无可核实的多服务聚合数据源）"),
        (status = 500, description = "内部错误"),
    )
)]
pub async fn mdm_gateway_aggregate(
    State(_state): State<ApiState>,
    Json(_req): Json<GatewayAggregateRequest>,
) -> ApiResponse<serde_json::Value> {
    ApiResponse::not_implemented(GATEWAY_AGGREGATE_NOT_IMPLEMENTED)
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["erp:mdm:read"])),
    path = "/erp/master-data/gateway/stats",
    tag = "Master Data",
    responses((status = 200, description = "获取 MDM 网关统计成功", body = ApiResponse<serde_json::Value>))
)]
#[allow(clippy::as_conversions, clippy::cast_precision_loss)]
pub async fn mdm_gateway_stats(State(_state): State<ApiState>) -> ApiResponse<serde_json::Value> {
    let requests = GATEWAY_COUNTERS.request_count.load(Ordering::Relaxed);
    let errors = GATEWAY_COUNTERS.error_count.load(Ordering::Relaxed);
    let total_latency = GATEWAY_COUNTERS.total_latency_ms.load(Ordering::Relaxed);
    let avg_latency = if requests > 0 {
        (total_latency as f64) / (requests as f64)
    } else {
        0.0
    };
    let error_rate = if requests > 0 {
        (errors as f64) / (requests as f64)
    } else {
        0.0
    };
    let routes = derived_routes();

    ApiResponse::success(
        serde_json::json!({
            "total_requests": requests,
            "error_count": errors,
            "error_rate": error_rate,
            "avg_latency_ms": avg_latency,
            "routes_count": routes.len(),
            "routes": routes,
            "target_base": gateway_base_url(),
            "aggregate_implemented": false,
        }),
        "网关统计",
    )
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]
mod tests {
    use super::*;

    #[test]
    fn test_gateway_request_serialization() {
        let mut headers = HashMap::new();
        headers.insert("Content-Type".to_string(), "application/json".to_string());
        let request = GatewayRequest {
            path: "/api/erp/customers".to_string(),
            method: "GET".to_string(),
            headers,
            body: None,
            tenant_id: Some("tenant1".to_string()),
        };
        let json = serde_json::to_value(&request).unwrap();
        assert_eq!(json["path"], "/api/erp/customers");
        assert_eq!(json["method"], "GET");
        assert_eq!(json["tenant_id"], "tenant1");
    }

    #[test]
    fn test_gateway_request_deserialize() {
        let json = r#"{
            "path": "/api/erp/products",
            "method": "POST",
            "headers": {"Authorization": "Bearer token"},
            "body": {"name": "产品A"},
            "tenant_id": "tenant2"
        }"#;
        let request: GatewayRequest = serde_json::from_str(json).unwrap();
        assert_eq!(request.path, "/api/erp/products");
        assert_eq!(request.method, "POST");
        assert_eq!(request.tenant_id.as_deref(), Some("tenant2"));
        assert!(request.body.is_some());
    }

    #[test]
    fn test_gateway_response_serialization() {
        let mut headers = HashMap::new();
        headers.insert("Content-Type".to_string(), "application/json".to_string());
        let response = GatewayResponse {
            status: 200,
            body: Some(serde_json::json!({"success": true})),
            headers,
            latency_ms: 150,
        };
        let json = serde_json::to_value(&response).unwrap();
        assert_eq!(json["status"], 200);
        assert_eq!(json["latency_ms"], 150);
        assert_eq!(json["body"]["success"], true);
    }

    #[test]
    fn test_gateway_error_serialization() {
        let error = GatewayError {
            code: "NOT_FOUND".to_string(),
            message: "资源不存在".to_string(),
            details: Some(serde_json::json!({"resource": "customer"})),
        };
        let json = serde_json::to_value(&error).unwrap();
        assert_eq!(json["code"], "NOT_FOUND");
        assert_eq!(json["message"], "资源不存在");
        assert_eq!(json["details"]["resource"], "customer");
    }

    #[test]
    fn test_gateway_route_serialization() {
        let route = GatewayRoute {
            path: "/api/erp/customers".to_string(),
            target_service: "erp".to_string(),
            methods: vec!["GET".to_string(), "POST".to_string()],
            transformations: vec!["rename_fields".to_string()],
            rate_limit: 100,
        };
        let json = serde_json::to_value(&route).unwrap();
        assert_eq!(json["path"], "/api/erp/customers");
        assert_eq!(json["target_service"], "erp");
        assert_eq!(json["methods"][0], "GET");
        assert_eq!(json["rate_limit"], 100);
    }

    #[test]
    fn test_gateway_route_request_deserialize() {
        let json = r#"{
            "path": "/api/erp/customers",
            "method": "GET",
            "body": null,
            "headers": {"Authorization": "Bearer token"}
        }"#;
        let request: GatewayRouteRequest = serde_json::from_str(json).unwrap();
        assert_eq!(request.path, "/api/erp/customers");
        assert_eq!(request.method, "GET");
        assert!(request.body.is_none());
        assert!(request.headers.is_some());
    }

    #[test]
    fn test_gateway_batch_request_deserialize() {
        let json = r#"{
            "requests": [
                {"path": "/api/erp/customers/1", "method": "GET"},
                {"path": "/api/erp/customers/2", "method": "GET"}
            ]
        }"#;
        let request: GatewayBatchRequest = serde_json::from_str(json).unwrap();
        assert_eq!(request.requests.len(), 2);
        assert_eq!(request.requests[0].path, "/api/erp/customers/1");
    }

    #[test]
    fn test_gateway_aggregate_request_deserialize() {
        let json = r#"{
            "entities": ["customer", "product", "order"],
            "fields": ["id", "name", "status"]
        }"#;
        let request: GatewayAggregateRequest = serde_json::from_str(json).unwrap();
        assert_eq!(request.entities.len(), 3);
        assert_eq!(request.fields.as_ref().unwrap().len(), 3);
    }

    #[test]
    fn test_gateway_aggregate_request_minimal() {
        let json = r#"{"entities": ["customer"]}"#;
        let request: GatewayAggregateRequest = serde_json::from_str(json).unwrap();
        assert_eq!(request.entities.len(), 1);
        assert!(request.fields.is_none());
    }

    #[test]
    fn test_parse_forward_method_case_insensitive_and_whitelisted() {
        assert!(parse_forward_method("get").is_some());
        assert!(parse_forward_method(" Post ").is_some());
        assert!(parse_forward_method("DELETE").is_some());
        assert!(parse_forward_method("OPTIONS").is_none());
        assert!(parse_forward_method("TRACE").is_none());
    }

    #[test]
    fn test_validate_forward_path_rejects_unsafe_and_recursive() {
        assert_eq!(
            validate_forward_path("/api/erp/customers"),
            Ok("/api/erp/customers")
        );
        assert!(validate_forward_path("/erp/customers").is_err());
        assert!(validate_forward_path("/api/erp/http://evil").is_err());
        assert!(validate_forward_path("/api/erp/../../admin").is_err());
        assert!(validate_forward_path("/api/erp/master-data/gateway/route").is_err());
    }

    #[test]
    fn test_derived_routes_declare_no_fake_limits() {
        let routes = derived_routes();
        assert_eq!(routes.len(), GATEWAY_TARGET_PREFIXES.len());
        for route in &routes {
            assert!(route.path.starts_with("/api/"));
            assert!(route.path.ends_with('/'));
            assert!(route.transformations.is_empty());
            assert_eq!(route.rate_limit, 0);
        }
    }

    #[test]
    fn test_passthrough_header_whitelist() {
        assert!(passthrough_header("Authorization").is_some());
        assert!(passthrough_header("x-tenant-id").is_some());
        assert!(passthrough_header("Cookie").is_none());
        assert!(passthrough_header("Host").is_none());
    }
}
