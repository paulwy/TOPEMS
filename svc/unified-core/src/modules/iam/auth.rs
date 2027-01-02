use axum::extract::Extension;
use axum::http::HeaderMap;
use axum::response::{IntoResponse, Response};
use axum::{extract::State, Json};
use prometheus::{register_int_counter_vec, IntCounterVec};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use sqlx::Row;
use std::sync::OnceLock;
use topems_shared_db::scope::Db;
use utoipa::ToSchema;
use uuid::Uuid;

use crate::modules::audit::record_login_event;
use topems_shared_auth::auth::generate_refresh_token;
use topems_shared_auth::auth::Claims;

/// 用户无 active membership 时的登录租户兜底（与历史行为一致）。
const DEFAULT_TENANT_ID: &str = "00000000-0000-0000-0000-000000000001";

/// 错误响应的真实 HTTP 状态：`error_value` 只构造 body，直接 `Json(...)` 会让 400/401/409/500
/// 全部以 HTTP 200 返回，前端按状态码判断会当成成功。
#[allow(clippy::expect_used)]
fn err_json(code: u16, message: &str) -> Response {
    (
        axum::http::StatusCode::from_u16(code)
            .unwrap_or(axum::http::StatusCode::INTERNAL_SERVER_ERROR),
        Json(topems_shared_core::response::error_value(code, message)),
    )
        .into_response()
}

/// membership 查询失败计数（`path` = login / refresh / logout）。
///
/// 失败**不回落默认租户**：宁可 5xx，也不能把用户静默签到错误租户。
static MEMBERSHIP_LOOKUP_ERRORS: OnceLock<IntCounterVec> = OnceLock::new();
/// 无 active membership、回落默认租户的计数（`path` = login / refresh）。
///
/// 2026-12-30 起只有超管（`is_superuser`，平台侧身份）还会走回落；
/// 普通账号无成员关系一律拒绝登录，计入 `MEMBERSHIP_REJECTIONS`。
static MEMBERSHIP_FALLBACKS: OnceLock<IntCounterVec> = OnceLock::new();
/// 非超管账号无 active membership、被拒绝登录的计数（`path` = login / refresh）。
static MEMBERSHIP_REJECTIONS: OnceLock<IntCounterVec> = OnceLock::new();

#[allow(clippy::expect_used)]
fn membership_lookup_error_metric() -> &'static IntCounterVec {
    MEMBERSHIP_LOOKUP_ERRORS.get_or_init(|| {
        register_int_counter_vec!(
            "auth_membership_lookup_error_total",
            "Membership lookup errors on login/refresh/logout (no default-tenant fallback)",
            &["path"]
        )
        .expect("failed to register auth_membership_lookup_error_total")
    })
}

#[allow(clippy::expect_used)]
fn membership_fallback_metric() -> &'static IntCounterVec {
    MEMBERSHIP_FALLBACKS.get_or_init(|| {
        register_int_counter_vec!(
            "auth_membership_fallback_total",
            "Platform superuser without active membership falling back to default tenant",
            &["path"]
        )
        .expect("failed to register auth_membership_fallback_total")
    })
}

#[allow(clippy::expect_used)]
fn membership_rejection_metric() -> &'static IntCounterVec {
    MEMBERSHIP_REJECTIONS.get_or_init(|| {
        register_int_counter_vec!(
            "auth_membership_rejected_total",
            "Login/refresh rejected because a non-superuser account has no active tenant membership",
            &["path"]
        )
        .expect("failed to register auth_membership_rejected_total")
    })
}

/// #18 HttpOnly 迁移：refresh_token 走 HttpOnly Cookie（双轨兼容）
///
/// - cookie 优先：`refresh_token` 从 Cookie 头提取（Path=/，HttpOnly，SameSite=Lax）
/// - body 降级：Cookie 缺失时回退到 JSON body 的 `refresh_token`（兼容旧客户端 / 测试 / 其它端）
fn extract_refresh_token(headers: &HeaderMap, payload: &serde_json::Value) -> Option<String> {
    if let Some(cookie) = headers
        .get(axum::http::header::COOKIE)
        .and_then(|v| v.to_str().ok())
    {
        for part in cookie.split(';') {
            let part = part.trim();
            if let Some((k, v)) = part.split_once('=') {
                if k.trim() == "refresh_token" {
                    let v = v.trim().to_string();
                    if !v.is_empty() {
                        return Some(v);
                    }
                }
            }
        }
    }
    payload
        .get("refresh_token")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string())
        .filter(|s| !s.is_empty())
}

/// 解析可选 JSON 请求体，兼容「无 body / 无 Content-Type」的 Cookie 优先调用。
///
/// refresh / logout 是 HttpOnly Cookie 优先、body 降级的双轨端点：纯 Cookie 模式下客户端
/// 不带 body，Axios 因此也不会发送 `Content-Type: application/json`。axum 的 `Json` 提取器
/// 遇到缺失或非 JSON 的 Content-Type 会直接回 415，与双轨设计冲突。这里手动读取原始 body：
/// - 空 body 回落 `Value::Null`（等价 body 降级未命中）；
/// - 非空但 JSON 解析失败返回 `Err`，由调用方回 400，避免坏 body 被静默吞成「缺少 refresh_token」。
///
/// 安全依赖：去掉 `Json` 提取器后，这两个端点不再有 Content-Type 这层 CSRF 缓冲，跨站请求
/// 只能靠 refresh Cookie 的 `SameSite=Lax`（见 `build_refresh_token_cookie`）挡住；不要把该
/// Cookie 的 SameSite 改成 `None`，否则会同时打开 CSRF 面。
fn optional_json_payload(body: &[u8]) -> Result<serde_json::Value, serde_json::Error> {
    if body.is_empty() {
        return Ok(serde_json::Value::Null);
    }
    serde_json::from_slice::<serde_json::Value>(body)
}

/// #18：构造 refresh_token HttpOnly Cookie（Set-Cookie 头值）
///
/// - HttpOnly：JS 不可读（缓解 XSS 窃取）
/// - SameSite=Lax：跨站 POST 不携带（缓解 CSRF）
/// - Secure：HTTPS 强制；localhost 属浏览器安全上下文，dev 下同样生效
/// - Path=/：login/logout/refresh 全路径可携带
fn build_refresh_token_cookie(value: &str, max_age_secs: Option<i64>) -> String {
    let mut cookie = format!("refresh_token={}; Path=/; HttpOnly; SameSite=Lax", value);
    if std::env::var("TOPEMS_COOKIE_SECURE")
        .map(|v| v != "false")
        .unwrap_or(true)
    {
        cookie.push_str("; Secure");
    }
    if let Some(max_age) = max_age_secs {
        cookie.push_str(&format!("; Max-Age={}", max_age));
    }
    cookie
}

/// 密码重置统一应答：存在/不存在账号、处理成功均返回同一文案，避免账号枚举。
const PASSWORD_RESET_ACK: &str = "如果该邮箱已注册，重置申请已提交给系统管理员";

fn hash_token(token: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(token.as_bytes());
    let result = hasher.finalize();
    hex::encode(result)
}

/// 失败登录审计：best-effort 写入，不阻断 400/401 响应。
///
/// 失败口径（为什么记、怎么记）：
/// - 参数缺失 / 用户不存在 / 账号禁用 / 密码错误 / 查询异常 五类都记 `status='failed'`，
///   用于撞库与暴力破解回溯；失败尝试不产生 session，写入成本低；
/// - 失败发生在认证完成前，租户尚未确认 → 显式落平台哨兵
///   [`topems_shared_auth::middleware::tenant_scope::PLATFORM_TENANT_ID`]，
///   并依赖 `status='failed'` 与成功登录（真实租户）区分，不再使用"裸 nil 兜底"；
/// - 写失败已在 `record_login_event` 内输出 ERROR + 指标，这里显式消费 Result，
///   不再用 `let _ =` 静默丢弃，但不把审计故障升级成 500（避免审计库抖动导致全站无法登录）。
async fn record_failed_login(
    db: &topems_shared_db::Db,
    user_id: Option<Uuid>,
    username: &str,
    ip_address: Option<&str>,
    user_agent: Option<&str>,
    reason: &str,
) {
    if record_login_event(
        db,
        topems_shared_auth::middleware::tenant_scope::PLATFORM_TENANT_ID,
        user_id,
        username,
        ip_address,
        user_agent,
        "failed",
        Some(reason),
    )
    .await
    .is_err()
    {
        // record_login_event 内部已 ERROR + 计数；此处保留显式分支，避免静默丢弃。
        tracing::debug!("失败登录审计写入失败（已由 record_login_event 上报）");
    }
}

#[allow(dead_code)]
#[derive(Debug, Clone, Deserialize, ToSchema)]
#[schema(as = LoginRequest)]
struct LoginRequest {
    username: String,
    password: String,
}

