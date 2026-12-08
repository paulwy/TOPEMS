//! IM 通讯录 → HRM 企业只读目录的用户身份客户端与视图映射。
//!
//! 方案 A（企业员工只读目录）：communication 不维护好友/分组关系，`list_contacts`
//! 与 `get_contact` 以**当前用户身份**透传调用 HRM `/directory`；个人好友/分组写
//! 端点仍返回 501（见 `im.rs` 注解），待方案 B 个人关系链立项。
//!
//! 认证口径与 `svc/mobile/src/modules/service_proxy.rs` 一致：复制一个不带系统通道
//! 标记的干净客户端，注入用户 Bearer 与租户头，租户/权限随真实用户走，不做服务令牌提权。

use axum::http::header::AUTHORIZATION;
use axum::http::HeaderMap;
use serde::Deserialize;
use serde_json::{json, Value};
use uuid::Uuid;

use topems_shared_core::error::TopemsError;
use topems_shared_service_client::service_client::api::hrm_api::{
    HrmApi, HrmDirectoryEntry, HrmDirectoryPage,
};
use topems_shared_service_client::service_client::trait_api::TypedServiceClient;

/// 用同一 base_url 构造不带系统通道标记的用户身份客户端。
///
/// 构造失败（理论上仅 URL 非法）时回退原客户端，由上游错误映射统一返回 503。
pub fn user_scoped_hrm(
    client: &TypedServiceClient<HrmApi>,
    headers: &HeaderMap,
) -> TypedServiceClient<HrmApi> {
    let base = client.base_url().to_string();
    match TypedServiceClient::<HrmApi>::new(HrmApi::default(), base) {
        Ok(mut scoped) => {
            if let Some(token) = bearer_token(headers) {
                scoped.set_auth_token(token);
            }
            // HRM 按租户鉴权（require_tenant）：透传当前请求的租户/公司头；
            // 不补默认租户，缺租户时由 HRM 明确返回 400。
            for name in ["x-tenant-id", "x-company-id"] {
                if let Some(value) = headers.get(name).and_then(|h| h.to_str().ok()) {
                    let value = value.trim();
                    if !value.is_empty() {
                        scoped.add_header(name, value);
                    }
                }
            }
            scoped
        }
        Err(e) => {
            tracing::warn!("构造 HRM 用户身份客户端失败，回退原客户端: {e}");
            client.clone()
        }
    }
}

