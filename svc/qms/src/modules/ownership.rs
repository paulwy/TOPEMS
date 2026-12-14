//! 跨域属主校验：`product_id` / `process_id` 属于 pdm 主数据，QMS 不能直连 `pdm` schema
//! （`only_own_schema_query!` 禁止），也不能靠反向 FK 兜底（跨库没有 FK）。
//!
//! 通道：调用 pdm 的内部端点 `POST /api/internal/pdm/ownership/check`，用
//! `X-Internal-Token` 共享密钥认证，显式传 `tenant_id`。这条通道不涉及用户权限
//! （QMS 操作者不一定有 `pdm:read`），也不需要服务令牌携带租户。
//!
//! 失败语义：**fail-closed**。
//! - 端点明确回 `false` → `400 xxx 不属于本租户`（调用方能改数据修正）；
//! - 令牌缺失 / 端点不可达 / 5xx → `502`，消息里写明「未校验」，绝不降级放行。
//!
//! 口径见 `docs/audit/2026-12/待决项拍板-2026-12-13.md` §7。

use serde::{Deserialize, Serialize};
use std::time::Duration;
use topems_shared_core::response::ApiResponse;
use uuid::Uuid;

const OWNERSHIP_PATH: &str = "/api/internal/pdm/ownership/check";
const DEFAULT_PDM_URL: &str = "http://localhost:8031";
const TIMEOUT: Duration = Duration::from_secs(3);

#[derive(Debug, Serialize)]
struct CheckRequest {
    tenant_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    product_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    process_id: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
struct CheckResponse {
    #[serde(default)]
    product_exists: Option<bool>,
    #[serde(default)]
    process_exists: Option<bool>,
}

/// 校验不通过的两种原因：确定不归属（可改） / 上游不可用（不可放行）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Violation {
    /// pdm 明确返回「该 id 在本租户下不存在」。
    NotOwned,
    /// 通道不可用：令牌缺失、连接失败、超时、5xx、响应结构不符。
    Upstream(String),
}

impl Violation {
    /// 统一映射到 HTTP 语义：400 可纠正 / 502 上游故障。
    pub fn into_response<T>(self, field: &str) -> ApiResponse<T> {
        match self {
            Violation::NotOwned => ApiResponse::bad_request(&format!("{field} 不属于本租户")),
            Violation::Upstream(detail) => ApiResponse::bad_gateway(&format!(
                "主数据服务（pdm）不可用，未能校验 {field}，已拒绝写入：{detail}"
            )),
        }
    }
}

/// 校验产品归属。
pub async fn ensure_product(tenant_id: Uuid, product_id: Uuid) -> Result<(), Violation> {
    ensure(tenant_id, Some(product_id), None).await
}

/// 校验工艺归属。
pub async fn ensure_process(tenant_id: Uuid, process_id: Uuid) -> Result<(), Violation> {
    ensure(tenant_id, None, Some(process_id)).await
}

/// 校验产品 + 工艺（一次往返；FMEA 这类同时引用两者时用）。
pub async fn ensure_product_and_process(
    tenant_id: Uuid,
    product_id: Option<Uuid>,
    process_id: Option<Uuid>,
) -> Result<(), Violation> {
    if product_id.is_none() && process_id.is_none() {
        return Ok(());
    }
    ensure(tenant_id, product_id, process_id).await
}

async fn ensure(
    tenant_id: Uuid,
    product_id: Option<Uuid>,
    process_id: Option<Uuid>,
) -> Result<(), Violation> {
    let token = std::env::var("INTERNAL_API_TOKEN")
        .ok()
        .map(|t| t.trim().to_string())
        .filter(|t| !t.is_empty())
        .ok_or_else(|| {
            Violation::Upstream("INTERNAL_API_TOKEN 未配置，内部校验通道不可用".to_string())
        })?;

    let base = std::env::var("PDM_SERVICE_URL")
        .unwrap_or_else(|_| DEFAULT_PDM_URL.to_string())
        .trim_end_matches('/')
        .to_string();
    let url = format!("{base}{OWNERSHIP_PATH}");

    let req = CheckRequest {
        tenant_id: tenant_id.to_string(),
        product_id: product_id.map(|id| id.to_string()),
        process_id: process_id.map(|id| id.to_string()),
    };

    let resp = topems_shared_core::shared_http_client()
        .post(&url)
        .header("X-Internal-Token", token)
        .json(&req)
        .timeout(TIMEOUT)
        .send()
        .await
        .map_err(|e| Violation::Upstream(format!("pdm 不可达: {e}")))?;

    let status = resp.status();
    if !status.is_success() {
        let body = resp.text().await.unwrap_or_default();
        let body = body.chars().take(200).collect::<String>();
        return Err(Violation::Upstream(format!(
            "pdm 属主校验返回 HTTP {}: {}",
            status.as_u16(),
            body
        )));
    }

    let body: CheckResponse = resp
        .json()
        .await
        .map_err(|e| Violation::Upstream(format!("pdm 属主校验响应无法解析: {e}")))?;

    evaluate(product_id.is_some(), process_id.is_some(), &body)
}

/// 响应 → 结论。抽成纯函数便于反证「拿到 false 一定拒、缺字段也算拒」。
fn evaluate(want_product: bool, want_process: bool, body: &CheckResponse) -> Result<(), Violation> {
    if want_product {
        match body.product_exists {
            Some(true) => {}
            Some(false) => return Err(Violation::NotOwned),
            None => {
                return Err(Violation::Upstream(
                    "pdm 响应缺少 product_exists 字段".to_string(),
                ))
            }
        }
    }
    if want_process {
        match body.process_exists {
            Some(true) => {}
            Some(false) => return Err(Violation::NotOwned),
            None => {
                return Err(Violation::Upstream(
                    "pdm 响应缺少 process_exists 字段".to_string(),
                ))
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn body(product: Option<bool>, process: Option<bool>) -> CheckResponse {
        CheckResponse {
            product_exists: product,
            process_exists: process,
        }
    }

    #[test]
    fn owned_is_ok() {
        assert!(evaluate(true, false, &body(Some(true), None)).is_ok());
        assert!(evaluate(false, true, &body(None, Some(true))).is_ok());
        assert!(evaluate(true, true, &body(Some(true), Some(true))).is_ok());
    }

    #[test]
    fn explicit_false_is_not_owned() {
        assert_eq!(
            evaluate(true, false, &body(Some(false), None)),
            Err(Violation::NotOwned)
        );
        assert_eq!(
            evaluate(false, true, &body(None, Some(false))),
            Err(Violation::NotOwned)
        );
    }

    /// 缺字段不能被当成「没查过所以放过」——那是静默降级。
    #[test]
    fn missing_field_is_upstream_error_not_pass() {
        assert!(matches!(
            evaluate(true, false, &body(None, None)),
            Err(Violation::Upstream(_))
        ));
        assert!(matches!(
            evaluate(true, true, &body(Some(true), None)),
            Err(Violation::Upstream(_))
        ));
    }

    #[test]
    fn violation_maps_to_400_or_502() {
        assert_eq!(
            Violation::NotOwned.into_response::<()>("product_id").code,
            400
        );
        assert_eq!(
            Violation::Upstream("timeout".to_string())
                .into_response::<()>("process_id")
                .code,
            502
        );
    }
}