#[derive(Debug, Clone, sqlx::FromRow)]
struct UserRow {
    id: Uuid,
    username: String,
    password_hash: String,
    email: String,
    full_name: Option<String>,
    is_active: bool,
    is_superuser: bool,
    roles: Option<Vec<String>>,
    permissions: Option<Vec<String>>,
    created_at: Option<chrono::DateTime<chrono::Utc>>,
    must_change_password: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[schema(as = LoginResponseData)]
struct LoginResponseData {
    access_token: String,
    refresh_token: String,
    token_type: String,
    expires_in: i64,
    user: UserInfo,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
struct UserInfo {
    id: String,
    username: String,
    email: String,
    full_name: Option<String>,
    is_active: bool,
    is_superuser: bool,
    created_at: Option<chrono::DateTime<chrono::Utc>>,
    roles: Vec<String>,
    permissions: Vec<String>,
    must_change_password: bool,
}

// perm: 公开端点（routes/mod.rs:148 无鉴权层），security(()) 表示无需鉴权
#[utoipa::path(
    post,
    security(()),
    path = "/iam/auth/login",
    tag = "IAM-Auth",
    request_body(content = Object, description = "任意 JSON 请求体"),
    responses(
        (status = 200, description = "登录成功"),
        (status = 400, description = "参数错误"),
        (status = 401, description = "用户名或密码错误"),
        (status = 500, description = "登录失败"),
    ),
    security(),
)]
#[axum::debug_handler]
#[allow(
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss
)]
pub async fn login(
    State(state): State<crate::AppState>,
    headers: HeaderMap,
    Json(payload): Json<serde_json::Value>,
) -> impl IntoResponse {
    let username = payload
        .get("username")
        .and_then(|v| v.as_str())
        .unwrap_or("");
    let password = payload
        .get("password")
        .and_then(|v| v.as_str())
        .unwrap_or("");

    let ip_address_opt = headers
        .get("X-Forwarded-For")
        .and_then(|h| h.to_str().ok())
        .or_else(|| headers.get("X-Real-IP").and_then(|h| h.to_str().ok()));

    let ip_addr_opt = if ip_address_opt.map(|s| s == "unknown").unwrap_or(true) {
        None
    } else {
        ip_address_opt
    };

    let user_agent = headers
        .get("User-Agent")
        .and_then(|h| h.to_str().ok())
        .map(|s| s.to_string());

    tracing::info!("IAM auth login called with username: {}", username);

    if username.is_empty() || password.is_empty() {
        record_failed_login(
            &state.db,
            None,
            username,
            ip_addr_opt,
            user_agent.as_deref(),
            "用户名和密码不能为空",
        )
        .await;
        return (
            axum::http::StatusCode::BAD_REQUEST,
            Json(topems_shared_core::response::error_value(
                400,
                "用户名和密码不能为空",
            )),
        )
            .into_response();
    }

    // 登录无 Claims / 无请求上下文：用户查询走系统通道（显式 nil 租户 + rls_system='on'）。
    let user_lookup: Result<Option<UserRow>, sqlx::Error> = async {
        let mut scope = state.db.scope_read_system().await?;
        let row = sqlx::query_as::<_, UserRow>(
            r#"
        SELECT u.id, u.username, u.email, u.password_hash,
          CASE WHEN $2 = 'en' THEN COALESCE(u.full_name_en, u.full_name) ELSE u.full_name END AS full_name,
          (u.status = 'active') AS is_active, u.is_superuser,
          COALESCE((SELECT ARRAY_AGG(DISTINCT r.name) FROM public.core_user_roles ur
                    JOIN public.core_roles r ON r.id = ur.role_id WHERE ur.user_id = u.id), '{}') AS roles,
          COALESCE((SELECT ARRAY_AGG(DISTINCT p.code) FROM public.core_permissions p
                    WHERE p.id = ANY (SELECT rp.permission_id FROM public.core_role_permissions rp
                                      JOIN public.core_user_roles ur ON ur.role_id = rp.role_id
                                      WHERE ur.user_id = u.id)), '{}') AS permissions,
          u.created_at AS created_at,
          COALESCE(u.must_change_password, false) AS must_change_password
        FROM iam.users u
        WHERE (u.username = $1 OR u.email = $1) AND u.deleted_at IS NULL
        "#,
        )
        .bind(username)
        .bind(topems_shared_core::locale::Locale::from_headers(&headers).as_sql())
        .fetch_optional(&mut scope)
        .await?;
        scope.commit().await?;
        Ok(row)
    }
    .await;

    let user = match user_lookup {
        Ok(Some(u)) => u,
        Ok(None) => {
            tracing::warn!("Login failed: user not found - {}", username);
            record_failed_login(
                &state.db,
                None,
                username,
                ip_addr_opt,
                user_agent.as_deref(),
                "用户不存在",
            )
            .await;
            return (
                axum::http::StatusCode::UNAUTHORIZED,
                Json(topems_shared_core::response::error_value(
                    401,
                    "用户名或密码错误",
                )),
            )
                .into_response();
        }
        Err(e) => {
            tracing::error!("查询用户失败: {}", e);
            record_failed_login(
                &state.db,
                None,
                username,
                ip_addr_opt,
                user_agent.as_deref(),
                "内部服务器错误",
            )
            .await;
            return (
                axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                Json(topems_shared_core::response::error_value(
                    500,
                    "内部服务器错误",
                )),
            )
                .into_response();
        }
    };

    if !user.is_active {
        tracing::warn!("Login failed: user is not active - {}", username);
        record_failed_login(
            &state.db,
            Some(user.id),
            &user.username,
            ip_addr_opt,
            user_agent.as_deref(),
            "用户账号已被禁用",
        )
        .await;
        return (
            axum::http::StatusCode::UNAUTHORIZED,
            Json(topems_shared_core::response::error_value(
                401,
                "用户账号已被禁用",
            )),
        )
            .into_response();
    }

    if !verify_password(password, &user.password_hash) {
        tracing::warn!("Login failed: invalid password for user - {}", username);
        record_failed_login(
            &state.db,
            Some(user.id),
            &user.username,
            ip_addr_opt,
            user_agent.as_deref(),
            "密码错误",
        )
        .await;
        return (
            axum::http::StatusCode::UNAUTHORIZED,
            Json(topems_shared_core::response::error_value(
                401,
                "用户名或密码错误",
            )),
        )
            .into_response();
    }

    let jwt_expire_minutes = state.auth_state.token_expiry_hours * 60;

    // P0-4：非超管登录签发改从规范化授权表实时解析（core_user_roles → core_roles /
    // core_role_permissions → core_permissions），与刷新换发同构，消除"登录空权、刷新才有"
    // 的不一致；超管保持原行为（roles 取反范式列、permissions = ["*"] 短路）。
    let (user_roles, user_permissions) = if user.is_superuser {
        (
            user.roles.clone().unwrap_or_default(),
            vec!["*".to_string()],
        )
    } else {
        crate::modules::iam::user::resolve_user_grants(&state.db, user.id).await
    };

    // 查询用户所属租户：超管无成员关系时回落默认租户，普通账号直接拒绝（不再静默回落）
    //
    // login 无 JWT、tenant_middleware 不会设置 `app.tenant_id`：membership 解析发生在
    // 租户确定之前，走系统通道（显式 nil 租户 + rls_system='on'）只读取该用户自身的
    // membership 行；之后的会话写入仍按解析出的真实租户设置 GUC。
    let tenant_id = match resolve_login_tenant(&state.db, user.id, "login", user.is_superuser).await
    {
        Ok(t) => Some(t),
        // 普通账号没有 active 成员关系：明确拒绝，不再落到自己不是成员的租户
        // （否则前端表现为「登录成功但列表全空 + 业务接口 403」，排障成本极高）。
        Err(LoginTenantError::NoMembership) => {
            return (
                axum::http::StatusCode::FORBIDDEN,
                Json(topems_shared_core::response::error_value(
                    403,
                    "账号未加入任何有效租户（成员关系缺失或已停用），请联系租户管理员",
                )),
            )
                .into_response();
        }
        Err(LoginTenantError::Lookup(_)) => {
            return (
                axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                Json(topems_shared_core::response::error_value(
                    500,
                    "内部服务器错误",
                )),
            )
                .into_response();
        }
    };

    // 会话/刷新令牌写入需绑定租户（RLS FORCE），提前解析为 Uuid 供 INSERT 使用
    let tenant_uuid = tenant_id.as_deref().and_then(|s| Uuid::parse_str(s).ok());
    // 登录审计行的租户：解析失败时显式落平台哨兵（resolve_login_tenant 已保证正常路径
    // 有真实租户，此分支仅防御解析异常，且不再是"静默 nil"）。
    let audit_tenant_id =
        tenant_uuid.unwrap_or(topems_shared_auth::middleware::tenant_scope::PLATFORM_TENANT_ID);
    let tenant_ctx = tenant_id.clone();
    let now = chrono::Utc::now();
    let exp = usize::try_from((now + chrono::Duration::minutes(jwt_expire_minutes)).timestamp())
        .unwrap_or(0);
    // 创建完整的 Claims，包含用户的真实 is_superuser 状态
    let claims = Claims {
        sub: user.id.to_string(),
        username: user.username.clone(),
        role: if user.is_superuser {
            "admin".to_string()
        } else {
            "user".to_string()
        },
        roles: user_roles.clone(),
        permissions: user_permissions.clone(),
        is_superuser: user.is_superuser,
        exp,
        iat: usize::try_from(now.timestamp()).unwrap_or(0),
        email: Some(user.email.clone()),
        department: None,
        tenant_id,
        department_id: None,
        position_id: None,
        position_code: None,
        must_change_password: user.must_change_password,
    };

    // P0：用户 token 采用紧凑编码，仅含身份/角色/权限版本哈希，权限由服务端解析。
    let access_token = match claims.encode_compact(&state.auth_state.jwt_secret) {
        Ok(token) => token,
        Err(e) => {
            tracing::error!("JWT 编码失败: {:?}", e);
            return err_json(500, "Token 生成失败");
        }
    };

    let access_token_hash = hash_token(&access_token);
    let refresh_token = generate_refresh_token();
    let refresh_token_hash = hash_token(&refresh_token);
    let expires_in = jwt_expire_minutes * 60;

    let access_expires_at =
        chrono::Utc::now() + chrono::Duration::hours(state.auth_state.token_expiry_hours);
    let refresh_expires_at =
        chrono::Utc::now() + chrono::Duration::hours(state.auth_state.token_expiry_hours * 7);

    // RLS FORCE：凭证 INSERT 必须带租户上下文（login 无 JWT，中间件不设置连接上下文）。
    //
    // 登录成功闭环 = 会话 + refresh token + 登录审计 + `iam.users.last_login_at` 回写，
    // 四件事放在同一事务：任一失败即整体回滚并返回 500。这样不会出现
    // "session 已建但审计缺失" 或 "审计已记但会话缺失" 的同源断裂
    // （此前 `let _ =` 吞错，导致 11-06 审计断档无法从响应/日志察觉）。
    let credentials_result: Result<(), sqlx::Error> = async {
        // tenant-system: login 无 JWT，先按 core_tenant_users 解析租户；本事务内 set_config('app.tenant_id' / app.rls_system) 显式设 GUC，会话+刷新令牌+审计+last_login_at 同事务提交
        let mut tx = state.pool.begin().await?;

        // 真实租户上下文 + 系统通道开关：会话/刷新令牌落真实租户，
        // 同时允许后续把上下文临时切回 nil 写登录审计。
        sqlx::query(
            "SELECT set_config('app.tenant_id', $1, true), \
                    set_config('app.rls_system', 'on', true)",
        )
        .bind(&tenant_ctx)
        .execute(&mut *tx)
        .await?;

        let session_id: Uuid = sqlx::query_scalar(
            "INSERT INTO public.core_sessions (user_id, tenant_id, token_hash, ip_address, user_agent, expires_at)
             VALUES ($1, $2, $3, $4::inet, $5, $6)
             RETURNING id",
        )
        .bind(user.id)
        .bind(tenant_uuid)
        .bind(&access_token_hash)
        .bind(ip_addr_opt)
        .bind(user_agent.as_deref())
        .bind(access_expires_at)
        .fetch_one(&mut *tx)
        .await?;

        // refresh token 归属到本会话，注销该会话时可按 session_id 级联吊销
        sqlx::query(
            "INSERT INTO public.core_refresh_tokens (user_id, tenant_id, token_hash, ip_address, user_agent, expires_at, session_id)
             VALUES ($1, $2, $3, $4::inet, $5, $6, $7)",
        )
        .bind(user.id)
        .bind(tenant_uuid)
        .bind(&refresh_token_hash)
        .bind(ip_addr_opt)
        .bind(user_agent.as_deref())
        .bind(refresh_expires_at)
        .bind(session_id)
        .execute(&mut *tx)
        .await?;

        // 登录审计与 session 同事务（成功只记一条，不重复写）。
        //
        // 登录已解析出真实租户（只有超管在无成员关系时才落默认租户），审计行必须落
        // 真实租户：写 nil 会让租户用户在自己的登录列表里看不到记录，并持续产出零租户行。
        // 事务上下文本就是真实租户，无需为审计切回 nil。
        crate::modules::audit::insert_login_log(
            &mut *tx,
            audit_tenant_id,
            Some(user.id),
            &user.username,
            ip_addr_opt,
            user_agent.as_deref(),
            "success",
            None,
        )
        .await?;

        // 成功登录回写最后登录时间/IP（失败登录不更新，避免污染"最近活跃"口径）
        sqlx::query(
            "UPDATE iam.users SET last_login_at = NOW(), last_login_ip = $2::inet WHERE id = $1",
        )
        .bind(user.id)
        .bind(ip_addr_opt)
        .execute(&mut *tx)
        .await?;

        tx.commit().await?;
        Ok(())
    }
    .await;

    if let Err(e) = credentials_result {
        topems_shared_core::metrics::AUDIT_WRITE_FAILURES_TOTAL
            .with_label_values(&["login_credentials"])
            .inc();
        tracing::error!(
            audit_write_failed = true,
            audit_kind = "login_credentials",
            username = %user.username,
            user_id = %user.id,
            error = %e,
            "登录凭据/审计写入失败，本次登录已整体回滚（未签发 token）"
        );
        return (
            axum::http::StatusCode::INTERNAL_SERVER_ERROR,
            Json(topems_shared_core::response::error_value(
                500,
                "登录失败，请稍后重试",
            )),
        )
            .into_response();
    }

    tracing::debug!("会话凭证与登录审计写入成功");

    // #18：签发 refresh_token 的同时写 HttpOnly Cookie（前端不再依赖 localStorage 持久化）
    let refresh_cookie = build_refresh_token_cookie(&refresh_token, None);

    let response_data = LoginResponseData {
        access_token,
        refresh_token,
        token_type: "Bearer".to_string(),
        expires_in,
        user: UserInfo {
            id: user.id.to_string(),
            username: user.username,
            email: user.email,
            full_name: user.full_name,
            is_active: user.is_active,
            is_superuser: user.is_superuser,
            created_at: user.created_at,
            roles: user_roles,
            permissions: user_permissions,
            must_change_password: user.must_change_password,
        },
    };

    tracing::info!("Login successful for user: {}", username);

    let login_body = serde_json::json!({
        "success": true,
        "message": "登录成功",
        "data": response_data,
        "code": 0
    });

    // #18：登录响应附带 refresh_token HttpOnly Cookie
    let mut headers = HeaderMap::new();
    if let Ok(cookie_value) = refresh_cookie.parse::<axum::http::HeaderValue>() {
        headers.insert(axum::http::header::SET_COOKIE, cookie_value);
    }
    (headers, Json(login_body)).into_response()
}