/// 从 `Authorization: Bearer <token>` 提取用户令牌（兼容小写 `bearer`）。
fn bearer_token(headers: &HeaderMap) -> Option<String> {
    let raw = headers.get(AUTHORIZATION)?.to_str().ok()?.trim();
    raw.strip_prefix("Bearer ")
        .or_else(|| raw.strip_prefix("bearer "))
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

/// HRM 上游错误 → IM 对外 HTTP 状态与文案。
///
/// - 401/403：用户令牌无效或无目录访问权，统一按 403 提示（不暴露上游细节）；
/// - 404：单人查询未命中；
/// - 5xx / 网络 / 超时 / 熔断：通讯录依赖不可用，返回 503（不再用 501 伪装“未实现”）；
/// - 其余：502（上游协议/业务异常）。
pub fn map_directory_error(err: &TopemsError) -> (u16, String) {
    match err {
        TopemsError::ServiceError { status_code, .. } => match *status_code {
            401 | 403 => (403, "无通讯录访问权限".to_string()),
            404 => (404, "联系人不存在".to_string()),
            500..=599 => (503, "通讯录服务暂不可用".to_string()),
            _ => (502, "通讯录服务请求失败".to_string()),
        },
        TopemsError::NetworkRequest(_) | TopemsError::RequestTimeout => {
            (503, "通讯录服务暂不可用".to_string())
        }
        _ => (503, "通讯录服务暂不可用".to_string()),
    }
}

/// HRM 目录条目 → IM 联系人视图。
///
/// `id` 即 IAM `user_id`（IM 会话以用户 ID 为准）；`department` 取部门名称。
pub fn to_im_contact(entry: HrmDirectoryEntry) -> Value {
    json!({
        "id": entry.user_id,
        "name": entry.name,
        "department": entry.department_name,
        "position": entry.position,
        "avatar_url": entry.avatar_url,
    })
}

/// 分页目录 → IM 列表 `data`（snake_case，沿用 communication 统一信封）。
pub fn directory_page_data(page: HrmDirectoryPage) -> Value {
    json!({
        "items": page.items.into_iter().map(to_im_contact).collect::<Vec<_>>(),
        "total": page.total,
        "page": page.page.unwrap_or(1),
        "page_size": page.page_size.unwrap_or(20),
    })
}

/// `GET /im/contacts` 查询参数（白名单；`include_inactive` 由服务端固定为 false）。
#[derive(Debug, Default, Deserialize)]
pub struct ContactListQuery {
    pub keyword: Option<String>,
    pub department_id: Option<Uuid>,
    pub page: Option<i64>,
    pub page_size: Option<i64>,
}

impl ContactListQuery {
    /// 归一化：关键词去空白并截断到 100 字符；页码从 1 起；每页 1–100。
    pub fn normalized(&self) -> (Option<String>, Option<Uuid>, i64, i64) {
        let keyword = self
            .keyword
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|s| s.chars().take(100).collect::<String>());
        let page = self.page.unwrap_or(1).max(1);
        let page_size = self.page_size.unwrap_or(20).clamp(1, 100);
        (keyword, self.department_id, page, page_size)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry() -> HrmDirectoryEntry {
        HrmDirectoryEntry {
            user_id: Uuid::parse_str("11111111-1111-4111-8111-111111111111").unwrap(),
            employee_id: Uuid::parse_str("22222222-2222-4222-8222-222222222222").unwrap(),
            name: "张三".to_string(),
            department_id: Some(Uuid::nil()),
            department_name: Some("研发部".to_string()),
            position: Some("高级工程师".to_string()),
            avatar_url: None,
        }
    }

    #[test]
    fn contact_view_maps_user_id_and_department_name() {
        let v = to_im_contact(entry());
        assert_eq!(v["id"], "11111111-1111-4111-8111-111111111111");
        assert_eq!(v["name"], "张三");
        assert_eq!(v["department"], "研发部");
        assert_eq!(v["position"], "高级工程师");
        assert!(v["avatar_url"].is_null());
        // 白名单：不得出现 employee_id / 部门 ID 之外的敏感字段（此处仅断言不含手机等）。
        assert!(v.get("phone").is_none());
        assert!(v.get("email").is_none());
    }

    #[test]
    fn page_data_uses_snake_case_and_defaults() {
        let page = HrmDirectoryPage {
            items: vec![entry()],
            total: 1,
            page: None,
            page_size: None,
            total_pages: None,
        };
        let v = directory_page_data(page);
        assert_eq!(v["total"], 1);
        assert_eq!(v["page"], 1);
        assert_eq!(v["page_size"], 20);
        assert_eq!(v["items"].as_array().unwrap().len(), 1);
    }

    #[test]
    fn query_normalizes_keyword_and_paging() {
        let q = ContactListQuery {
            keyword: Some("  张三  ".to_string()),
            department_id: None,
            page: Some(0),
            page_size: Some(999),
        };
        let (kw, _dept, page, size) = q.normalized();
        assert_eq!(kw.as_deref(), Some("张三"));
        assert_eq!(page, 1);
        assert_eq!(size, 100);

        let long = "a".repeat(200);
        let q2 = ContactListQuery {
            keyword: Some(long),
            ..ContactListQuery::default()
        };
        let (kw2, _, _, _) = q2.normalized();
        assert_eq!(kw2.unwrap().chars().count(), 100);

        let blank = ContactListQuery {
            keyword: Some("   ".to_string()),
            ..ContactListQuery::default()
        };
        assert!(blank.normalized().0.is_none());
    }

    #[test]
    fn error_mapping_covers_auth_not_found_and_unavailable() {
        let auth = TopemsError::ServiceError {
            status_code: 403,
            message: "forbidden".into(),
        };
        assert_eq!(map_directory_error(&auth).0, 403);

        let unauthorized = TopemsError::ServiceError {
            status_code: 401,
            message: "unauthorized".into(),
        };
        assert_eq!(map_directory_error(&unauthorized).0, 403);

        let not_found = TopemsError::ServiceError {
            status_code: 404,
            message: "missing".into(),
        };
        assert_eq!(map_directory_error(&not_found).0, 404);

        let upstream_500 = TopemsError::ServiceError {
            status_code: 502,
            message: "bad gateway".into(),
        };
        assert_eq!(map_directory_error(&upstream_500).0, 503);

        let timeout = TopemsError::RequestTimeout;
        assert_eq!(map_directory_error(&timeout).0, 503);

        let network = TopemsError::NetworkRequest("dns".into());
        assert_eq!(map_directory_error(&network).0, 503);
    }

    #[test]
    fn bearer_extraction_handles_scheme_case_and_blank() {
        let mut headers = HeaderMap::new();
        headers.insert(AUTHORIZATION, "Bearer abc123".parse().unwrap());
        assert_eq!(bearer_token(&headers).as_deref(), Some("abc123"));

        let mut lower = HeaderMap::new();
        lower.insert(AUTHORIZATION, "bearer xyz".parse().unwrap());
        assert_eq!(bearer_token(&lower).as_deref(), Some("xyz"));

        let mut blank = HeaderMap::new();
        blank.insert(AUTHORIZATION, "Bearer   ".parse().unwrap());
        assert!(bearer_token(&blank).is_none());

        assert!(bearer_token(&HeaderMap::new()).is_none());
    }
}