#[allow(dead_code)]
#[derive(Debug, Clone, Deserialize, ToSchema)]
#[schema(as = RegisterRequest)]
struct RegisterRequest {
    username: String,
    email: String,
    password: String,
    full_name: Option<String>,
}
// perm: 公开端点（routes/mod.rs:149 无鉴权层），security(()) 表示无需鉴权
#[utoipa::path(
    post,
    security(()),
    path = "/iam/auth/register",
    tag = "IAM-Auth",
    request_body(content = Object, description = "任意 JSON 请求体"),
    responses(
        (status = 200, description = "注册成功（账号 pending，待管理员激活）"),
        (status = 400, description = "参数错误"),
        (status = 403, description = "自助注册未开放"),
        (status = 409, description = "用户名或邮箱已存在"),
        (status = 500, description = "注册失败"),
    ),
    security(),
)]
pub async fn register(
    State(state): State<crate::AppState>,
    Json(payload): Json<serde_json::Value>,
) -> Response {
    let username = payload
        .get("username")
        .and_then(|v| v.as_str())
        .unwrap_or("");
    let email = payload.get("email").and_then(|v| v.as_str()).unwrap_or("");
    let password = payload
        .get("password")
        .and_then(|v| v.as_str())
        .unwrap_or("");
    let full_name = payload
        .get("full_name")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string());
    let full_name_en = payload
        .get("full_name_en")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string());

    tracing::info!("IAM auth register called with username: {}", username);

    // P1-3(S1)：自助注册默认关闭。仅当 REGISTER_ENABLED=true/1 时开放；开放时账号落
    // status='pending'，须管理员激活并分配角色/租户后方可登录（登录仅放行 status='active'），
    // 避免开放注册产生无角色/无租户的可登录僵尸账号。
    let register_enabled = std::env::var("REGISTER_ENABLED")
        .map(|v| v.eq_ignore_ascii_case("true") || v == "1")
        .unwrap_or(false);
    if !register_enabled {
        tracing::warn!("自助注册已关闭，拒绝注册尝试: {}", username);
        return err_json(403, "自助注册未开放，请联系管理员创建账号");
    }

    // 验证必填字段
    if username.is_empty() || email.is_empty() || password.is_empty() {
        return err_json(400, "用户名、邮箱和密码不能为空");
    }

    // 验证用户名格式（3-20字符，只允许字母、数字、下划线）
    if !username
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '_')
        || username.len() < 3
        || username.len() > 20
    {
        return err_json(400, "用户名必须为3-20个字符，只允许字母、数字和下划线");
    }

    // 验证邮箱格式
    if !email.contains('@') || !email.contains('.') {
        return err_json(400, "请输入有效的邮箱地址");
    }

    // 验证密码强度：与创建用户/改密/admin 工具同一实现
    if let Err(message) = validate_password_strength(password) {
        return err_json(400, &message);
    }

    // 检查用户名是否已存在（注册无 Claims：系统通道读）
    let username_exists: Result<i64, sqlx::Error> = async {
        let mut scope = state.db.scope_read_system().await?;
        let count =
            sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM iam.users WHERE username = $1")
                .bind(username)
                .fetch_one(&mut scope)
                .await?;
        scope.commit().await?;
        Ok(count)
    }
    .await;
    match username_exists {
        Ok(count) if count > 0 => {
            return err_json(409, "用户名已存在");
        }
        Ok(_) => {}
        Err(e) => {
            tracing::error!("查询用户失败: {}", e);
            return err_json(500, "内部服务器错误");
        }
    }

    // 检查邮箱是否已存在（注册无 Claims：系统通道读）
    let email_exists: Result<i64, sqlx::Error> = async {
        let mut scope = state.db.scope_read_system().await?;
        let count = sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM iam.users WHERE email = $1")
            .bind(email)
            .fetch_one(&mut scope)
            .await?;
        scope.commit().await?;
        Ok(count)
    }
    .await;
    match email_exists {
        Ok(count) if count > 0 => {
            return err_json(409, "邮箱已被注册");
        }
        Ok(_) => {}
        Err(e) => {
            tracing::error!("查询用户失败: {}", e);
            return err_json(500, "内部服务器错误");
        }
    }

    // 哈希密码
    let password_hash = match bcrypt::hash(password, bcrypt::DEFAULT_COST) {
        Ok(h) => h,
        Err(e) => {
            tracing::error!("密码哈希失败: {}", e);
            return err_json(500, "内部服务器错误");
        }
    };

    // 创建用户：统一写 iam.users（身份权威表；2026-10-28 收敛后 core_users 已废弃）
    let user_id = Uuid::new_v4();
    let write_core = async {
        let mut scope = state.db.scope_system().await?;
        sqlx::query(
            r#"
        INSERT INTO iam.users (id, username, email, password_hash, full_name, full_name_en, status, is_superuser, created_at)
        VALUES ($1, $2, $3, $4, $5, $6, 'pending', false, NOW())
        ON CONFLICT (username) DO NOTHING
        "#,
        )
        .bind(user_id)
        .bind(username)
        .bind(email)
        .bind(&password_hash)
        .bind(&full_name)
        .bind(&full_name_en)
        .execute(&mut scope)
        .await?;
        scope.commit().await?;
        Ok::<(), sqlx::Error>(())
    }
    .await;
    match write_core {
        Ok(_) => {
            tracing::info!("用户注册成功: {}", username);
            Json(serde_json::json!({
                "success": true,
                "message": "注册成功，待管理员审核激活并分配角色后可登录",
                "data": {
                    "user_id": user_id.to_string(),
                    "username": username,
                    "email": email,
                    "status": "pending"
                },
                "code": 0
            }))
            .into_response()
        }
        Err(e) => {
            tracing::error!("创建用户失败: {}", e);
            err_json(500, "注册失败")
        }
    }
}

/// refresh 换发的账号可用性判定：未软删且 `status = 'active'`。
///
/// 与登录查询（`u.status = 'active' AND u.deleted_at IS NULL`）保持同一口径，
/// 避免软删用户仍持有未过期、未吊销的 refresh token 时继续换新 access token。
/// 抽成纯函数以便在无数据库的 lib 单测中覆盖软删/禁用组合。
fn refresh_user_is_allowed(
    status_active: bool,
    deleted_at: Option<chrono::DateTime<chrono::Utc>>,
) -> bool {
    status_active && deleted_at.is_none()
}

#[allow(
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss
)]
#[utoipa::path(
    post,
    security(("BearerAuth" = [])),
    path = "/iam/auth/refresh",
    tag = "Core-IAM",
    responses((status = 200, description = "OK"), (status = 500, description = "服务内部错误")),
)]
pub async fn refresh_token(
    State(state): State<crate::AppState>,
    headers: HeaderMap,
    body: axum::body::Bytes,
) -> impl IntoResponse {
    // #18：HttpOnly Cookie 优先，body 降级（双轨兼容）；允许无 body / 无 Content-Type（见 optional_json_payload）
    let payload = match optional_json_payload(&body) {
        Ok(p) => p,
        Err(_) => {
            return (
                axum::http::StatusCode::BAD_REQUEST,
                Json(topems_shared_core::response::error_value(
                    400,
                    "请求体不是合法的 JSON",
                )),
            )
                .into_response();
        }
    };
    let refresh_token = extract_refresh_token(&headers, &payload).unwrap_or_default();

    tracing::info!("IAM auth refresh_token called");

    if refresh_token.is_empty() {
        return (
            axum::http::StatusCode::BAD_REQUEST,
            Json(topems_shared_core::response::error_value(
                400,
                "refresh_token 不能为空",
            )),
        )
            .into_response();
    }

    let refresh_token_hash = hash_token(&refresh_token);

    // RLS FORCE：refresh 请求无 JWT，中间件不设置连接上下文；此处以系统级上下文
    // （nil 租户 + rls_system='on'）校验 token 归属，后续写路径再落真实租户上下文。
    let row = {
        let mut scope = match state.db.scope_read_system().await {
            Ok(scope) => scope,
            Err(e) => {
                tracing::error!("开启事务失败: {}", e);
                return (
                    axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                    Json(topems_shared_core::response::error_value(
                        500,
                        "内部服务器错误",
                    )),
                )
                    .into_response();
            }
        };
        let r = sqlx::query(
            "SELECT rt.user_id, u.username, u.is_superuser, u.email,
               (u.status = 'active') AS is_active,
               u.deleted_at AS deleted_at,
               COALESCE(u.must_change_password, false) AS must_change_password,
               COALESCE((SELECT ARRAY_AGG(DISTINCT r.name) FROM public.core_user_roles ur
                         JOIN public.core_roles r ON r.id = ur.role_id WHERE ur.user_id = u.id), '{}') AS roles,
               COALESCE((SELECT ARRAY_AGG(DISTINCT p.code) FROM public.core_permissions p
                         WHERE p.id = ANY (SELECT rp.permission_id FROM public.core_role_permissions rp
                                           JOIN public.core_user_roles ur ON ur.role_id = rp.role_id
                                           WHERE ur.user_id = u.id)), '{}') AS permissions,
               rt.id as refresh_token_id, rt.session_id as refresh_session_id
             FROM public.core_refresh_tokens rt
             JOIN iam.users u ON rt.user_id = u.id
             WHERE rt.token_hash = $1 AND rt.expires_at > NOW() AND rt.revoked_at IS NULL",
        )
        .bind(&refresh_token_hash)
        .fetch_optional(&mut scope)
        .await;
        match scope.commit().await {
            Ok(()) => r,
            Err(e) => {
                tracing::error!("提交租户上下文事务失败: {}", e);
                Err(e)
            }
        }
    };

    let row = match row {
        Ok(Some(r)) => r,
        Ok(None) => {
            tracing::warn!("Refresh token 无效或已过期或已吊销");
            return (
                axum::http::StatusCode::UNAUTHORIZED,
                Json(topems_shared_core::response::error_value(
                    401,
                    "Refresh token 无效或已过期",
                )),
            )
                .into_response();
        }
        Err(e) => {
            tracing::error!("查询 refresh token 失败: {}", e);
            return (
                axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                Json(topems_shared_core::response::error_value(
                    500,
                    "内部服务器错误",
                )),
            )
                .into_response();
        }
    };

    let user_id: Uuid = row.get("user_id");
    let username: String = row.get("username");
    let is_superuser: bool = row.get("is_superuser");
    let email: String = row.get("email");
    let is_active: bool = row.get("is_active");
    let deleted_at: Option<chrono::DateTime<chrono::Utc>> = row.get("deleted_at");
    let must_change_password: bool = row.get("must_change_password");

    if !refresh_user_is_allowed(is_active, deleted_at) {
        let message = if deleted_at.is_some() {
            "用户账号已被注销"
        } else {
            "用户账号已被禁用"
        };
        tracing::warn!(
            user_id = %user_id,
            status_active = is_active,
            deleted = deleted_at.is_some(),
            "refresh 被拒：账号不可用"
        );
        return (
            axum::http::StatusCode::UNAUTHORIZED,
            Json(topems_shared_core::response::error_value(401, message)),
        )
            .into_response();
    }

    // 生成新的 access_token
    let jwt_expire_minutes = state.auth_state.token_expiry_hours * 60;
    let now = chrono::Utc::now();
    let exp = usize::try_from((now + chrono::Duration::minutes(jwt_expire_minutes)).timestamp())
        .unwrap_or(0);

    let user_roles: Vec<String> = row
        .try_get::<Option<Vec<String>>, _>("roles")
        .unwrap_or_default()
        .unwrap_or_default();
    let user_permissions: Vec<String> = if is_superuser {
        vec!["*".to_string()]
    } else {
        row.try_get::<Option<Vec<String>>, _>("permissions")
            .unwrap_or_default()
            .unwrap_or_default()
    };

    // 查询用户所属租户；查询失败不回落默认租户（宁可 5xx），普通账号无 membership 直接拒绝
    let tenant_id = match resolve_login_tenant(&state.db, user_id, "refresh", is_superuser).await {
        Ok(t) => Some(t),
        // 登录后被移出租户 / 成员关系被停用：本次刷新直接拒绝。
        //
        // 口径说明（与实现一致，不要再宣称「令牌一并失效」）：这里**不**主动吊销 refresh
        // token、也不下发清 cookie 的 Set-Cookie，令牌按自身 `expires_at` 自然过期。
        // 因此前端每次刷新都会拿同一 cookie 再吃一次 403，收到 403 后应由前端清本地态并
        // 引导重新登录；需要「服务端强制吊销」时再补 `revoked_reason='no_membership'` 的写路径。
        Err(LoginTenantError::NoMembership) => {
            return (
                axum::http::StatusCode::FORBIDDEN,
                Json(topems_shared_core::response::error_value(
                    403,
                    "账号已不在任何有效租户内（成员关系被移除或停用），请重新登录",
                )),
            )
                .into_response();
        }
        Err(LoginTenantError::Lookup(_)) => {
            return (
                axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                Json(topems_shared_core::response::error_value(
                    500,
                    "内部服务器错误",
                )),
            )
                .into_response();
        }
    };

    // 会话/刷新令牌写入需绑定租户（RLS FORCE），提前解析为 Uuid 供 INSERT 使用
    let tenant_uuid = tenant_id.as_deref().and_then(|s| Uuid::parse_str(s).ok());
    let tenant_ctx = tenant_id.clone();

    let claims = Claims {
        sub: user_id.to_string(),
        username: username.clone(),
        role: if is_superuser {
            "admin".to_string()
        } else {
            "user".to_string()
        },
        roles: user_roles,
        permissions: user_permissions,
        is_superuser,
        exp,
        iat: usize::try_from(now.timestamp()).unwrap_or(0),
        email: Some(email),
        department: None,
        tenant_id,
        department_id: None,
        position_id: None,
        position_code: None,
        must_change_password,
    };

    // P0：刷新换发同样使用紧凑编码，避免权限码重新膨胀进 token。
    let access_token = match claims.encode_compact(&state.auth_state.jwt_secret) {
        Ok(token) => token,
        Err(e) => {
            tracing::error!("JWT 编码失败: {:?}", e);
            return (
                axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                Json(topems_shared_core::response::error_value(
                    500,
                    "Token 生成失败",
                )),
            )
                .into_response();
        }
    };

    let access_token_hash = hash_token(&access_token);
    let new_refresh_token = generate_refresh_token();
    let new_refresh_token_hash = hash_token(&new_refresh_token);

    let access_expires_at =
        chrono::Utc::now() + chrono::Duration::hours(state.auth_state.token_expiry_hours);
    let refresh_expires_at =
        chrono::Utc::now() + chrono::Duration::hours(state.auth_state.token_expiry_hours * 7);

    let old_refresh_token_id: Uuid = row.get("refresh_token_id");

    // tenant-system: refresh 在换发令牌前解析租户；本事务内 set_config('app.tenant_id' / app.rls_system) 显式设 GUC，吊销旧刷新令牌与写新令牌同事务
    let tx_result = state.pool.begin().await;
    let mut tx = match tx_result {
        Ok(tx) => tx,
        Err(e) => {
            tracing::error!("开启事务失败: {}", e);
            return (
                axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                Json(topems_shared_core::response::error_value(
                    500,
                    "内部服务器错误",
                )),
            )
                .into_response();
        }
    };

    // RLS FORCE：revoke/INSERT 需真实租户上下文，并显式打开系统通道
    // （refresh 已从 core_tenant_users 解析出 tenant_id）
    if let Err(e) = sqlx::query(
        "SELECT set_config('app.tenant_id', $1, true), \
                set_config('app.rls_system', 'on', true)",
    )
    .bind(&tenant_ctx)
    .execute(&mut *tx)
    .await
    {
        tracing::error!("设置租户上下文失败: {}", e);
        let _ = tx.rollback().await;
        return (
            axum::http::StatusCode::INTERNAL_SERVER_ERROR,
            Json(topems_shared_core::response::error_value(
                500,
                "内部服务器错误",
            )),
        )
            .into_response();
    }

    let revoke_result = sqlx::query(
        "UPDATE public.core_refresh_tokens
         SET revoked_at = NOW(), revoked_reason = 'rotated'
         WHERE id = $1 AND revoked_at IS NULL",
    )
    .bind(old_refresh_token_id)
    .execute(&mut *tx)
    .await;

    if let Err(e) = revoke_result {
        tracing::error!("吊销旧 refresh token 失败: {}", e);
        let _ = tx.rollback().await;
        return (
            axum::http::StatusCode::INTERNAL_SERVER_ERROR,
            Json(topems_shared_core::response::error_value(
                500,
                "内部服务器错误",
            )),
        )
            .into_response();
    }

    // 续期沿用原会话（session_id 不为空时）；空值（历史 token）则新建会话行
    let refresh_session_id: Option<Uuid> = row.get("refresh_session_id");
    let session_id_res: Result<Uuid, sqlx::Error> = match refresh_session_id {
        Some(sid) => sqlx::query(
            "UPDATE public.core_sessions
                 SET token_hash = $2, expires_at = $3, last_active_at = NOW()
                 WHERE id = $1 AND user_id = $4 AND deleted_at IS NULL",
        )
        .bind(sid)
        .bind(&access_token_hash)
        .bind(access_expires_at)
        .bind(user_id)
        .execute(&mut *tx)
        .await
        .map(|_| sid),
        None => {
            sqlx::query_scalar(
                "INSERT INTO public.core_sessions (user_id, tenant_id, token_hash, expires_at)
             VALUES ($1, $2, $3, $4) RETURNING id",
            )
            .bind(user_id)
            .bind(tenant_uuid)
            .bind(&access_token_hash)
            .bind(access_expires_at)
            .fetch_one(&mut *tx)
            .await
        }
    };
    let session_id: Uuid = match session_id_res {
        Ok(sid) => sid,
        Err(e) => {
            tracing::error!("维护会话行失败: {}", e);
            let _ = tx.rollback().await;
            return (
                axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                Json(topems_shared_core::response::error_value(
                    500,
                    "维护会话失败",
                )),
            )
                .into_response();
        }
    };

    let insert_result = sqlx::query(
        "INSERT INTO public.core_refresh_tokens (user_id, tenant_id, token_hash, expires_at, session_id)
         VALUES ($1, $2, $3, $4, $5)",
    )
    .bind(user_id)
    .bind(tenant_uuid)
    .bind(&new_refresh_token_hash)
    .bind(refresh_expires_at)
    .bind(session_id)
    .execute(&mut *tx)
    .await;

    if let Err(e) = insert_result {
        tracing::error!("插入新 refresh token 失败: {}", e);
        let _ = tx.rollback().await;
        return (
            axum::http::StatusCode::INTERNAL_SERVER_ERROR,
            Json(topems_shared_core::response::error_value(
                500,
                "内部服务器错误",
            )),
        )
            .into_response();
    }

    match tx.commit().await {
        Ok(_) => {
            tracing::debug!("Token 刷新成功，已旋转 refresh_token");
        }
        Err(e) => {
            tracing::error!("提交事务失败: {}", e);
            return (
                axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                Json(topems_shared_core::response::error_value(
                    500,
                    "内部服务器错误",
                )),
            )
                .into_response();
        }
    }

    // #18：刷新成功同步轮换 HttpOnly Cookie（双轨：body 仍返回新 refresh_token 供降级端使用）
    let mut refresh_headers = HeaderMap::new();
    if let Ok(cookie_value) =
        build_refresh_token_cookie(&new_refresh_token, None).parse::<axum::http::HeaderValue>()
    {
        refresh_headers.insert(axum::http::header::SET_COOKIE, cookie_value);
    }

    (
        refresh_headers,
        Json(serde_json::json!({
            "success": true,
            "message": "Token刷新成功",
            "data": {
                "access_token": access_token,
                "refresh_token": new_refresh_token,
                "expires_in": jwt_expire_minutes * 60,
                "refresh_expires_in": state.auth_state.token_expiry_hours * 7 * 3600,
                "username": username,
                "is_superuser": is_superuser
            },
            "code": 0
        })),
    )
        .into_response()
        .into_response()
}

/// 用户登出接口
/// 通过请求体中的 refresh_token 哈希查找 user_id 并吊销所有会话/刷新令牌。
/// 该接口不需要 access_token（access_token 可能已过期，但用户仍希望吊销 refresh token）。
#[utoipa::path(
    post,
    security(("BearerAuth" = [])),
    path = "/iam/auth/logout",
    tag = "Core-IAM",
    responses((status = 200, description = "OK"), (status = 500, description = "服务内部错误")),
)]
pub async fn logout(
    State(state): State<crate::AppState>,
    headers: HeaderMap,
    body: axum::body::Bytes,
) -> impl IntoResponse {
    // #18：HttpOnly Cookie 优先，body 降级（双轨兼容）；允许无 body / 无 Content-Type（见 optional_json_payload）
    let payload = match optional_json_payload(&body) {
        Ok(p) => p,
        Err(_) => {
            return (
                axum::http::StatusCode::BAD_REQUEST,
                Json(topems_shared_core::response::error_value(
                    400,
                    "请求体不是合法的 JSON",
                )),
            )
                .into_response();
        }
    };
    let refresh_token = extract_refresh_token(&headers, &payload).unwrap_or_default();

    let refresh_token = match refresh_token.as_str() {
        t if !t.is_empty() => t.to_string(),
        _ => {
            return (
                axum::http::StatusCode::BAD_REQUEST,
                Json(topems_shared_core::response::error_value(
                    400,
                    "缺少 refresh_token",
                )),
            )
                .into_response();
        }
    };

    // 通过 refresh_token 哈希查找 user_id
    use sha2::{Digest, Sha256};
    let mut hasher = Sha256::new();
    hasher.update(refresh_token.as_bytes());
    let token_hash = hex::encode(hasher.finalize());

    // RLS FORCE：logout 请求无 JWT，中间件不设置连接上下文；以系统级上下文
    // （nil 租户 + rls_system='on'）校验 token 归属，后续删除/吊销落真实租户上下文。
    let user_id: Result<Option<Uuid>, sqlx::Error> = {
        let mut scope = match state.db.scope_read_system().await {
            Ok(scope) => scope,
            Err(e) => {
                tracing::error!("开启事务失败: {}", e);
                return (
                    axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                    Json(topems_shared_core::response::error_value(500, "登出失败")),
                )
                    .into_response();
            }
        };
        let r = sqlx::query_scalar(
            "SELECT user_id FROM public.core_refresh_tokens WHERE token_hash = $1 AND revoked_at IS NULL",
        )
        .bind(&token_hash)
        .fetch_optional(&mut scope)
        .await;
        match scope.commit().await {
            Ok(()) => r,
            Err(e) => {
                tracing::error!("提交租户上下文事务失败: {}", e);
                Err(e)
            }
        }
    };

    let user_id = match user_id {
        Ok(uid) => uid,
        Err(e) => {
            tracing::error!("查询 refresh_token 失败: {}", e);
            return (
                axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                Json(topems_shared_core::response::error_value(500, "登出失败")),
            )
                .into_response();
        }
    };

    let user_id = match user_id {
        Some(uid) => uid,
        None => {
            // token 已不存在或已吊销，视为登出成功（幂等）——清 HttpOnly Cookie
            let mut headers = HeaderMap::new();
            if let Ok(cookie_value) =
                build_refresh_token_cookie("", Some(0)).parse::<axum::http::HeaderValue>()
            {
                headers.insert(axum::http::header::SET_COOKIE, cookie_value);
            }
            return (
                headers,
                Json(serde_json::json!({
                    "success": true,
                    "message": "登出成功",
                    "data": null,
                    "code": 0
                }))
                .into_response(),
            )
                .into_response();
        }
    };

    tracing::info!("IAM auth logout called for user_id: {}", user_id);

    // 删除/吊销需租户上下文（logout 无 JWT，按 core_tenant_users 解析租户）。
    // 与 login/refresh 不同：登出必须永远成功，不能因为成员关系缺失把人卡在会话里，
    // 所以这里对「无 active membership」仍回落默认租户（下面两条 SQL 均以 user_id 定位，
    // 且本事务显式开 app.rls_system='on'，租户值只用于满足策略 GUC）。
    let tenant_id = match resolve_membership_tenant(&state.db, user_id).await {
        Ok(Some(t)) => Some(t.to_string()),
        Ok(None) => {
            membership_fallback_metric()
                .with_label_values(&["logout"])
                .inc();
            tracing::warn!(
                user_id = %user_id,
                default_tenant = DEFAULT_TENANT_ID,
                "logout: 账号无 active membership，回落默认租户（仅用于清会话）"
            );
            Some(DEFAULT_TENANT_ID.to_string())
        }
        Err(e) => {
            tracing::error!("logout: 查询用户 membership 失败: {}", e);
            return (
                axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                Json(topems_shared_core::response::error_value(500, "登出失败")),
            )
                .into_response();
        }
    };

    // 删除用户会话和刷新令牌
    // tenant-system: logout 无 JWT，先按 core_tenant_users 解析租户；本事务内 set_config('app.tenant_id' / app.rls_system) 显式设 GUC，删会话+吊销刷新令牌同事务
    let mut tx = match state.pool.begin().await {
        Ok(tx) => tx,
        Err(e) => {
            tracing::error!("开启事务失败: {}", e);
            return (
                axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                Json(topems_shared_core::response::error_value(500, "登出失败")),
            )
                .into_response();
        }
    };

    // 删除/吊销需真实租户上下文 + 系统通道开关
    if let Err(e) = sqlx::query(
        "SELECT set_config('app.tenant_id', $1, true), \
                set_config('app.rls_system', 'on', true)",
    )
    .bind(&tenant_id)
    .execute(&mut *tx)
    .await
    {
        tracing::error!("设置租户上下文失败: {}", e);
        let _ = tx.rollback().await;
        return (
            axum::http::StatusCode::INTERNAL_SERVER_ERROR,
            Json(topems_shared_core::response::error_value(500, "登出失败")),
        )
            .into_response();
    }

    let delete_sessions = sqlx::query("DELETE FROM public.core_sessions WHERE user_id = $1")
        .bind(user_id)
        .execute(&mut *tx)
        .await;

    if let Err(e) = delete_sessions {
        tracing::error!("删除会话失败: {}", e);
        let _ = tx.rollback().await;
        return (
            axum::http::StatusCode::INTERNAL_SERVER_ERROR,
            Json(topems_shared_core::response::error_value(500, "登出失败")),
        )
            .into_response();
    }

    let revoke_refresh = sqlx::query(
        "UPDATE public.core_refresh_tokens SET revoked_at = NOW(), revoked_reason = 'logout'
         WHERE user_id = $1 AND revoked_at IS NULL",
    )
    .bind(user_id)
    .execute(&mut *tx)
    .await;

    if let Err(e) = revoke_refresh {
        tracing::error!("吊销 refresh token 失败: {}", e);
        let _ = tx.rollback().await;
        return (
            axum::http::StatusCode::INTERNAL_SERVER_ERROR,
            Json(topems_shared_core::response::error_value(500, "登出失败")),
        )
            .into_response();
    }

    match tx.commit().await {
        Ok(_) => {
            tracing::info!("Logout successful for user_id: {}", user_id);
            // #18：登出后清 HttpOnly Cookie
            let mut headers = HeaderMap::new();
            if let Ok(cookie_value) =
                build_refresh_token_cookie("", Some(0)).parse::<axum::http::HeaderValue>()
            {
                headers.insert(axum::http::header::SET_COOKIE, cookie_value);
            }
            (
                headers,
                Json(serde_json::json!({
                    "success": true,
                    "message": "登出成功",
                    "data": null,
                    "code": 0
                })),
            )
                .into_response()
        }
        Err(e) => {
            tracing::error!("Logout commit failed: {}", e);
            err_json(500, "登出失败")
        }
    }
}

/// 发送密码重置邮件
#[utoipa::path(
    post,
    security(("BearerAuth" = [])),
    request_body(content = Object, description = "任意 JSON 请求体"),
    path = "/iam/auth/forgot-password",
    tag = "Core-IAM",
    responses(
        (status = 200, description = "已受理（防枚举，不暴露邮箱是否存在）"),
        (status = 400, description = "邮箱不能为空"),
        (status = 500, description = "服务内部错误"),
        (status = 503, description = "系统无管理员，无法受理密码重置"),
    ),
)]
pub async fn forgot_password(
    State(state): State<crate::AppState>,
    Json(payload): Json<serde_json::Value>,
) -> Response {
    let email = payload.get("email").and_then(|v| v.as_str()).unwrap_or("");

    tracing::info!("IAM auth forgot_password called for email: {}", email);

    if email.is_empty() {
        return err_json(400, "邮箱不能为空");
    }

    // 邮件通道在 prod 不可用（SMTP 出站连接超时），改为站内通知管理员人工处置。
    // 先确认存在可受理的管理员；该检查与邮箱是否注册无关，不会泄露账号是否存在。
    // 找回密码无 Claims：系统通道读受理人
    let admin_count: Result<i64, sqlx::Error> = async {
        let mut scope = state.db.scope_read_system().await?;
        let count = sqlx::query_scalar::<_, i64>(
            r#"
        SELECT COUNT(*) FROM iam.users u
        WHERE u.status = 'active' AND u.deleted_at IS NULL
          AND (u.is_superuser OR EXISTS (
                SELECT 1 FROM public.core_user_roles ur
                  JOIN public.core_roles r ON r.id = ur.role_id
                 WHERE ur.user_id = u.id
                   AND r.name IN ('admin', 'tenant_admin')
                   AND r.deleted_at IS NULL))
        "#,
        )
        .fetch_one(&mut scope)
        .await?;
        scope.commit().await?;
        Ok(count)
    }
    .await;
    let admin_count = match admin_count {
        Ok(c) => c,
        Err(e) => {
            tracing::error!("查询密码重置受理人失败: {}", e);
            return err_json(500, "内部服务器错误");
        }
    };

    if admin_count == 0 {
        tracing::error!("密码重置请求无法受理：系统未配置管理员");
        return err_json(503, "系统未配置密码重置受理人，请联系系统管理员");
    }

    // 查找用户（系统通道读）
    let user_lookup: Result<Option<UserRow>, sqlx::Error> = async {
        let mut scope = state.db.scope_read_system().await?;
        let row = sqlx::query_as::<_, UserRow>(
            r#"
        SELECT u.id, u.username, u.email, u.password_hash, u.full_name,
          (u.status = 'active') AS is_active, u.is_superuser,
          COALESCE((SELECT ARRAY_AGG(DISTINCT r.name) FROM public.core_user_roles ur
                    JOIN public.core_roles r ON r.id = ur.role_id WHERE ur.user_id = u.id), '{}') AS roles,
          COALESCE((SELECT ARRAY_AGG(DISTINCT p.code) FROM public.core_permissions p
                    WHERE p.id = ANY (SELECT rp.permission_id FROM public.core_role_permissions rp
                                      JOIN public.core_user_roles ur ON ur.role_id = rp.role_id
                                      WHERE ur.user_id = u.id)), '{}') AS permissions,
          u.created_at AS created_at,
          COALESCE(u.must_change_password, false) AS must_change_password
        FROM iam.users u
        WHERE u.email = $1 AND u.status = 'active' AND u.deleted_at IS NULL
        "#,
        )
        .bind(email)
        .fetch_optional(&mut scope)
        .await?;
        scope.commit().await?;
        Ok(row)
    }
    .await;
    let user = match user_lookup {
        Ok(Some(u)) => u,
        Ok(None) => {
            // 出于安全考虑，即使邮箱不存在也返回成功消息
            tracing::warn!("Password reset requested for non-existent email: {}", email);
            return Json(serde_json::json!({
                "success": true,
                "message": PASSWORD_RESET_ACK,
                "data": null,
                "code": 0
            }))
            .into_response();
        }
        Err(e) => {
            tracing::error!("查询用户失败: {}", e);
            return err_json(500, "内部服务器错误");
        }
    };

    // 生成密码重置令牌（有效期1小时）
    let reset_token = generate_refresh_token();
    let expires_at = chrono::Utc::now() + chrono::Duration::hours(1);

    // 保存重置令牌到数据库（系统通道写）
    let save_reset: Result<(), sqlx::Error> = async {
        let mut scope = state.db.scope_system().await?;
        sqlx::query(
            "INSERT INTO unified_core.password_resets (user_id, token, expires_at) VALUES ($1, $2, $3) ON CONFLICT (user_id) DO UPDATE SET token = $2, expires_at = $3",
        )
        .bind(user.id)
        .bind(&reset_token)
        .bind(expires_at)
        .execute(&mut scope)
        .await?;
        scope.commit().await?;
        Ok(())
    }
    .await;
    match save_reset {
        Ok(_) => tracing::debug!("Password reset token saved for user: {}", user.username),
        Err(e) => {
            tracing::error!("Failed to save password reset token: {}", e);
            return err_json(500, "内部服务器错误");
        }
    }

    // 通知所有管理员人工处置（含重置令牌，便于在忘记密码页直接完成重置）。
    let notification_content = format!(
        "用户 {}（{}）请求重置密码。\n重置令牌：{}\n有效期 1 小时。可在忘记密码页使用该令牌完成重置，或在用户管理中直接重置。",
        user.username, email, reset_token
    );
    let notify_admins: Result<u64, sqlx::Error> = async {
        let mut scope = state.db.scope_system().await?;
        let result = sqlx::query(
            r#"
        INSERT INTO public.core_notifications (id, user_id, title, content, notification_type, priority, data, created_at)
        SELECT gen_random_uuid(), u.id, $1, $2, 'system', 2,
               jsonb_build_object('source', 'password_reset', 'requested_email', $3::text, 'requested_user_id', $4::text),
               NOW()
        FROM iam.users u
        WHERE u.status = 'active' AND u.deleted_at IS NULL
          AND (u.is_superuser OR EXISTS (
            SELECT 1 FROM public.core_user_roles ur
            JOIN public.core_roles r ON r.id = ur.role_id
            WHERE ur.user_id = u.id AND r.name = 'admin'
          ))
        "#,
        )
        .bind("密码重置申请")
        .bind(&notification_content)
        .bind(email)
        .bind(user.id.to_string())
        .execute(&mut scope)
        .await?;
        scope.commit().await?;
        Ok(result.rows_affected())
    }
    .await;
    match notify_admins {
        Ok(rows_affected) => tracing::info!(
            "Password reset request for {} notified {} admin(s)",
            email,
            rows_affected
        ),
        Err(e) => {
            tracing::error!("Failed to notify admins for password reset: {}", e);
            return err_json(500, "内部服务器错误");
        }
    }

    Json(serde_json::json!({
        "success": true,
        "message": PASSWORD_RESET_ACK,
        "data": null,
        "code": 0
    }))
    .into_response()
}

/// 重置密码
#[utoipa::path(
    post,
    security(("BearerAuth" = [])),
    request_body(content = Object, description = "任意 JSON 请求体"),
    path = "/api/core/iam/auth/reset-password",
    tag = "Core",
    responses(
        (status = 200, description = "重置成功"),
        (status = 400, description = "参数错误或令牌无效/过期"),
        (status = 500, description = "服务内部错误"),
    ),
)]
pub async fn reset_password(
    State(state): State<crate::AppState>,
    Json(payload): Json<serde_json::Value>,
) -> Response {
    let reset_token = payload
        .get("reset_token")
        .and_then(|v| v.as_str())
        .unwrap_or("");
    let new_password = payload
        .get("new_password")
        .and_then(|v| v.as_str())
        .unwrap_or("");

    tracing::info!("IAM auth reset_password called");

    if reset_token.is_empty() || new_password.is_empty() {
        return err_json(400, "重置令牌和新密码不能为空");
    }

    // 验证密码强度：与创建用户/改密/admin 工具同一实现
    if let Err(message) = validate_password_strength(new_password) {
        return err_json(400, &message);
    }

    // 查询重置令牌（无 Claims：系统通道读）
    let token_lookup: Result<Option<sqlx::postgres::PgRow>, sqlx::Error> = async {
        let mut scope = state.db.scope_read_system().await?;
        let row = sqlx::query(
            "SELECT user_id FROM unified_core.password_resets WHERE token = $1 AND expires_at > NOW()",
        )
        .bind(reset_token)
        .fetch_optional(&mut scope)
        .await?;
        scope.commit().await?;
        Ok(row)
    }
    .await;
    let row = match token_lookup {
        Ok(Some(r)) => r,
        Ok(None) => {
            tracing::warn!("Invalid or expired password reset token");
            return err_json(400, "重置令牌无效或已过期");
        }
        Err(e) => {
            tracing::error!("查询重置令牌失败: {}", e);
            return err_json(500, "内部服务器错误");
        }
    };

    let user_id: Uuid = row.get("user_id");

    // 哈希新密码
    let password_hash = match bcrypt::hash(new_password, bcrypt::DEFAULT_COST) {
        Ok(h) => h,
        Err(e) => {
            tracing::error!("密码哈希失败: {}", e);
            return err_json(500, "内部服务器错误");
        }
    };

    // 更新用户密码（重置密码无 Claims：整段走系统通道写）
    let mut scope = match state.db.scope_system().await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("Failed to start transaction: {}", e);
            return err_json(500, "内部服务器错误");
        }
    };

    // 更新密码
    match sqlx::query("UPDATE iam.users SET password_hash = $1, updated_at = NOW() WHERE id = $2")
        .bind(&password_hash)
        .bind(user_id)
        .execute(&mut scope)
        .await
    {
        Ok(_) => {}
        Err(e) => {
            tracing::error!("Failed to update password: {}", e);
            let _ = scope.rollback().await;
            return err_json(500, "密码更新失败");
        }
    }

    // 删除重置令牌（使用后立即失效）
    match sqlx::query("DELETE FROM unified_core.password_resets WHERE token = $1")
        .bind(reset_token)
        .execute(&mut scope)
        .await
    {
        Ok(_) => {}
        Err(e) => {
            tracing::error!("Failed to delete password reset token: {}", e);
            let _ = scope.rollback().await;
            return err_json(500, "内部服务器错误");
        }
    }

    // 使所有现有会话失效
    match sqlx::query("DELETE FROM public.core_sessions WHERE user_id = $1")
        .bind(user_id)
        .execute(&mut scope)
        .await
    {
        Ok(_) => {}
        Err(e) => {
            tracing::warn!("Failed to invalidate sessions: {}", e);
        }
    }

    if scope.commit().await.is_err() {
        tracing::error!("Failed to commit transaction");
        return err_json(500, "内部服务器错误");
    }

    tracing::info!("Password reset successful for user_id: {}", user_id);

    Json(serde_json::json!({
        "success": true,
        "message": "密码重置成功，请使用新密码登录",
        "data": null,
        "code": 0
    }))
    .into_response()
}

#[utoipa::path(
    delete,
    security(("BearerAuth" = [])),
    description = "路由已挂载、handler 暂无注解；T215 契约补登记占位，签名以线上为准。",
    path = "/api/core/iam/auth/verify",
    tag = "OpenAPI-Backfill",
    responses((status = 200, description = "OK"))
)]
pub async fn verify_token_delete(Extension(claims): Extension<Claims>) -> Response {
    verify_token(Extension(claims)).await
}
#[utoipa::path(
    get,
    security(("BearerAuth" = [])),
    description = "路由已挂载、handler 暂无注解；T215 契约补登记占位，签名以线上为准。",
    path = "/api/core/iam/auth/verify",
    tag = "OpenAPI-Backfill",
    responses((status = 200, description = "OK"))
)]
pub async fn verify_token_get(Extension(claims): Extension<Claims>) -> Response {
    verify_token(Extension(claims)).await
}
#[utoipa::path(
    patch,
    security(("BearerAuth" = [])),
    description = "路由已挂载、handler 暂无注解；T215 契约补登记占位，签名以线上为准。",
    path = "/api/core/iam/auth/verify",
    tag = "OpenAPI-Backfill",
    responses((status = 200, description = "OK"))
)]
pub async fn verify_token_patch(Extension(claims): Extension<Claims>) -> Response {
    verify_token(Extension(claims)).await
}
#[utoipa::path(
    post,
    security(("BearerAuth" = [])),
    description = "路由已挂载、handler 暂无注解；T215 契约补登记占位，签名以线上为准。",
    path = "/api/core/iam/auth/verify",
    tag = "OpenAPI-Backfill",
    responses((status = 200, description = "OK"))
)]
pub async fn verify_token_post(Extension(claims): Extension<Claims>) -> Response {
    verify_token(Extension(claims)).await
}
#[utoipa::path(
    put,
    security(("BearerAuth" = [])),
    description = "路由已挂载、handler 暂无注解；T215 契约补登记占位，签名以线上为准。",
    path = "/api/core/iam/auth/verify",
    tag = "OpenAPI-Backfill",
    responses((status = 200, description = "OK"))
)]
pub async fn verify_token_put(Extension(claims): Extension<Claims>) -> Response {
    verify_token(Extension(claims)).await
}

/// JWT 校验端点（供 API 网关 Traefik jwt-auth forwardAuth 调用）。
/// auth_middleware 已拦截缺失/无效 token（401）；此处仅对有效 token 返回 200，
/// 并回写 X-Auth-* 透传头，供网关注入下游请求。
pub async fn verify_token(Extension(claims): Extension<Claims>) -> Response {
    let mut headers = HeaderMap::new();
    if let Ok(v) = claims.sub.parse() {
        headers.insert("X-Auth-User-Id", v);
    }
    if let Ok(v) = claims.username.parse() {
        headers.insert("X-Auth-Username", v);
    }
    if let Ok(v) = claims.roles.join(",").parse() {
        headers.insert("X-Auth-Roles", v);
    }
    if let Ok(v) = claims.tenant_id.clone().unwrap_or_default().parse() {
        headers.insert("X-Auth-Tenant", v);
    }
    if let Ok(v) = claims.permissions.join(",").parse() {
        headers.insert("X-Auth-Permissions", v);
    }
    if let Ok(v) = claims.exp.to_string().parse() {
        headers.insert("X-Auth-Token-Exp", v);
    }
    (
        headers,
        Json(serde_json::json!({
            "code": 200,
            "success": true,
            "data": { "sub": claims.sub, "username": claims.username },
            "message": "token 有效"
        })),
    )
        .into_response()
}

// ============================================================================
// 会话管理 / 安全设置（前端契约 /iam/auth/sessions、/password-policy、/security-settings）
// ============================================================================

#[derive(Serialize)]
struct SessionInfo {
    id: Uuid,
    ip_address: Option<String>,
    user_agent: Option<String>,
    device_info: Option<serde_json::Value>,
    created_at: chrono::DateTime<chrono::Utc>,
    last_active_at: chrono::DateTime<chrono::Utc>,
    expires_at: chrono::DateTime<chrono::Utc>,
    is_current: bool,
}

/// GET /iam/auth/sessions —— 当前用户活动会话列表
#[utoipa::path(
    get,
    security(("BearerAuth" = [])),
    path = "/iam/auth/sessions",
    tag = "Auto-Backfill",
    responses(
        (status = 200, description = "当前用户的有效会话列表"),
        (status = 400, description = "令牌无效，无法解析用户"),
        (status = 500, description = "获取会话列表失败"),
    ),
)]
pub async fn list_sessions(
    State(state): State<crate::AppState>,
    Extension(claims): Extension<Claims>,
    headers: HeaderMap,
) -> Response {
    let Ok(user_id) = claims.user_id() else {
        return err_json(400, "无效的用户ID");
    };
    // RLS FORCE：会话行已绑定租户（追补后），读取须带租户上下文；从 JWT claims 取租户，
    // 缺失时 fallback 默认租户（与 login 同口径）
    let tenant_ctx = claims
        .tenant_id
        .clone()
        .unwrap_or_else(|| "00000000-0000-0000-0000-000000000001".to_string());
    let rows = {
        // tenant-system: 会话列表从 JWT claims 取租户（缺省回退默认租户）；本事务内 set_config('app.tenant_id' / app.rls_system) 显式设 GUC，只读
        let mut ctx_tx = match state.pool.begin().await {
            Ok(tx) => tx,
            Err(e) => {
                tracing::error!("开启事务失败: {}", e);
                return err_json(500, "获取会话列表失败");
            }
        };
        if let Err(e) = sqlx::query(
            "SELECT set_config('app.tenant_id', $1, true), set_config('app.rls_system', 'on', true)",
        )
        .bind(&tenant_ctx)
        .execute(&mut *ctx_tx)
        .await
        {
            tracing::error!("设置租户上下文失败: {}", e);
            let _ = ctx_tx.rollback().await;
            return err_json(500, "获取会话列表失败");
        }
        let r = sqlx::query_as::<
            _,
            (
                Uuid,
                Option<String>,
                Option<String>,
                Option<serde_json::Value>,
                chrono::DateTime<chrono::Utc>,
                chrono::DateTime<chrono::Utc>,
                chrono::DateTime<chrono::Utc>,
            ),
        >(
            "SELECT id, ip_address::text, user_agent, device_info, created_at, \
                    COALESCE(last_active_at, created_at) AS last_active_at, \
                    COALESCE(expires_at, created_at + interval \'30 days\') AS expires_at \
             FROM public.core_sessions \
             WHERE user_id = $1 AND tenant_id = $2::uuid \
               AND deleted_at IS NULL AND expires_at > now() \
             ORDER BY created_at DESC",
        )
        .bind(user_id)
        .bind(&tenant_ctx)
        .fetch_all(&mut *ctx_tx)
        .await;
        match ctx_tx.commit().await {
            Ok(()) => r,
            Err(e) => {
                tracing::error!("提交租户上下文事务失败: {}", e);
                Err(e)
            }
        }
    };

    // is_current：本次请求 token 的会话行（token_hash 唯一）
    let current_session_id: Option<Uuid> = {
        let token = headers
            .get(axum::http::header::AUTHORIZATION)
            .and_then(|h| h.to_str().ok())
            .map(|h| h.strip_prefix("Bearer ").unwrap_or(h).to_string());
        match token {
            Some(t) => {
                let hash = hash_token(&t);
                // tenant-system: 注销单个会话从 JWT claims 取租户；本事务内 set_config('app.tenant_id' / app.rls_system) 显式设 GUC，删会话+埋点同事务
                let mut tx = match state.pool.begin().await {
                    Ok(tx) => tx,
                    Err(_) => return err_json(500, "获取会话列表失败"),
                };
                if let Err(e) = sqlx::query(
                    "SELECT set_config('app.tenant_id', $1, true), set_config('app.rls_system', 'on', true)",
                )
                .bind(&tenant_ctx)
                .execute(&mut *tx)
                .await
                {
                    tracing::warn!(error = %e, "当前会话探测设置租户上下文失败，is_current 可能不准");
                }
                let r = match sqlx::query_scalar::<_, Uuid>(
                    "SELECT id FROM public.core_sessions \
                     WHERE token_hash = $1 AND tenant_id = $2::uuid AND deleted_at IS NULL",
                )
                .bind(hash)
                .bind(&tenant_ctx)
                .fetch_optional(&mut *tx)
                .await
                {
                    Ok(v) => v,
                    Err(e) => {
                        tracing::warn!(error = %e, "当前会话标记查询失败，is_current 按 false 返回");
                        None
                    }
                };
                let _ = tx.rollback().await;
                r
            }
            None => None,
        }
    };

    match rows {
        Ok(rows) => {
            let data: Vec<SessionInfo> = rows
                .into_iter()
                .map(|(id, ip, ua, dev, created, last, exp)| SessionInfo {
                    is_current: current_session_id == Some(id),
                    id,
                    ip_address: ip,
                    user_agent: ua,
                    device_info: dev,
                    created_at: created,
                    last_active_at: last,
                    expires_at: exp,
                })
                .collect();
            Json(serde_json::json!({
                "code": 200, "success": true, "data": data, "message": "获取会话列表成功"
            }))
            .into_response()
        }
        Err(e) => {
            tracing::error!("获取会话列表失败: {}", e);
            err_json(500, "获取会话列表失败")
        }
    }
}

/// DELETE /iam/auth/sessions/{id} —— 注销指定会话（仅本人）
#[utoipa::path(
    delete,
    security(("BearerAuth" = [])),
    path = "/iam/auth/sessions/{id}",
    tag = "Auto-Backfill",
    params(
        ("id" = String, Path, description = "id"),
    ),
    responses(
        (status = 200, description = "会话已注销"),
        (status = 400, description = "令牌无效，无法解析用户"),
        (status = 404, description = "会话不存在或已注销"),
        (status = 500, description = "注销会话失败"),
    ),
)]
pub async fn delete_session(
    State(state): State<crate::AppState>,
    Extension(claims): Extension<Claims>,
    axum::extract::Path(id): axum::extract::Path<Uuid>,
) -> Response {
    let Ok(user_id) = claims.user_id() else {
        return err_json(400, "无效的用户ID");
    };
    // RLS FORCE：会话行已绑定租户（追补后），写路径须带租户上下文；从 JWT claims 取租户
    let tenant_ctx = claims
        .tenant_id
        .clone()
        .unwrap_or_else(|| "00000000-0000-0000-0000-000000000001".to_string());
    let result = {
        // tenant-system: 吊销全部会话从 JWT claims 取租户；本事务内 set_config('app.tenant_id' / app.rls_system) 显式设 GUC，批量删会话同事务
        let mut ctx_tx = match state.pool.begin().await {
            Ok(tx) => tx,
            Err(e) => {
                tracing::error!("开启事务失败: {}", e);
                return err_json(500, "注销会话失败");
            }
        };
        if let Err(e) = sqlx::query(
            "SELECT set_config('app.tenant_id', $1, true), set_config('app.rls_system', 'on', true)",
        )
        .bind(&tenant_ctx)
        .execute(&mut *ctx_tx)
        .await
        {
            tracing::error!("设置租户上下文失败: {}", e);
            let _ = ctx_tx.rollback().await;
            return err_json(500, "注销会话失败");
        }
        // 先记下该会话的 access token 哈希，便于本进程立即失效缓存
        let token_hash: Option<String> = sqlx::query_scalar(
            "SELECT token_hash FROM public.core_sessions \
             WHERE id = $1 AND user_id = $2 AND tenant_id = $3::uuid AND deleted_at IS NULL",
        )
        .bind(id)
        .bind(user_id)
        .bind(&tenant_ctx)
        .fetch_optional(&mut *ctx_tx)
        .await
        .ok()
        .flatten();

        let r = sqlx::query(
            "UPDATE public.core_sessions SET deleted_at = now() \
             WHERE id = $1 AND user_id = $2 AND tenant_id = $3::uuid AND deleted_at IS NULL",
        )
        .bind(id)
        .bind(user_id)
        .bind(&tenant_ctx)
        .execute(&mut *ctx_tx)
        .await;

        // 级联：该会话签发的 refresh token 一并吊销，避免换发新 access token 复活
        if let Err(e) = sqlx::query(
            "UPDATE public.core_refresh_tokens SET revoked_at = NOW(), revoked_reason = 'session_revoked' \
             WHERE user_id = $1 AND session_id = $2 AND revoked_at IS NULL",
        )
        .bind(user_id)
        .bind(id)
        .execute(&mut *ctx_tx)
        .await
        {
            tracing::error!("级联吊销 refresh token 失败: {}", e);
            let _ = ctx_tx.rollback().await;
            return err_json(500, "注销会话失败");
        }

        if let Some(hash) = token_hash.as_deref() {
            topems_shared_auth::auth::invalidate_session_cache(hash);
        }
        match ctx_tx.commit().await {
            Ok(()) => r,
            Err(e) => {
                tracing::error!("提交租户上下文事务失败: {}", e);
                Err(e)
            }
        }
    };

    match result {
        Ok(res) if res.rows_affected() > 0 => Json(serde_json::json!({
            "code": 200, "success": true, "data": null, "message": "会话已注销"
        }))
        .into_response(),
        Ok(_) => err_json(404, "会话不存在或已注销"),
        Err(e) => {
            tracing::error!("注销会话失败: {}", e);
            err_json(500, "注销会话失败")
        }
    }
}

/// POST /iam/auth/sessions/revoke-all —— 注销除当前会话以外的全部会话
///
/// 前端语义「注销其他设备」：
/// - access token 侧：把其它 `core_sessions` 行软删，鉴权中间件 30s 内即拒绝这些 token；
/// - refresh 侧：按 `session_id` 级联吊销其它会话的 refresh token（含无归属的历史 token），
///   防止对方用 refresh 换发新 token 复活；
/// - 当前会话保留不动，返回实际注销的会话数与 refresh token 数，不虚报。
#[utoipa::path(
    post,
    security(("BearerAuth" = [])),
    path = "/iam/auth/sessions/revoke-all",
    tag = "IAM-Auth",
    responses(
        (status = 200, description = "已注销其他会话，返回实际注销的会话与 refresh token 数"),
        (status = 400, description = "令牌无效，无法解析用户"),
        (status = 401, description = "缺少认证令牌"),
        (status = 500, description = "注销其他会话失败"),
    ),
)]
pub async fn revoke_all_sessions(
    State(state): State<crate::AppState>,
    Extension(claims): Extension<Claims>,
    headers: HeaderMap,
) -> Response {
    let Ok(user_id) = claims.user_id() else {
        return err_json(400, "无效的用户ID");
    };
    let Some(raw_token) = headers
        .get(axum::http::header::AUTHORIZATION)
        .and_then(|h| h.to_str().ok())
        .map(|h| h.strip_prefix("Bearer ").unwrap_or(h).to_string())
    else {
        return err_json(401, "未授权：缺少认证令牌");
    };
    let current_hash = hash_token(&raw_token);
    let tenant_ctx = claims
        .tenant_id
        .clone()
        .unwrap_or_else(|| DEFAULT_TENANT_ID.to_string());

    let result: Result<(Option<Uuid>, u64, u64), sqlx::Error> = async {
        // tenant-system: 同 revoke_all_sessions：本事务内 set_config('app.tenant_id' / app.rls_system) 显式设 GUC 后再写核心会话表
        let mut tx = state.pool.begin().await?;
        sqlx::query(
            "SELECT set_config('app.tenant_id', $1, true), set_config('app.rls_system', 'on', true)",
        )
        .bind(&tenant_ctx)
        .execute(&mut *tx)
        .await?;

        // 当前会话（按 token_hash 定位）；找不到说明 token 已不在会话表，按「无当前会话」处理
        let current_session_id: Option<Uuid> = sqlx::query_scalar(
            "SELECT id FROM public.core_sessions \
             WHERE token_hash = $1 AND tenant_id = $2::uuid AND deleted_at IS NULL",
        )
        .bind(&current_hash)
        .bind(&tenant_ctx)
        .fetch_optional(&mut *tx)
        .await?;

        let revoked_sessions = sqlx::query(
            "UPDATE public.core_sessions SET deleted_at = NOW() \
             WHERE user_id = $1 AND tenant_id = $3::uuid AND deleted_at IS NULL \
               AND ($2::uuid IS NULL OR id <> $2)",
        )
        .bind(user_id)
        .bind(current_session_id)
        .bind(&tenant_ctx)
        .execute(&mut *tx)
        .await?
        .rows_affected();

        let revoked_refresh = sqlx::query(
            "UPDATE public.core_refresh_tokens SET revoked_at = NOW(), revoked_reason = 'revoke_all' \
             WHERE user_id = $1 AND revoked_at IS NULL \
               AND ($2::uuid IS NULL OR session_id IS NULL OR session_id <> $2)",
        )
        .bind(user_id)
        .bind(current_session_id)
        .execute(&mut *tx)
        .await?
        .rows_affected();

        tx.commit().await?;
        Ok((current_session_id, revoked_sessions, revoked_refresh))
    }
    .await;

    match result {
        Ok((_, sessions, refresh)) => {
            // 当前会话的缓存保持有效；其它会话的哈希未知，靠 30s TTL 过期收敛
            topems_shared_auth::auth::invalidate_session_cache(&current_hash);
            Json(serde_json::json!({
                "code": 200, "success": true,
                "data": {
                    "revoked_count": sessions + refresh,
                    "revoked_sessions": sessions,
                    "revoked_refresh_tokens": refresh,
                },
                "message": "已注销其他会话"
            }))
            .into_response()
        }
        Err(e) => {
            tracing::error!("注销其他会话失败: {}", e);
            err_json(500, "注销其他会话失败")
        }
    }
}

/// GET /iam/auth/password-policy —— 密码策略
#[utoipa::path(
    get,
    security(("BearerAuth" = [])),
    path = "/iam/auth/password-policy",
    tag = "Auto-Backfill",
    responses((status = 200, description = "get /iam/auth/password-policy"), (status = 500, description = "服务内部错误")),
)]
pub async fn get_password_policy(State(state): State<crate::AppState>) -> Json<serde_json::Value> {
    // P2：从 core_tenant_settings 读取，缺失时回退代码默认（与 seed 同一定义）。
    let min_length = crate::system_settings::get_u32(
        &state.db,
        "security.password_min_length",
        crate::system_settings::DEFAULT_PASSWORD_MIN_LENGTH,
    )
    .await;
    let require_complexity = crate::system_settings::get_bool(
        &state.db,
        "security.password_require_complexity",
        crate::system_settings::DEFAULT_PASSWORD_REQUIRE_COMPLEXITY,
    )
    .await;
    Json(serde_json::json!({
        "code": 200, "success": true,
        "data": {
            "min_length": min_length,
            "max_length": 64,
            "require_uppercase": require_complexity,
            "require_lowercase": require_complexity,
            "require_digit": require_complexity,
            "require_special_char": false,
            "password_expiry_days": 90,
            "cannot_reuse_last": 5
        },
        "message": "获取密码策略成功"
    }))
}

/// GET /iam/auth/security-settings —— 安全设置
#[utoipa::path(
    get,
    security(("BearerAuth" = [])),
    path = "/iam/auth/security-settings",
    tag = "Auto-Backfill",
    responses((status = 200, description = "get /iam/auth/security-settings"), (status = 500, description = "服务内部错误")),
)]
pub async fn get_security_settings(
    State(state): State<crate::AppState>,
) -> Json<serde_json::Value> {
    // P2：会话超时以 core_tenant_settings 为准，默认 60（与 seed 及
    // SecuritySettings::default 一致）。历史上这里硬编码 120，与 seed 分叉。
    let session_timeout_minutes = crate::system_settings::get_u32(
        &state.db,
        "security.session_timeout_minutes",
        crate::system_settings::DEFAULT_SESSION_TIMEOUT_MINUTES,
    )
    .await;
    Json(serde_json::json!({
        "code": 200, "success": true,
        "data": {
            "session_timeout_minutes": session_timeout_minutes,
            "refresh_token_rotation": true,
            "mfa_enabled": false,
            "login_attempt_limit": 5,
            "lockout_duration_minutes": 30,
            "ip_allowlist_enabled": false
        },
        "message": "获取安全设置成功"
    }))
}

/// 用户 membership 候选行（`public.core_tenant_users`）。
#[derive(Debug, Clone, sqlx::FromRow)]
struct MembershipRow {
    id: Uuid,
    tenant_id: Uuid,
    status: Option<String>,
    deleted_at: Option<chrono::DateTime<chrono::Utc>>,
    created_at: Option<chrono::DateTime<chrono::Utc>>,
    /// 该用户在此租户是否为默认落点（`POST /tenant/switch` 会写它）。
    is_default: Option<bool>,
}

/// 在候选 membership 中选出登录落点。
///
/// 规则（与产品口径一致）：
/// 1) 只保留未软删、且 `status` 为 `active` 或 `invited` 的行；
///    `invited` 也放行是刻意的（#2571）：邀请通道只写 `invited`，仓库里没有「接受邀请」
///    端点把它转 `active`（`git grep invited` 只有这一处写入）。若这里只认 `active`，
///    被邀请的人一旦有账号就会被判「无成员关系」403，等于邀请的人一个都进不来。
///    接受邀请流程落地后应把状态转 `active`，届时可收回这条放行。
/// 2) `is_default = true` 的行优先（用户主动切过的租户，见 `POST /tenant/switch`）；
///    该列由本分支的迁移新增——表上原先没有该列，用排序规则去模拟产品默认值是被否决
///    的做法，所以这里只认显式列，不做隐式推断。
/// 3) 没有默认行时「首次绑定优先」（`created_at` 早者优先，NULL 视为最晚）；
/// 4) 同一时刻按 `id` 兜底，保证同一用户每次登录得到同一租户。
fn pick_membership_tenant(rows: Vec<MembershipRow>) -> Option<Uuid> {
    use std::cmp::Ordering;

    rows.into_iter()
        .filter(|r| {
            matches!(r.status.as_deref(), Some("active") | Some("invited"))
                && r.deleted_at.is_none()
        })
        .min_by(|a, b| {
            // is_default 优先：true 排前面（min_by 里用 Reverse 表达「true 更小」）。
            b.is_default
                .unwrap_or(false)
                .cmp(&a.is_default.unwrap_or(false))
                .then_with(|| match (a.created_at, b.created_at) {
                    (Some(x), Some(y)) => x.cmp(&y),
                    (Some(_), None) => Ordering::Less,
                    (None, Some(_)) => Ordering::Greater,
                    (None, None) => Ordering::Equal,
                })
                .then_with(|| a.id.cmp(&b.id))
        })
        .map(|r| r.tenant_id)
}

/// 解析用户所属租户（login / refresh / logout 共用）。
///
/// `public.core_tenant_users` 受 ENABLE+FORCE RLS 保护。这几条认证引导路径都发生在
/// 租户确定之前、且无 JWT，`tenant_middleware` 不会设置 `app.tenant_id`；因此不能
/// 用请求通道（fail-closed）或裸池（0 行）。这里走系统通道（显式 nil 租户 +
/// `app.rls_system='on'`），只读取 `user_id` 命中的 membership 行；解析出的真实租户
/// 随后用于会话/令牌的租户上下文。
///
/// 返回 `Err` 时调用方必须拒绝登录（不得回落默认租户）；`Ok(None)` 表示确实没有
/// 可用的 active membership。
async fn resolve_membership_tenant(db: &Db, user_id: Uuid) -> Result<Option<Uuid>, sqlx::Error> {
    let mut scope = db.scope_read_system().await?;
    let rows = sqlx::query_as::<_, MembershipRow>(
        "SELECT id, tenant_id, status, deleted_at, created_at, is_default \
         FROM public.core_tenant_users WHERE user_id = $1 \
         ORDER BY is_default DESC, created_at ASC NULLS LAST, id ASC",
    )
    .bind(user_id)
    .fetch_all(&mut scope)
    .await?;
    scope.commit().await?;
    Ok(pick_membership_tenant(rows))
}

/// 登录链路租户解析结论（纯函数，便于单测）。
#[derive(Debug, PartialEq, Eq)]
enum LoginTenantDecision {
    /// 命中 active membership，按该租户签发。
    UseMembership(Uuid),
    /// 超管无成员关系：平台侧身份，允许落默认租户（与历史行为一致）。
    PlatformFallback,
    /// 普通账号无成员关系：**拒绝登录**，不再静默落到默认租户。
    Reject,
}

/// 无成员关系时的处置：只有超管可以回落默认租户。
///
/// 为什么不一刀切全部拒绝：`is_superuser` 是平台运营身份（`admin:iam:*` 全量码），
/// 它本来就不需要租户成员关系；生产上 admin 缺默认租户成员行正是靠这条回落才能
/// 进系统补数据（见根目录 `协助请求-生产admin全站403补租户成员-20261225.md`）。
/// 普通账号落进一个自己不是成员的租户，只会得到空列表 + 混杂 403，因此改为明确拒绝。
fn decide_login_tenant(membership: Option<Uuid>, is_superuser: bool) -> LoginTenantDecision {
    match (membership, is_superuser) {
        (Some(tenant), _) => LoginTenantDecision::UseMembership(tenant),
        (None, true) => LoginTenantDecision::PlatformFallback,
        (None, false) => LoginTenantDecision::Reject,
    }
}

/// 登录链路租户解析失败原因。
enum LoginTenantError {
    /// membership 查询本身失败（DB/RLS 异常）→ 调用方保持 5xx。
    Lookup(sqlx::Error),
    /// 非超管账号没有任何 active membership → 调用方返回 403 + 明确文案。
    NoMembership,
}

/// 登录链路统一入口：查询失败 5xx；普通账号无成员关系时返回 `NoMembership`，
/// 由调用方拒绝登录并给出明确错误码，不再静默回落默认租户。
async fn resolve_login_tenant(
    db: &Db,
    user_id: Uuid,
    path: &'static str,
    is_superuser: bool,
) -> Result<String, LoginTenantError> {
    let membership = match resolve_membership_tenant(db, user_id).await {
        Ok(m) => m,
        Err(e) => {
            membership_lookup_error_metric()
                .with_label_values(&[path])
                .inc();
            tracing::error!(
                user_id = %user_id,
                path = path,
                "查询用户 membership 失败，拒绝回落默认租户: {}",
                e
            );
            return Err(LoginTenantError::Lookup(e));
        }
    };

    match decide_login_tenant(membership, is_superuser) {
        LoginTenantDecision::UseMembership(tenant) => Ok(tenant.to_string()),
        LoginTenantDecision::PlatformFallback => {
            membership_fallback_metric()
                .with_label_values(&[path])
                .inc();
            tracing::warn!(
                user_id = %user_id,
                path = path,
                default_tenant = DEFAULT_TENANT_ID,
                "超管无 active membership，回落默认租户"
            );
            Ok(DEFAULT_TENANT_ID.to_string())
        }
        LoginTenantDecision::Reject => {
            membership_rejection_metric()
                .with_label_values(&[path])
                .inc();
            tracing::warn!(
                user_id = %user_id,
                path = path,
                "账号无 active membership 且非超管，拒绝签发会话"
            );
            Err(LoginTenantError::NoMembership)
        }
    }
}

#[cfg(test)]
mod membership_tests {
    use super::*;

    fn row(id: u128, tenant: u128, status: &str, deleted: bool, secs: i64) -> MembershipRow {
        row_with_default(id, tenant, status, deleted, secs, false)
    }

    fn row_with_default(
        id: u128,
        tenant: u128,
        status: &str,
        deleted: bool,
        secs: i64,
        is_default: bool,
    ) -> MembershipRow {
        MembershipRow {
            id: Uuid::from_u128(id),
            tenant_id: Uuid::from_u128(tenant),
            status: Some(status.to_string()),
            deleted_at: deleted.then(|| {
                chrono::DateTime::<chrono::Utc>::from_timestamp(secs + 1_000, 0).unwrap_or_default()
            }),
            created_at: chrono::DateTime::<chrono::Utc>::from_timestamp(secs, 0),
            is_default: Some(is_default),
        }
    }

    #[test]
    fn multiple_memberships_pick_same_tenant_in_any_order() {
        let t1 = 0x1u128;
        let t2 = 0x2u128;
        let candidates = vec![
            row(0x20, t2, "active", false, 200),
            row(0x10, t1, "active", false, 100),
        ];

        let mut expected = None;
        for shift in 0..8 {
            let mut shuffled = candidates.clone();
            let len = shuffled.len();
            shuffled.rotate_left(shift % len);
            let picked = pick_membership_tenant(shuffled);
            assert_eq!(picked, Some(Uuid::from_u128(t1)));
            if let Some(prev) = expected {
                assert_eq!(Some(prev), picked, "同一用户多次解析必须得到同一租户");
            }
            expected = picked;
        }
    }

    #[test]
    fn soft_deleted_and_inactive_memberships_are_ignored() {
        let picked = pick_membership_tenant(vec![
            row(0x30, 0x3, "active", true, 1),
            row(0x40, 0x4, "inactive", false, 2),
            row(0x50, 0x5, "active", false, 3),
        ]);
        assert_eq!(picked, Some(Uuid::from_u128(0x5)));
    }

    #[test]
    fn no_membership_returns_none() {
        assert_eq!(
            pick_membership_tenant(vec![row(0x60, 0x6, "active", true, 1)]),
            None
        );
    }

    #[test]
    fn default_membership_wins_over_earliest_created_at() {
        // 默认行即使更晚绑定，也要压过「最早绑定」的旧规则。
        let picked = pick_membership_tenant(vec![
            row_with_default(0x10, 0x1, "active", false, 100, false),
            row_with_default(0x20, 0x2, "active", false, 200, true),
        ]);
        assert_eq!(picked, Some(Uuid::from_u128(0x2)));
    }

    #[test]
    fn default_flag_on_ignored_row_does_not_leak() {
        // 默认行被停用/软删后，不得再作为落点；回落到最早绑定的 active 行。
        let picked = pick_membership_tenant(vec![
            row_with_default(0x10, 0x1, "active", false, 100, false),
            row_with_default(0x20, 0x2, "inactive", false, 200, true),
            row_with_default(0x30, 0x3, "active", true, 300, true),
        ]);
        assert_eq!(picked, Some(Uuid::from_u128(0x1)));
    }

    #[test]
    fn non_default_rows_keep_old_ordering() {
        // 没有默认行时行为与迁移前完全一致：最早绑定优先，与入参顺序无关。
        let picked = pick_membership_tenant(vec![
            row_with_default(0x50, 0x5, "active", false, 500, false),
            row_with_default(0x40, 0x4, "active", false, 400, false),
        ]);
        assert_eq!(picked, Some(Uuid::from_u128(0x4)));
    }

    #[test]
    fn membership_hit_uses_tenant_even_for_superuser() {
        let tenant = Uuid::from_u128(0x703);
        assert_eq!(
            decide_login_tenant(Some(tenant), true),
            LoginTenantDecision::UseMembership(tenant)
        );
        assert_eq!(
            decide_login_tenant(Some(tenant), false),
            LoginTenantDecision::UseMembership(tenant)
        );
    }

    #[test]
    fn superuser_without_membership_falls_back_to_default_tenant() {
        assert_eq!(
            decide_login_tenant(None, true),
            LoginTenantDecision::PlatformFallback
        );
    }

    #[test]
    fn normal_user_without_membership_is_rejected() {
        assert_eq!(
            decide_login_tenant(None, false),
            LoginTenantDecision::Reject
        );
    }
}

/// 产品密码策略：最少 8 位、最多 64 字节，且同时包含大写、小写和数字。
///
/// 与 `GET /iam/auth/password-policy` 声明保持一致；初始管理员工具、
/// 用户创建、用户改密统一调用本函数，避免供给侧与 API 侧出现双口径。
pub const PASSWORD_MIN_LENGTH: usize = 8;
pub const PASSWORD_MAX_LENGTH: usize = 64;

pub fn validate_password_strength(password: &str) -> Result<(), String> {
    if password.is_empty() {
        return Err("密码不能为空".to_string());
    }
    if password.chars().count() < PASSWORD_MIN_LENGTH {
        return Err(format!("密码长度不能少于 {PASSWORD_MIN_LENGTH} 位"));
    }
    if password.len() > PASSWORD_MAX_LENGTH {
        return Err(format!("密码长度不能超过 {PASSWORD_MAX_LENGTH} 字节"));
    }
    let has_upper = password.chars().any(char::is_uppercase);
    let has_lower = password.chars().any(char::is_lowercase);
    let has_digit = password.chars().any(|c| c.is_ascii_digit());
    if !has_upper || !has_lower || !has_digit {
        return Err("密码必须同时包含大写字母、小写字母和数字".to_string());
    }
    Ok(())
}

/// 密码校验（登录 / 初始管理员工具共用同一实现）
///
/// 对外公开以便 `topems-admin-pass` 在生成哈希后做正向自校验，
/// 保证「供给写入的哈希」与「登录校验」使用同一函数，而非另写一套 bcrypt 调用。
pub fn verify_password(password: &str, password_hash: &str) -> bool {
    match bcrypt::verify(password, password_hash) {
        Ok(result) => result,
        Err(e) => {
            tracing::error!("Password verification error: hash may be corrupted - {}", e);
            false
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]
mod tests {
    use super::*;

    #[test]
    fn test_optional_json_payload_empty_body_is_null() {
        // 纯 Cookie 模式下客户端不带 body，不得回 415，body 降级视为空。
        assert_eq!(
            optional_json_payload(&[]).expect("empty body 不应报错"),
            serde_json::Value::Null
        );
    }

    #[test]
    fn test_optional_json_payload_valid_json_parsed() {
        let payload =
            optional_json_payload(br#"{"refresh_token":"abc"}"#).expect("合法 JSON 不应报错");
        assert_eq!(
            payload.get("refresh_token").and_then(|v| v.as_str()),
            Some("abc")
        );
    }

    #[test]
    fn test_optional_json_payload_invalid_nonempty_json_err() {
        // 非空但坏 JSON 必须上抛 Err，由调用方回 400，不能静默吞成缺少 refresh_token。
        assert!(optional_json_payload(b"not-json{").is_err());
    }

    #[test]
    fn test_refresh_user_allowed_active_not_deleted() {
        assert!(refresh_user_is_allowed(true, None));
    }

    #[test]
    fn test_refresh_user_allowed_soft_deleted_rejected() {
        // 软删用户即使 status 仍为 active（历史数据口径）也不得换发新 token。
        let deleted_at = Some(chrono::Utc::now());
        assert!(!refresh_user_is_allowed(true, deleted_at));
    }

    #[test]
    fn test_refresh_user_allowed_disabled_rejected() {
        assert!(!refresh_user_is_allowed(false, None));
    }

    #[test]
    fn test_refresh_user_allowed_disabled_and_deleted_rejected() {
        let deleted_at = Some(chrono::Utc::now());
        assert!(!refresh_user_is_allowed(false, deleted_at));
    }

    #[test]
    fn test_hash_token_deterministic() {
        let token1 = "test-jwt-token-12345";
        let hash1 = hash_token(token1);
        let hash2 = hash_token(token1);
        assert_eq!(hash1, hash2);
        assert_eq!(hash1.len(), 64);
    }

    #[test]
    fn test_hash_token_different_inputs() {
        let hash_a = hash_token("token-a");
        let hash_b = hash_token("token-b");
        assert_ne!(hash_a, hash_b);
        assert_eq!(hash_a.len(), 64);
        assert!(hash_a.chars().all(|c| c.is_ascii_hexdigit()));
    }

    #[test]
    fn test_hash_token_empty_string() {
        let hash = hash_token("");
        assert_eq!(hash.len(), 64);
        assert_ne!(hash, hash_token("non-empty"));
    }

    #[test]
    fn test_hash_token_is_hex() {
        let inputs = ["", "short", "a-long-token-with-special-chars-!@#$%"];
        for input in inputs {
            let hash = hash_token(input);
            assert!(
                hash.chars().all(|c| c.is_ascii_hexdigit()),
                "Hash should be hex string for input: {}",
                input
            );
        }
    }

    #[test]
    fn test_verify_password_with_bcrypt() {
        let password = "TestPass123!";
        let hash = bcrypt::hash(password, bcrypt::DEFAULT_COST).unwrap();
        assert!(verify_password(password, &hash));
        assert!(!verify_password("WrongPassword1!", &hash));
    }

    #[test]
    fn test_verify_password_invalid_hash() {
        let result = verify_password("any-password", "not-a-valid-bcrypt-hash");
        assert!(!result);
    }

    #[test]
    fn test_login_request_serde() {
        let json = serde_json::json!({
            "username": "admin",
            "password": "Secret123"
        });
        let req: LoginRequest = serde_json::from_value(json).unwrap();
        assert_eq!(req.username, "admin");
        assert_eq!(req.password, "Secret123");
        let cloned = req.clone();
        assert_eq!(cloned.username, "admin");
    }

    #[test]
    fn test_register_request_serde() {
        let json = serde_json::json!({
            "username": "test_user",
            "email": "test@example.com",
            "password": "Pass12345",
            "full_name": "Test User"
        });
        let req: RegisterRequest = serde_json::from_value(json).unwrap();
        assert_eq!(req.username, "test_user");
        assert_eq!(req.email, "test@example.com");
        assert_eq!(req.full_name, Some("Test User".to_string()));
        let cloned = req.clone();
        assert_eq!(cloned.username, "test_user");
    }

    #[test]
    fn test_login_response_data_serde() {
        let lrd = LoginResponseData {
            access_token: "eyJhbGciOiJ...".to_string(),
            refresh_token: "refresh-token-abc".to_string(),
            token_type: "Bearer".to_string(),
            expires_in: 3600,
            user: UserInfo {
                id: "uuid-1".to_string(),
                username: "alice".to_string(),
                email: "alice@example.com".to_string(),
                full_name: Some("Alice".to_string()),
                is_active: true,
                is_superuser: false,
                created_at: Some(
                    chrono::DateTime::parse_from_rfc3339("2024-01-01T00:00:00Z")
                        .unwrap()
                        .with_timezone(&chrono::Utc),
                ),
                roles: vec!["user".to_string()],
                permissions: vec!["iam:read".to_string()],
                must_change_password: false,
            },
        };
        let json =
            serde_json::to_string(&lrd).unwrap_or_else(|e| panic!("serde serialize failed: {e}"));
        let de: LoginResponseData = serde_json::from_str(&json).unwrap();
        assert_eq!(de.token_type, "Bearer");
        assert_eq!(de.expires_in, 3600);
        assert_eq!(de.user.username, "alice");
    }
}
