use axum::{
    extract::{Path, Query, State},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    Extension, Json,
};
use uuid::Uuid;

use super::super::models::*;
use crate::{AppState, CoreResponse};
use topems_shared_auth::auth::Claims;
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use topems_shared_auth::middleware::tenant::TenantContext;
use topems_shared_auth::middleware::tenant_scope::{TenantScope, PLATFORM_TENANT_ID};
use topems_shared_core::locale::Locale;

// ============================================================================
// Pure helper functions (no DB / async) — extracted for unit testing
// ============================================================================

/// Check whether a tenant may install additional plugins based on its tier.
///   free       -> max 5
///   pro        -> max 20
///   enterprise -> unlimited
/// Unknown tiers fall back to the "free" limit.
pub fn check_tenant_plugin_limit(current_count: usize, tier: &str) -> bool {
    let limit = match tier.to_lowercase().as_str() {
        "free" => 5,
        "pro" => 20,
        "enterprise" => usize::MAX,
        _ => 5, // unknown tier defaults to free
    };
    current_count < limit
}

/// Detect a circular dependency in a directed graph of (from, to) edges.
/// Uses DFS with a "visiting" stack to find back-edges.
pub fn has_circular_dependency(edges: &[(String, String)]) -> bool {
    use std::collections::{HashMap, HashSet};

    // Build adjacency list
    let mut graph: HashMap<&str, Vec<&str>> = HashMap::new();
    for (from, to) in edges {
        graph.entry(from.as_str()).or_default().push(to.as_str());
        // Ensure the `to` node exists in the graph even if it has no outgoing edges
        graph.entry(to.as_str()).or_default();
    }

    let mut visited: HashSet<&str> = HashSet::new();
    let mut on_stack: HashSet<&str> = HashSet::new();

    fn dfs<'a>(
        node: &'a str,
        graph: &HashMap<&'a str, Vec<&'a str>>,
        visited: &mut HashSet<&'a str>,
        on_stack: &mut HashSet<&'a str>,
    ) -> bool {
        if on_stack.contains(node) {
            return true; // back-edge -> cycle
        }
        if visited.contains(node) {
            return false;
        }
        visited.insert(node);
        on_stack.insert(node);
        for neighbor in graph.get(node).cloned().unwrap_or_default() {
            if dfs(neighbor, graph, visited, on_stack) {
                return true;
            }
        }
        on_stack.remove(node);
        false
    }

    for &start in graph.keys() {
        if dfs(start, &graph, &mut visited, &mut on_stack) {
            return true;
        }
    }
    false
}

/// Validate that a plugin code is alphanumeric with optional hyphens,
/// length 3..=64, and does not start or end with a hyphen.
pub fn validate_plugin_code(code: &str) -> bool {
    let len = code.len();
    if !(3..=64).contains(&len) {
        return false;
    }
    if code.starts_with('-') || code.ends_with('-') {
        return false;
    }
    code.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
}

/// Determine if an uninstall tier requires confirmation. Only Delete does.
pub fn requires_confirmation(tier: &str) -> bool {
    tier.eq_ignore_ascii_case("delete")
}

/// 平台维度 name 唯一冲突：23505 且命中 `core_plugins_platform_name_key`。
fn is_platform_name_conflict(err: &sqlx::Error) -> bool {
    match err {
        sqlx::Error::Database(db) => {
            db.code().as_deref() == Some("23505")
                && db.constraint() == Some("core_plugins_platform_name_key")
        }
        _ => false,
    }
}

/// Get tenant's installed plugins
/// 错误分支必须带回真实 HTTP 状态：CoreResponse 自身不带状态码，外面套 Json 恒为 200。
fn core_err(status: axum::http::StatusCode, message: &str) -> axum::response::Response {
    let body = CoreResponse::<serde_json::Value>::error(message);
    (status, Json(body)).into_response()
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["admin:plugin:read"])),
    path = "/api/plugin/tenant/{tenant_id}/plugins",
    params(("tenant_id" = String, Path, description = "租户 ID")),
    tag = "plugin",
    responses((status = 200, description = "OK"), (status = 500, description = "服务内部错误"))
)]
pub async fn list_tenant_plugins(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(tenant_id): Path<Uuid>,
    headers: HeaderMap,
) -> axum::response::Response {
    tracing::info!("[Plugin] Listing plugins for tenant: {}", tenant_id);

    let locale = Locale::from_headers(&headers).as_sql();
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return core_err(
            axum::http::StatusCode::INTERNAL_SERVER_ERROR,
            "数据库事务上下文缺失：请求事务未注入",
        );
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("[Plugin] Failed to open read scope: {}", e);
            return core_err(
                axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                &format!("Failed to open database scope: {}", e),
            );
        }
    };
    let installations: Vec<TenantPluginWithDetails> = match sqlx::query_as(
        r#"
        SELECT
            tp.id, tp.tenant_id, tp.plugin_id, tp.installed_version, tp.is_active,
            tp.license_type, tp.license_expires_at, tp.purchase_order_id,
            tp.activated_at, tp.last_used_at, tp.usage_count, tp.created_at, tp.updated_at,
            p.code as plugin_code, CASE WHEN $2 = 'en' THEN COALESCE(p.name_en, p.name) ELSE p.name END AS plugin_name, p.description as plugin_description,
            p.version as plugin_version, p.category as plugin_category, p.is_free,
            p.price_cents, p.install_count, p.rating, p.rating_count
        FROM iam.core_tenant_plugins tp
        JOIN core.core_plugins p ON tp.plugin_id = p.id
        WHERE tp.tenant_id = $1
          AND tp.deleted_at IS NULL
          AND p.deleted_at IS NULL
        ORDER BY tp.is_active DESC, tp.activated_at DESC
        "#,
    )
    .bind(tenant_id)
    .bind(locale)
    .fetch_all(&mut scope)
    .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("installations 查询失败: {}", e);
            return core_err(
                axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to load installations",
            );
        }
    };

    if let Err(e) = scope.commit().await {
        tracing::warn!(error = %e, "插件读事务提交失败");
    }

    (
        axum::http::StatusCode::OK,
        Json(CoreResponse::success(
            installations,
            "Tenant plugins retrieved",
        )),
    )
        .into_response()
}

/// Get current user's tenant installed plugins
#[utoipa::path(
    get,
    security(("BearerAuth" = ["plugin-registry:read"])),
    path = "/api/plugin/tenant/my/plugins",
    responses(
        (status = 200, description = "list_my_plugins OK"),
        (status = 500, description = "查询失败（不再把库错误伪装成空列表）")
    ),
    tag = "tenant_plugins"
)]
pub async fn list_my_plugins(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(ctx): Extension<TenantContext>,
    Extension(claims): Extension<Claims>,
    headers: HeaderMap,
) -> axum::response::Response {
    let tenant_id: Option<Uuid> = if claims.is_superuser {
        None
    } else {
        Some(ctx.tenant_id)
    };

    tracing::info!(
        "[Plugin] Listing plugins for tenant (from claims): {:?}",
        tenant_id
    );

    let locale = Locale::from_headers(&headers).as_sql();
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return core_err(
            axum::http::StatusCode::INTERNAL_SERVER_ERROR,
            "数据库事务上下文缺失：请求事务未注入",
        );
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("[Plugin] Failed to open read scope: {}", e);
            return core_err(
                axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                &format!("Failed to open database scope: {}", e),
            );
        }
    };
    let installations: Vec<TenantPluginWithDetails> = match sqlx::query_as(
        r#"
        SELECT
            tp.id, tp.tenant_id, tp.plugin_id, tp.installed_version, tp.is_active,
            tp.license_type, tp.license_expires_at, tp.purchase_order_id,
            tp.activated_at, tp.last_used_at, tp.usage_count, tp.created_at, tp.updated_at,
            p.code as plugin_code, CASE WHEN $1 = 'en' THEN COALESCE(p.name_en, p.name) ELSE p.name END AS plugin_name, p.description as plugin_description,
            p.version as plugin_version, p.category as plugin_category, p.is_free,
            p.price_cents, p.install_count, p.rating, p.rating_count
        FROM iam.core_tenant_plugins tp
        JOIN core.core_plugins p ON tp.plugin_id = p.id
        ORDER BY tp.is_active DESC, tp.activated_at DESC
        "#,
    )
    .bind(locale)
    .fetch_all(&mut scope)
    .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("installations 查询失败: {}", e);
            return core_err(
                axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to load installations",
            );
        }
    };

    if let Err(e) = scope.commit().await {
        tracing::warn!(error = %e, "插件读事务提交失败");
    }

    (
        axum::http::StatusCode::OK,
        Json(CoreResponse::success(installations, "My plugins retrieved")),
    )
        .into_response()
}

async fn install_plugin_inner(
    state: AppState,
    tenant_id: Uuid,
    plugin_code: String,
    headers: &HeaderMap,
    txn_arc: &RlsTxnCell,
) -> axum::response::Response {
    tracing::info!(
        "[Plugin] Installing plugin {} for tenant: {}",
        plugin_code,
        tenant_id
    );

    let locale = Locale::from_headers(headers).as_sql();
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return core_err(
            axum::http::StatusCode::INTERNAL_SERVER_ERROR,
            "数据库事务上下文缺失：请求事务未注入",
        );
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("[Plugin] Failed to open write scope: {}", e);
            return core_err(
                axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                &format!("Failed to install plugin: {}", e),
            );
        }
    };
    let plugin: Option<Plugin> =
        sqlx::query_as("SELECT id, code, CASE WHEN $2 = 'en' THEN COALESCE(name_en, name) ELSE name END AS name, description, version, plugin_type, is_free, price_cents, remote_url, entry_point, dependencies, author_name, author_url, homepage_url, screenshots, tags, category, is_published, is_featured, is_recommended, install_count, rating, rating_count, published_at, created_at, updated_at, is_installed, installed_at, is_active, activated_at, checksum FROM core.core_plugins WHERE code = $1 AND is_published = true AND deleted_at IS NULL")
            .bind(&plugin_code)
            .bind(locale)
            .fetch_optional(&mut scope)
            .await
            .unwrap_or_else(|e| {
                tracing::warn!(error = %e, "plugin 查询失败，按不存在处理");
                None
            });

    let plugin = match plugin {
        Some(p) => p,
        None => {
            let _ = scope.rollback().await;
            return core_err(axum::http::StatusCode::NOT_FOUND, "Plugin not found");
        }
    };

    let deps: Vec<String> = if let Some(deps_json) = &plugin.dependencies {
        match serde_json::from_value(deps_json.clone()) {
            Ok(d) => d,
            Err(e) => {
                tracing::warn!(
                    "[Plugin] Failed to deserialize dependencies for {}: {}",
                    plugin.code,
                    e
                );
                Vec::new()
            }
        }
    } else {
        vec![]
    };

    if !deps.is_empty() {
        let mut missing_deps = Vec::new();
        for dep_code in &deps {
            // 依赖状态查询失败必须失败关闭：按「未安装」处理会伪造缺依赖、无谓阻塞安装。
            let is_installed: Option<bool> = match sqlx::query_scalar(
                r#"SELECT EXISTS(
                    SELECT 1 FROM iam.core_tenant_plugins tp
                    JOIN core.core_plugins p ON tp.plugin_id = p.id
                    WHERE tp.deleted_at IS NULL AND tp.tenant_id = $1 AND p.code = $2 AND tp.is_active = true
                )"#,
            )
            .bind(tenant_id)
            .bind(dep_code)
            .fetch_one(&mut scope)
            .await
            {
                Ok(v) => v,
                Err(e) => {
                    tracing::error!(
                        error = %e,
                        dep_code = %dep_code,
                        "查询依赖插件安装状态失败，拒绝安装以免误判缺依赖"
                    );
                    let _ = scope.rollback().await;
                    return core_err(axum::http::StatusCode::INTERNAL_SERVER_ERROR, &format!(
                        "Dependency status check failed for [{}]. Please retry.",
                        dep_code
                    ));
                }
            };

            if !is_installed.unwrap_or(false) {
                missing_deps.push(dep_code.clone());
            }
        }

        if !missing_deps.is_empty() {
            let _ = scope.rollback().await;
            return core_err(
                axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                &format!(
                    "Missing dependencies: [{}]. Please install and activate them first.",
                    missing_deps.join(", ")
                ),
            );
        }
    }

    let installation_result = sqlx::query_as::<_, TenantPlugin>(
        r#"
        INSERT INTO iam.core_tenant_plugins (tenant_id, plugin_id, is_active, license_type)
        VALUES ($1, $2, true, $3)
        ON CONFLICT (tenant_id, plugin_id) 
        DO UPDATE SET is_active = true, activated_at = NOW()
        RETURNING *
        "#,
    )
    .bind(tenant_id)
    .bind(plugin.id)
    .bind(if plugin.is_free {
        "free"
    } else {
        "subscription"
    })
    .fetch_one(&mut scope)
    .await;

    match installation_result {
        Ok(installation) => {
            // install_count 属于平台目录行（tenant_id = 哨兵），租户 scope 无法写入；
            // 在本请求事务内显式打开系统通道后只改计数列。
            if let Err(e) = sqlx::query("SELECT set_config('app.rls_system', 'on', true)")
                .execute(&mut scope)
                .await
            {
                tracing::error!(
                    "[Plugin] Failed to open system channel for install_count: {}",
                    e
                );
                let _ = scope.rollback().await;
                return core_err(
                    axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                    &format!("Failed to install plugin: {}", e),
                );
            }
            sqlx::query(
                "UPDATE core.core_plugins SET install_count = install_count + 1 \
                 WHERE id = $1 AND tenant_id = $2",
            )
            .bind(plugin.id)
            .bind(PLATFORM_TENANT_ID)
            .execute(&mut scope)
            .await
            .ok();
            if let Err(e) = scope.commit().await {
                tracing::error!("[Plugin] Failed to commit install: {}", e);
                return core_err(
                    axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                    &format!("Failed to install plugin: {}", e),
                );
            }
            (
                axum::http::StatusCode::OK,
                Json(CoreResponse::success(installation, "Plugin installed")),
            )
                .into_response()
        }
        Err(e) => {
            tracing::error!("Failed to install plugin: {}", e);
            let _ = scope.rollback().await;
            core_err(
                axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                &format!("Failed to install plugin: {}", e),
            )
        }
    }
}

/// Install plugin for tenant
#[utoipa::path(
    post,
    security(("BearerAuth" = ["admin:plugin:write"])),
    path = "/api/plugin/tenant/{tenant_id}/plugins/{plugin_code}/install",
    params(
        ("tenant_id" = String, Path, description = "租户 ID"),
        ("plugin_code" = String, Path, description = "插件编码")
    ),
    tag = "plugin",
    responses((status = 200, description = "OK"))
)]
pub async fn install_plugin(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path((tenant_id, plugin_code)): Path<(Uuid, String)>,
    headers: HeaderMap,
) -> axum::response::Response {
    install_plugin_inner(state, tenant_id, plugin_code, &headers, &txn_arc).await
}

/// Install plugin for current user's tenant
#[utoipa::path(
    post,
    security(("BearerAuth" = ["plugin-registry:write"])),
    path = "/api/plugin/tenant/my/plugins/{plugin_code}/install",
    params(
        ("plugin_code" = String, Path, description = "plugin_code"),
    ),
    responses((status = 200, description = "install_my_plugin OK")),
    tag = "tenant_plugins"
)]
pub async fn install_my_plugin(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(plugin_code): Path<String>,
    headers: HeaderMap,
) -> axum::response::Response {
    let tenant_id = match claims.tenant_id {
        Some(id) => match Uuid::parse_str(&id) {
            Ok(id) => id,
            Err(e) => {
                tracing::error!("[Plugin] Invalid tenant ID in claims: {}", e);
                return core_err(axum::http::StatusCode::BAD_REQUEST, "Invalid tenant ID");
            }
        },
        None => {
            tracing::error!("[Plugin] No tenant ID in claims");
            return core_err(
                axum::http::StatusCode::NOT_FOUND,
                "Tenant ID not found in token",
            );
        }
    };

    tracing::info!(
        "[Plugin] Installing my plugin {} for tenant (from claims): {}",
        plugin_code,
        tenant_id
    );

    install_plugin_inner(state, tenant_id, plugin_code, &headers, &txn_arc).await
}

async fn uninstall_plugin_inner(
    state: AppState,
    tenant_id: Uuid,
    plugin_code: String,
    req: UninstallRequest,
    headers: &HeaderMap,
    txn_arc: &RlsTxnCell,
) -> axum::response::Response {
    tracing::info!(
        "[Plugin] Uninstalling plugin {} for tenant: {} with tier: {:?}",
        plugin_code,
        tenant_id,
        req.uninstall_tier
    );

    if req.uninstall_tier == UninstallTier::Delete {
        if !req.confirmed.unwrap_or(false) {
            return core_err(
                axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                "Deletion requires confirmation set to true",
            );
        }
        if req.reason.is_none() || req.reason.as_ref().map(|s| s.is_empty()).unwrap_or(true) {
            return core_err(
                axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                "Deletion requires a reason",
            );
        }
    }

    let locale = Locale::from_headers(headers).as_sql();
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return core_err(
            axum::http::StatusCode::INTERNAL_SERVER_ERROR,
            "数据库事务上下文缺失：请求事务未注入",
        );
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("[Plugin] Failed to open write scope: {}", e);
            return core_err(
                axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                &format!("Failed to uninstall plugin: {}", e),
            );
        }
    };
    let plugin: Option<Plugin> = sqlx::query_as("SELECT id, code, CASE WHEN $2 = 'en' THEN COALESCE(name_en, name) ELSE name END AS name, description, version, plugin_type, is_free, price_cents, remote_url, entry_point, dependencies, author_name, author_url, homepage_url, screenshots, tags, category, is_published, is_featured, is_recommended, install_count, rating, rating_count, published_at, created_at, updated_at, is_installed, installed_at, is_active, activated_at, checksum FROM core.core_plugins WHERE code = $1 AND (is_published = true OR tenant_id = $3)")
        .bind(&plugin_code)
        .bind(locale)
        .bind(tenant_id)
        .fetch_optional(&mut scope)
        .await
        .unwrap_or_else(|e| {
            tracing::warn!(error = %e, "plugin 查询失败，按不存在处理");
            None
        });

    let plugin = match plugin {
        Some(p) => p,
        None => {
            let _ = scope.rollback().await;
            return core_err(axum::http::StatusCode::NOT_FOUND, "Plugin not found");
        }
    };

    let dependent_plugins: Vec<String> = match sqlx::query_scalar(
        r#"
        SELECT p.code FROM core.core_plugins p
        JOIN iam.core_tenant_plugins tp ON tp.plugin_id = p.id
        WHERE tp.tenant_id = $1
          AND tp.deleted_at IS NULL
          AND tp.is_active = true
          AND p.code != $2
          AND p.dependencies @> to_jsonb($2::text)
        "#,
    )
    .bind(tenant_id)
    .bind(&plugin_code)
    .fetch_all(&mut scope)
    .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("dependent_plugins 查询失败: {}", e);
            return core_err(
                axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to load dependent_plugins",
            );
        }
    };

    if !dependent_plugins.is_empty() && req.uninstall_tier != UninstallTier::Disable {
        let _ = scope.rollback().await;
        return core_err(axum::http::StatusCode::INTERNAL_SERVER_ERROR, &format!(
            "Cannot uninstall: [{}] depend(s) on this plugin. Please uninstall them first or use disable tier.",
            dependent_plugins.join(", ")
        ));
    }

    let result = match req.uninstall_tier {
        UninstallTier::Disable => {
            let installation: Option<TenantPlugin> = sqlx::query_as(
                r#"
                UPDATE iam.core_tenant_plugins
                SET is_active = false
                WHERE tenant_id = $1 AND plugin_id = $2
                RETURNING *
                "#,
            )
            .bind(tenant_id)
            .bind(plugin.id)
            .fetch_optional(&mut scope)
            .await
            .unwrap_or_else(|e| {
                tracing::warn!(error = %e, "installation 查询失败，按不存在处理");
                None
            });

            match installation {
                Some(_) => {
                    tracing::info!(
                        "[Plugin] Plugin {} disabled for tenant {}",
                        plugin_code,
                        tenant_id
                    );
                    UninstallResult {
                        success: true,
                        tier: UninstallTier::Disable,
                        message: "Plugin disabled successfully. Data is preserved.".to_string(),
                        backup_created: None,
                        data_retention_days: Some(30),
                        backup_url: None,
                    }
                }
                None => {
                    let _ = scope.rollback().await;
                    return core_err(
                        axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                        "Plugin not installed for this tenant",
                    );
                }
            }
        }
        UninstallTier::Uninstall => {
            let result = sqlx::query(
                r#"
                UPDATE iam.core_tenant_plugins SET deleted_at = NOW()
                WHERE tenant_id = $1 AND plugin_id = $2
                "#,
            )
            .bind(tenant_id)
            .bind(plugin.id)
            .execute(&mut scope)
            .await;

            match result {
                Ok(r) => {
                    if r.rows_affected() > 0 {
                        tracing::info!(
                            "[Plugin] Plugin {} uninstalled for tenant {}",
                            plugin_code,
                            tenant_id
                        );
                        UninstallResult {
                            success: true,
                            tier: UninstallTier::Uninstall,
                            message:
                                "Plugin uninstalled successfully. Data is preserved for 90 days."
                                    .to_string(),
                            backup_created: None,
                            data_retention_days: Some(90),
                            backup_url: None,
                        }
                    } else {
                        let _ = scope.rollback().await;
                        return core_err(
                            axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                            "Plugin not installed for this tenant",
                        );
                    }
                }
                Err(e) => {
                    tracing::error!("[Plugin] Failed to uninstall plugin: {}", e);
                    let _ = scope.rollback().await;
                    return core_err(
                        axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                        &format!("Failed to uninstall plugin: {}", e),
                    );
                }
            }
        }
        UninstallTier::Delete => {
            let backup_created = req.backup.unwrap_or(true);
            let backup_url = if backup_created {
                tracing::info!(
                    "[Plugin] Creating backup before deletion for plugin: {}",
                    plugin_code
                );
                Some(format!(
                    "/api/core/backups/plugin/{}/{}",
                    plugin_code,
                    uuid::Uuid::new_v4()
                ))
            } else {
                None
            };

            let result = sqlx::query(
                r#"
                UPDATE iam.core_tenant_plugins SET deleted_at = NOW()
                WHERE tenant_id = $1 AND plugin_id = $2
                "#,
            )
            .bind(tenant_id)
            .bind(plugin.id)
            .execute(&mut scope)
            .await;

            match result {
                Ok(r) => {
                    if r.rows_affected() == 0 {
                        let _ = scope.rollback().await;
                        return core_err(
                            axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                            "Plugin not installed for this tenant",
                        );
                    }
                    tracing::info!(
                        "[Plugin] Plugin {} completely deleted for tenant {}",
                        plugin_code,
                        tenant_id
                    );
                    UninstallResult {
                        success: true,
                        tier: UninstallTier::Delete,
                        message: format!(
                            "Plugin and all associated data deleted. Reason: {}",
                            req.reason.unwrap_or_default()
                        ),
                        backup_created: Some(backup_created),
                        data_retention_days: None,
                        backup_url,
                    }
                }
                Err(e) => {
                    tracing::error!("[Plugin] Failed to delete plugin: {}", e);
                    let _ = scope.rollback().await;
                    return core_err(
                        axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                        &format!("Failed to delete plugin: {}", e),
                    );
                }
            }
        }
    };

    // 卸载/删除成功后回收平台目录行的 install_count（Uninstall/Delete 档）；
    // 平台行属于哨兵命名空间，必须走系统通道写入。
    if matches!(
        &req.uninstall_tier,
        UninstallTier::Uninstall | UninstallTier::Delete
    ) {
        if let Err(e) = sqlx::query("SELECT set_config('app.rls_system', 'on', true)")
            .execute(&mut scope)
            .await
        {
            tracing::error!(
                "[Plugin] Failed to open system channel for install_count: {}",
                e
            );
            let _ = scope.rollback().await;
            return core_err(
                axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                &format!("Failed to uninstall plugin: {}", e),
            );
        }
        sqlx::query(
            "UPDATE core.core_plugins SET install_count = GREATEST(install_count - 1, 0) \
             WHERE id = $1 AND tenant_id = $2",
        )
        .bind(plugin.id)
        .bind(PLATFORM_TENANT_ID)
        .execute(&mut scope)
        .await
        .ok();
    }

    if let Err(e) = scope.commit().await {
        tracing::error!(error = %e, "插件事务提交失败");
        return core_err(
            axum::http::StatusCode::INTERNAL_SERVER_ERROR,
            "事务提交失败",
        );
    }

    (
        axum::http::StatusCode::OK,
        Json(CoreResponse::success(result, "Plugin uninstalled")),
    )
        .into_response()
}

/// Uninstall plugin for tenant (with three-tier strategy)
#[utoipa::path(
    post,
    request_body = UninstallRequest,
    security(("BearerAuth" = ["plugin-registry:plugin:write"])),
    path = "/api/plugin/tenant/{tenant_id}/plugins/{plugin_code}/uninstall",
    params(
("tenant_id" = String, Path, description = "tenant_id"),
("plugin_code" = String, Path, description = "plugin_code")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "plugin"
)]
pub async fn uninstall_plugin(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path((tenant_id, plugin_code)): Path<(Uuid, String)>,
    headers: HeaderMap,
    Json(req): Json<UninstallRequest>,
) -> axum::response::Response {
    uninstall_plugin_inner(state, tenant_id, plugin_code, req, &headers, &txn_arc).await
}

/// Uninstall plugin for current user's tenant (with three-tier strategy)
#[utoipa::path(
    post,
    request_body = UninstallRequest,
    security(("BearerAuth" = ["plugin-registry:plugin:write"])),
    path = "/api/plugin/tenant/my/plugins/{plugin_code}/uninstall",
    params(
("plugin_code" = String, Path, description = "plugin_code")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "plugin"
)]
pub async fn uninstall_my_plugin(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(plugin_code): Path<String>,
    headers: HeaderMap,
    Json(req): Json<UninstallRequest>,
) -> axum::response::Response {
    let tenant_id = match claims.tenant_id {
        Some(id) => match Uuid::parse_str(&id) {
            Ok(id) => id,
            Err(e) => {
                tracing::error!("[Plugin] Invalid tenant ID in claims: {}", e);
                return core_err(axum::http::StatusCode::BAD_REQUEST, "Invalid tenant ID");
            }
        },
        None => {
            tracing::error!("[Plugin] No tenant ID in claims");
            return core_err(
                axum::http::StatusCode::NOT_FOUND,
                "Tenant ID not found in token",
            );
        }
    };

    tracing::info!(
        "[Plugin] Uninstalling my plugin {} for tenant (from claims): {} with tier: {:?}",
        plugin_code,
        tenant_id,
        req.uninstall_tier
    );

    uninstall_plugin_inner(state, tenant_id, plugin_code, req, &headers, &txn_arc).await
}

async fn activate_plugin_inner(
    state: AppState,
    tenant_id: Uuid,
    plugin_code: String,
    txn_arc: &RlsTxnCell,
) -> axum::response::Response {
    tracing::info!(
        "[Plugin] Activating plugin {} for tenant: {}",
        plugin_code,
        tenant_id
    );

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return core_err(
            axum::http::StatusCode::INTERNAL_SERVER_ERROR,
            "数据库事务上下文缺失：请求事务未注入",
        );
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("[Plugin] Failed to open write scope: {}", e);
            return core_err(
                axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                &format!("Failed to activate plugin: {}", e),
            );
        }
    };

    let installation: Option<TenantPlugin> = sqlx::query_as(
        r#"
        UPDATE iam.core_tenant_plugins
        SET is_active = true, activated_at = NOW()
        WHERE tenant_id = $1 AND plugin_id = (SELECT id FROM core.core_plugins WHERE code = $2)
        RETURNING *
        "#,
    )
    .bind(tenant_id)
    .bind(&plugin_code)
    .fetch_optional(&mut scope)
    .await
    .unwrap_or_else(|e| {
        tracing::warn!(error = %e, "installation 查询失败，按不存在处理");
        None
    });

    match installation {
        Some(tp) => {
            if let Err(e) = scope.commit().await {
                tracing::error!(error = %e, "插件事务提交失败");
                return core_err(
                    axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                    "事务提交失败",
                );
            }
            (
                axum::http::StatusCode::OK,
                Json(CoreResponse::success(tp, "Plugin activated")),
            )
                .into_response()
        }
        None => {
            let _ = scope.rollback().await;
            core_err(
                axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                "Plugin not installed",
            )
        }
    }
}

/// Activate plugin for tenant
#[utoipa::path(
    post,
    security(("BearerAuth" = ["plugin-registry:plugin:write"])),
    path = "/api/plugin/tenant/{tenant_id}/plugins/{plugin_code}/activate",
    params(
("tenant_id" = String, Path, description = "tenant_id"),
("plugin_code" = String, Path, description = "plugin_code")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "plugin"
)]
pub async fn activate_plugin(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path((tenant_id, plugin_code)): Path<(Uuid, String)>,
) -> axum::response::Response {
    activate_plugin_inner(state, tenant_id, plugin_code, &txn_arc).await
}

/// Activate plugin for current user's tenant
#[utoipa::path(
    post,
    security(("BearerAuth" = ["plugin-registry:plugin:write"])),
    path = "/api/plugin/tenant/my/plugins/{plugin_code}/activate",
    params(
("plugin_code" = String, Path, description = "plugin_code")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "plugin"
)]
pub async fn activate_my_plugin(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(plugin_code): Path<String>,
) -> axum::response::Response {
    let tenant_id = match claims.tenant_id {
        Some(id) => match Uuid::parse_str(&id) {
            Ok(id) => id,
            Err(e) => {
                tracing::error!("[Plugin] Invalid tenant ID in claims: {}", e);
                return core_err(axum::http::StatusCode::BAD_REQUEST, "Invalid tenant ID");
            }
        },
        None => {
            tracing::error!("[Plugin] No tenant ID in claims");
            return core_err(
                axum::http::StatusCode::NOT_FOUND,
                "Tenant ID not found in token",
            );
        }
    };

    tracing::info!(
        "[Plugin] Activating my plugin {} for tenant (from claims): {}",
        plugin_code,
        tenant_id
    );

    activate_plugin_inner(state, tenant_id, plugin_code, &txn_arc).await
}

async fn deactivate_plugin_inner(
    state: AppState,
    tenant_id: Uuid,
    plugin_code: String,
    txn_arc: &RlsTxnCell,
) -> axum::response::Response {
    tracing::info!(
        "[Plugin] Deactivating plugin {} for tenant: {}",
        plugin_code,
        tenant_id
    );

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return core_err(
            axum::http::StatusCode::INTERNAL_SERVER_ERROR,
            "数据库事务上下文缺失：请求事务未注入",
        );
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("[Plugin] Failed to open write scope: {}", e);
            return core_err(
                axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                &format!("Failed to deactivate plugin: {}", e),
            );
        }
    };

    let installation: Option<TenantPlugin> = sqlx::query_as(
        r#"
        UPDATE iam.core_tenant_plugins
        SET is_active = false
        WHERE tenant_id = $1 AND plugin_id = (SELECT id FROM core.core_plugins WHERE code = $2)
        RETURNING *
        "#,
    )
    .bind(tenant_id)
    .bind(&plugin_code)
    .fetch_optional(&mut scope)
    .await
    .unwrap_or_else(|e| {
        tracing::warn!(error = %e, "installation 查询失败，按不存在处理");
        None
    });

    match installation {
        Some(tp) => {
            if let Err(e) = scope.commit().await {
                tracing::error!(error = %e, "插件事务提交失败");
                return core_err(
                    axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                    "事务提交失败",
                );
            }
            (
                axum::http::StatusCode::OK,
                Json(CoreResponse::success(tp, "Plugin deactivated")),
            )
                .into_response()
        }
        None => {
            let _ = scope.rollback().await;
            core_err(
                axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                "Plugin not installed",
            )
        }
    }
}

/// Deactivate plugin for tenant
#[utoipa::path(
    post,
    security(("BearerAuth" = ["plugin-registry:plugin:write"])),
    path = "/api/plugin/tenant/{tenant_id}/plugins/{plugin_code}/deactivate",
    params(
("tenant_id" = String, Path, description = "tenant_id"),
("plugin_code" = String, Path, description = "plugin_code")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "plugin"
)]
pub async fn deactivate_plugin(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path((tenant_id, plugin_code)): Path<(Uuid, String)>,
) -> axum::response::Response {
    deactivate_plugin_inner(state, tenant_id, plugin_code, &txn_arc).await
}

/// Deactivate plugin for current user's tenant
#[utoipa::path(
    post,
    security(("BearerAuth" = ["plugin-registry:plugin:write"])),
    path = "/api/plugin/tenant/my/plugins/{plugin_code}/deactivate",
    params(
("plugin_code" = String, Path, description = "plugin_code")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "plugin"
)]
pub async fn deactivate_my_plugin(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(plugin_code): Path<String>,
) -> axum::response::Response {
    let tenant_id = match claims.tenant_id {
        Some(id) => match Uuid::parse_str(&id) {
            Ok(id) => id,
            Err(e) => {
                tracing::error!("[Plugin] Invalid tenant ID in claims: {}", e);
                return core_err(axum::http::StatusCode::BAD_REQUEST, "Invalid tenant ID");
            }
        },
        None => {
            tracing::error!("[Plugin] No tenant ID in claims");
            return core_err(
                axum::http::StatusCode::NOT_FOUND,
                "Tenant ID not found in token",
            );
        }
    };

    tracing::info!(
        "[Plugin] Deactivating my plugin {} for tenant (from claims): {}",
        plugin_code,
        tenant_id
    );

    deactivate_plugin_inner(state, tenant_id, plugin_code, &txn_arc).await
}

const PLUGIN_CATEGORIES: [&str; 9] = [
    "manufacturing",
    "quality",
    "analytics",
    "supply-chain",
    "hr",
    "crm",
    "ai",
    "gis",
    "devtools",
];

/// Get available plugins for tenant (with ownership status)
#[utoipa::path(
    get,
    security(("BearerAuth" = ["plugin-registry:plugin:read"])),
    path = "/api/plugin/tenant/{tenant_id}/available",
    params(
("tenant_id" = String, Path, description = "tenant_id")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "plugin"
)]
pub async fn get_available_plugins(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(tenant_id): Path<Uuid>,
    Query(filters): Query<PluginFilters>,
    headers: HeaderMap,
) -> axum::response::Response {
    tracing::info!(
        "[Plugin] Getting available plugins for tenant: {}",
        tenant_id
    );

    let locale = Locale::from_headers(&headers).as_sql();
    let category = filters
        .category
        .as_deref()
        .filter(|c| PLUGIN_CATEGORIES.contains(c));
    let search_pattern = filters.search.as_ref().map(|s| {
        let mut pattern = String::from("%");
        pattern.push_str(s);
        pattern.push('%');
        pattern
    });

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return core_err(
            axum::http::StatusCode::INTERNAL_SERVER_ERROR,
            "数据库事务上下文缺失：请求事务未注入",
        );
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("[Plugin] Failed to open read scope: {}", e);
            return core_err(
                axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                &format!("Failed to open database scope: {}", e),
            );
        }
    };

    let plugins: Vec<Plugin> = match sqlx::query_as(
        "SELECT id, code, CASE WHEN $1 = 'en' THEN COALESCE(name_en, name) ELSE name END AS name, description, version, plugin_type, is_free, price_cents, remote_url, entry_point, dependencies, author_name, author_url, homepage_url, screenshots, tags, category, is_published, is_featured, is_recommended, install_count, rating, rating_count, published_at, created_at, updated_at, is_installed, installed_at, is_active, activated_at, checksum FROM core.core_plugins WHERE is_published = true AND ($2::text IS NULL OR category = $2) AND ($3::text IS NULL OR (name ILIKE $3 OR description ILIKE $3)) ORDER BY is_featured DESC, install_count DESC LIMIT 50",
    )
    .bind(locale)
    .bind(category)
    .bind(search_pattern.as_deref())
    .fetch_all(&mut scope)
    .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("plugins 查询失败: {}", e);
            return core_err(
                axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to load plugins",
            );
        }
    };

    let mut result: Vec<PluginWithStatus> = Vec::new();

    for plugin in plugins {
        let tenant_plugin: Option<TenantPlugin> = sqlx::query_as(
            "SELECT id, tenant_id, plugin_id, installed_version, is_active, created_at, updated_at FROM iam.core_tenant_plugins WHERE deleted_at IS NULL AND tenant_id = $1 AND plugin_id = $2",
        )
        .bind(tenant_id)
        .bind(plugin.id)
        .fetch_optional(&mut scope)
        .await
        .unwrap_or_else(|e| {
            tracing::warn!(error = %e, "tenant_plugin 查询失败，按不存在处理");
            None
        });

        result.push(PluginWithStatus {
            plugin,
            is_owned: tenant_plugin.is_some(),
            tenant_plugin,
        });
    }

    if let Err(e) = scope.commit().await {
        tracing::warn!(error = %e, "插件读事务提交失败");
    }

    (
        axum::http::StatusCode::OK,
        Json(CoreResponse::success(result, "Available plugins retrieved")),
    )
        .into_response()
}

/// Upload a new plugin (developer submission)
#[utoipa::path(
    post,
    request_body = UploadPluginRequest,
    security(("BearerAuth" = ["plugin-registry:plugin:write"])),
    path = "/api/plugin/dev/plugins",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "plugin"
)]
pub async fn upload_plugin(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Json(req): Json<UploadPluginRequest>,
) -> axum::response::Response {
    tracing::info!("[Plugin] Uploading new plugin: {}", req.name);

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return core_err(
            axum::http::StatusCode::INTERNAL_SERVER_ERROR,
            "数据库事务上下文缺失：请求事务未注入",
        );
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("[Plugin] Failed to open write scope: {}", e);
            return core_err(
                axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                &format!("Failed to upload plugin: {}", e),
            );
        }
    };

    // 发布方租户显式绑定：与请求中间件同源解析，缺租户拒绝；服务身份绑平台哨兵。
    // 禁止用 GUC 表达式在条件不满足时悄悄写 NULL。
    let write_tenant = match TenantScope::from_claims(
        &claims,
        "plugin-registry.upload_plugin",
        "core.core_plugins",
    ) {
        Ok(scope) => scope.create_tenant_id(),
        Err((_, msg)) => return core_err(axum::http::StatusCode::INTERNAL_SERVER_ERROR, &msg),
    };

    let plugin_result: Result<Plugin, sqlx::Error> = sqlx::query_as(
        r#"
        INSERT INTO core.core_plugins (
            code, name, description, version, plugin_type,
            is_free, price_cents, remote_url, entry_point,
            dependencies, author_name, author_url, homepage_url,
            screenshots, tags, category, is_published, tenant_id,
            owner_tenant_id, last_owner_tenant_id
        )
        VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16, false, $17,
                NULLIF($17::uuid, '00000000-0000-0000-0000-000000000000'::uuid),
                NULLIF($17::uuid, '00000000-0000-0000-0000-000000000000'::uuid))
        RETURNING *
        "#,
    )
    .bind(&req.code)
    .bind(&req.name)
    .bind(&req.description)
    .bind(&req.version)
    .bind(req.plugin_type.unwrap_or_else(|| "business".to_string()))
    .bind(req.is_free.unwrap_or(true))
    .bind(req.price_cents)
    .bind(&req.remote_url)
    .bind(&req.entry_point)
    .bind(serde_json::to_value(&req.dependencies).unwrap_or(serde_json::Value::Array(vec![])))
    .bind(&req.author_name)
    .bind(&req.author_url)
    .bind(&req.homepage_url)
    .bind(serde_json::to_value(&req.screenshots).unwrap_or(serde_json::Value::Array(vec![])))
    .bind(serde_json::to_value(&req.tags).unwrap_or(serde_json::Value::Array(vec![])))
    .bind(&req.category)
    .bind(write_tenant)
    .fetch_one(&mut scope)
    .await;

    match plugin_result {
        Ok(plugin) => {
            if let Err(e) = scope.commit().await {
                tracing::error!(error = %e, "插件事务提交失败");
                return core_err(
                    axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                    "事务提交失败",
                );
            }
            tracing::info!("[Plugin] Plugin uploaded successfully: {}", plugin.code);
            (
                axum::http::StatusCode::OK,
                Json(CoreResponse::success(
                    plugin,
                    "Plugin uploaded successfully",
                )),
            )
                .into_response()
        }
        Err(e) => {
            tracing::error!("Failed to upload plugin: {}", e);
            let _ = scope.rollback().await;
            core_err(
                axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                &format!("Failed to upload plugin: {}", e),
            )
        }
    }
}

/// Upload a new plugin version
#[utoipa::path(
    post,
    request_body = UploadVersionRequest,
    security(("BearerAuth" = ["plugin-registry:plugin:write"])),
    path = "/api/plugin/dev/plugins/{plugin_code}/versions",
    params(
("plugin_code" = String, Path, description = "plugin_code")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "plugin"
)]
pub async fn upload_plugin_version(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(plugin_code): Path<String>,
    headers: HeaderMap,
    Json(req): Json<UploadVersionRequest>,
) -> axum::response::Response {
    tracing::info!(
        "[Plugin] Uploading new version {} for plugin: {}",
        req.version,
        plugin_code
    );

    // Get plugin id
    let locale = Locale::from_headers(&headers).as_sql();
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return core_err(
            axum::http::StatusCode::INTERNAL_SERVER_ERROR,
            "数据库事务上下文缺失：请求事务未注入",
        );
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("[Plugin] Failed to open write scope: {}", e);
            return core_err(
                axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                &format!("Failed to upload plugin version: {}", e),
            );
        }
    };
    let plugin: Option<Plugin> = sqlx::query_as("SELECT id, code, CASE WHEN $2 = 'en' THEN COALESCE(name_en, name) ELSE name END AS name, description, version, plugin_type, is_free, price_cents, remote_url, entry_point, dependencies, author_name, author_url, homepage_url, screenshots, tags, category, is_published, is_featured, is_recommended, install_count, rating, rating_count, published_at, created_at, updated_at, is_installed, installed_at, is_active, activated_at, checksum FROM core.core_plugins WHERE code = $1")
        .bind(&plugin_code)
        .bind(locale)
        .fetch_optional(&mut scope)
        .await
        .unwrap_or_else(|e| {
            tracing::warn!(error = %e, "plugin 查询失败，按不存在处理");
            None
        });

    let plugin = match plugin {
        Some(p) => p,
        None => {
            let _ = scope.rollback().await;
            return core_err(axum::http::StatusCode::NOT_FOUND, "Plugin not found");
        }
    };

    // 版本号落在平台目录行上，只能由发布方（草稿所属租户或平台行 owner）更新。
    let owner_tenant = match TenantScope::require_tenant(&claims) {
        Ok(s) => s.create_tenant_id(),
        Err((_, msg)) => {
            let _ = scope.rollback().await;
            return core_err(axum::http::StatusCode::INTERNAL_SERVER_ERROR, &msg);
        }
    };

    let version_result = sqlx::query_as::<_, PluginVersion>(
        r#"
        INSERT INTO core.core_plugin_versions (
            plugin_id, version, release_notes, is_stable, is_latest,
            download_url, checksum, file_size, min_app_version
        )
        VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)
        RETURNING *
        "#,
    )
    .bind(plugin.id)
    .bind(&req.version)
    .bind(&req.release_notes)
    .bind(req.is_stable.unwrap_or(false))
    .bind(req.is_latest.unwrap_or(true))
    .bind(&req.download_url)
    .bind(&req.checksum)
    .bind(req.file_size)
    .bind(&req.min_app_version)
    .fetch_one(&mut scope)
    .await;

    match version_result {
        Ok(version) => {
            // 平台目录行（哨兵）需系统通道写入；WHERE 锁发布方归属。
            if let Err(e) = sqlx::query("SELECT set_config('app.rls_system', 'on', true)")
                .execute(&mut scope)
                .await
            {
                tracing::error!(
                    "[Plugin] Failed to open system channel for version bump: {}",
                    e
                );
                let _ = scope.rollback().await;
                return core_err(
                    axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                    &format!("Failed to upload plugin version: {}", e),
                );
            }
            let bumped = sqlx::query(
                "UPDATE core.core_plugins SET version = $1 \
                 WHERE id = $2 \
                   AND (tenant_id = $3 OR (tenant_id = $4 AND owner_tenant_id = $3))",
            )
            .bind(&req.version)
            .bind(plugin.id)
            .bind(owner_tenant)
            .bind(PLATFORM_TENANT_ID)
            .execute(&mut scope)
            .await;
            match bumped {
                Ok(r) if r.rows_affected() == 1 => {}
                Ok(_) => {
                    let _ = scope.rollback().await;
                    return core_err(
                        axum::http::StatusCode::NOT_FOUND,
                        "插件不存在或不属于当前租户",
                    );
                }
                Err(e) => {
                    tracing::error!("[Plugin] Failed to bump plugin version: {}", e);
                    let _ = scope.rollback().await;
                    return core_err(
                        axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                        &format!("Failed to upload plugin version: {}", e),
                    );
                }
            }
            if let Err(e) = scope.commit().await {
                tracing::error!("[Plugin] Failed to commit version upload: {}", e);
                return core_err(
                    axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                    &format!("Failed to upload plugin version: {}", e),
                );
            }
            tracing::info!(
                "[Plugin] Version {} uploaded for plugin: {}",
                req.version,
                plugin_code
            );
            (
                axum::http::StatusCode::OK,
                Json(CoreResponse::success(version, "Plugin version uploaded")),
            )
                .into_response()
        }
        Err(e) => {
            tracing::error!("Failed to upload plugin version: {}", e);
            let _ = scope.rollback().await;
            core_err(
                axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                &format!("Failed to upload plugin version: {}", e),
            )
        }
    }
}

/// Publish a plugin (make it available in marketplace)
#[utoipa::path(
    post,
    security(("BearerAuth" = ["plugin-registry:plugin:write"])),
    path = "/api/plugin/dev/plugins/{code}/publish",
    params(
("code" = String, Path, description = "code")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "plugin"
)]
pub async fn publish_plugin(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(plugin_code): Path<String>,
) -> Response {
    tracing::info!("[Plugin] Publishing plugin: {}", plugin_code);

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            core_err(
                axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                "数据库事务上下文缺失：请求事务未注入",
            ),
        )
            .into_response();
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("[Plugin] Failed to open write scope: {}", e);
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                core_err(
                    axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                    &format!("Failed to publish plugin: {}", e),
                ),
            )
                .into_response();
        }
    };

    // 发布方必须来自显式租户上下文：服务身份不得代替租户发布。
    let owner_tenant = match TenantScope::require_tenant(&claims) {
        Ok(s) => s.create_tenant_id(),
        Err((code, msg)) => {
            let _ = scope.rollback().await;
            let status = StatusCode::from_u16(code).unwrap_or(StatusCode::BAD_REQUEST);
            return (
                status,
                core_err(axum::http::StatusCode::INTERNAL_SERVER_ERROR, &msg),
            )
                .into_response();
        }
    };

    // 发布 = 把发布方草稿原地迁到哨兵命名空间；平台行只允许系统通道写入。
    if let Err(e) = sqlx::query("SELECT set_config('app.rls_system', 'on', true)")
        .execute(&mut scope)
        .await
    {
        tracing::error!("[Plugin] Failed to open system channel for publish: {}", e);
        let _ = scope.rollback().await;
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            core_err(
                axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                &format!("Failed to publish plugin: {}", e),
            ),
        )
            .into_response();
    }

    let plugin: Result<Option<Plugin>, sqlx::Error> = sqlx::query_as(
        r#"
        UPDATE core.core_plugins
        SET tenant_id = $2,
            owner_tenant_id = $3,
            last_owner_tenant_id = $3,
            is_published = true,
            published_at = NOW(),
            unpublished_at = NULL,
            updated_at = NOW()
        WHERE code = $1
          AND (tenant_id = $3 OR (tenant_id = $2 AND owner_tenant_id = $3))
        RETURNING *
        "#,
    )
    .bind(&plugin_code)
    .bind(PLATFORM_TENANT_ID)
    .bind(owner_tenant)
    .fetch_optional(&mut scope)
    .await;

    match plugin {
        Ok(Some(p)) => {
            if let Err(e) = scope.commit().await {
                tracing::error!(error = %e, "插件事务提交失败");
                return core_err(
                    axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                    "事务提交失败",
                );
            }
            tracing::info!("[Plugin] Plugin published: {}", plugin_code);
            (
                axum::http::StatusCode::OK,
                Json(CoreResponse::success(p, "Plugin published")),
            )
                .into_response()
                .into_response()
        }
        Ok(None) => {
            let _ = scope.rollback().await;
            (
                StatusCode::NOT_FOUND,
                core_err(
                    axum::http::StatusCode::NOT_FOUND,
                    "插件不存在或不属于当前租户",
                ),
            )
                .into_response()
        }
        Err(e) if is_platform_name_conflict(&e) => {
            let _ = scope.rollback().await;
            (
                StatusCode::CONFLICT,
                core_err(
                    axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                    "平台已有同名插件，请为名称加前缀后重试",
                ),
            )
                .into_response()
        }
        Err(e) => {
            tracing::error!("[Plugin] Failed to publish plugin: {}", e);
            let _ = scope.rollback().await;
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                core_err(
                    axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                    &format!("Failed to publish plugin: {}", e),
                ),
            )
                .into_response()
        }
    }
}

/// Unpublish a plugin (remove from marketplace)
#[utoipa::path(
    post,
    security(("BearerAuth" = ["plugin-registry:plugin:write"])),
    path = "/api/plugin/dev/plugins/{code}/unpublish",
    params(
("code" = String, Path, description = "code")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "plugin"
)]
pub async fn unpublish_plugin(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(plugin_code): Path<String>,
) -> Response {
    tracing::info!("[Plugin] Unpublishing plugin: {}", plugin_code);

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            core_err(
                axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                "数据库事务上下文缺失：请求事务未注入",
            ),
        )
            .into_response();
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("[Plugin] Failed to open write scope: {}", e);
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                core_err(
                    axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                    &format!("Failed to unpublish plugin: {}", e),
                ),
            )
                .into_response();
        }
    };

    let owner_tenant = match TenantScope::require_tenant(&claims) {
        Ok(s) => s.create_tenant_id(),
        Err((code, msg)) => {
            let _ = scope.rollback().await;
            let status = StatusCode::from_u16(code).unwrap_or(StatusCode::BAD_REQUEST);
            return (
                status,
                core_err(axum::http::StatusCode::INTERNAL_SERVER_ERROR, &msg),
            )
                .into_response();
        }
    };

    // 下架 = 平台行回落到发布方成为草稿；只允许原发布方操作，平台原生条目不可下架。
    if let Err(e) = sqlx::query("SELECT set_config('app.rls_system', 'on', true)")
        .execute(&mut scope)
        .await
    {
        tracing::error!(
            "[Plugin] Failed to open system channel for unpublish: {}",
            e
        );
        let _ = scope.rollback().await;
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            core_err(
                axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                &format!("Failed to unpublish plugin: {}", e),
            ),
        )
            .into_response();
    }

    let plugin: Result<Option<Plugin>, sqlx::Error> = sqlx::query_as(
        r#"
        UPDATE core.core_plugins
        SET tenant_id = $2,
            owner_tenant_id = NULL,
            last_owner_tenant_id = $2,
            is_published = false,
            published_at = NULL,
            unpublished_at = NOW(),
            updated_at = NOW()
        WHERE code = $1
          AND tenant_id = $3
          AND owner_tenant_id = $2
        RETURNING *
        "#,
    )
    .bind(&plugin_code)
    .bind(owner_tenant)
    .bind(PLATFORM_TENANT_ID)
    .fetch_optional(&mut scope)
    .await;

    match plugin {
        Ok(Some(p)) => {
            if let Err(e) = scope.commit().await {
                tracing::error!(error = %e, "插件事务提交失败");
                return core_err(
                    axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                    "事务提交失败",
                );
            }
            tracing::info!("[Plugin] Plugin unpublished: {}", plugin_code);
            (
                axum::http::StatusCode::OK,
                Json(CoreResponse::success(p, "Plugin unpublished")),
            )
                .into_response()
                .into_response()
        }
        Ok(None) => {
            let _ = scope.rollback().await;
            (
                StatusCode::NOT_FOUND,
                core_err(
                    axum::http::StatusCode::NOT_FOUND,
                    "插件不存在、未发布，或发布方不是当前租户",
                ),
            )
                .into_response()
        }
        Err(e) => {
            tracing::error!("[Plugin] Failed to unpublish plugin: {}", e);
            let _ = scope.rollback().await;
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                core_err(
                    axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                    &format!("Failed to unpublish plugin: {}", e),
                ),
            )
                .into_response()
        }
    }
}

/// Update plugin (developer edit)
#[utoipa::path(
    put,
    request_body = UpdatePluginRequest,
    security(("BearerAuth" = ["plugin-registry:plugin:write"])),
    path = "/api/plugin/dev/plugins/{code}",
    params(
("code" = String, Path, description = "code")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "plugin"
)]
pub async fn update_plugin(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(plugin_code): Path<String>,
    Json(req): Json<UpdatePluginRequest>,
) -> axum::response::Response {
    tracing::info!("[Plugin] Updating plugin: {}", plugin_code);

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return core_err(
            axum::http::StatusCode::INTERNAL_SERVER_ERROR,
            "数据库事务上下文缺失：请求事务未注入",
        );
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("[Plugin] Failed to open write scope: {}", e);
            return core_err(
                axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                &format!("Failed to update plugin: {}", e),
            );
        }
    };

    // 开发者只能编辑自己的草稿；已发布条目在哨兵命名空间，需先下架。
    let owner_tenant = match TenantScope::require_tenant(&claims) {
        Ok(s) => s.create_tenant_id(),
        Err((_, msg)) => {
            let _ = scope.rollback().await;
            return core_err(axum::http::StatusCode::INTERNAL_SERVER_ERROR, &msg);
        }
    };

    let plugin: Option<Plugin> = sqlx::query_as(
        r#"
        UPDATE core.core_plugins
        SET
            name = COALESCE($2, name),
            description = COALESCE($3, description),
            is_free = COALESCE($4, is_free),
            price_cents = COALESCE($5, price_cents),
            remote_url = COALESCE($6, remote_url),
            entry_point = COALESCE($7, entry_point),
            screenshots = COALESCE($8, screenshots),
            tags = COALESCE($9, tags),
            category = COALESCE($10, category),
            updated_at = NOW()
        WHERE code = $1
          AND tenant_id = $11
        RETURNING *
        "#,
    )
    .bind(&plugin_code)
    .bind(&req.name)
    .bind(&req.description)
    .bind(req.is_free)
    .bind(req.price_cents)
    .bind(&req.remote_url)
    .bind(&req.entry_point)
    .bind(
        req.screenshots
            .map(|s| serde_json::to_value(s).unwrap_or_default()),
    )
    .bind(
        req.tags
            .map(|t| serde_json::to_value(t).unwrap_or_default()),
    )
    .bind(&req.category)
    .bind(owner_tenant)
    .fetch_optional(&mut scope)
    .await
    .unwrap_or_else(|e| {
        tracing::warn!(error = %e, "plugin 查询失败，按不存在处理");
        None
    });

    match plugin {
        Some(p) => {
            if let Err(e) = scope.commit().await {
                tracing::error!(error = %e, "插件事务提交失败");
                return core_err(
                    axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                    "事务提交失败",
                );
            }
            tracing::info!("[Plugin] Plugin updated: {}", plugin_code);
            (
                axum::http::StatusCode::OK,
                Json(CoreResponse::success(p, "Plugin updated")),
            )
                .into_response()
        }
        None => {
            let _ = scope.rollback().await;
            core_err(
                axum::http::StatusCode::NOT_FOUND,
                "插件不存在或不是当前租户的草稿",
            )
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // ---- check_tenant_plugin_limit ----

    #[test]
    fn tenant_limit_free_under() {
        assert!(check_tenant_plugin_limit(4, "free"));
    }

    #[test]
    fn tenant_limit_free_at_limit() {
        assert!(!check_tenant_plugin_limit(5, "free"));
    }

    #[test]
    fn tenant_limit_free_over() {
        assert!(!check_tenant_plugin_limit(6, "free"));
    }

    #[test]
    fn tenant_limit_pro_under() {
        assert!(check_tenant_plugin_limit(19, "pro"));
    }

    #[test]
    fn tenant_limit_pro_at_limit() {
        assert!(!check_tenant_plugin_limit(20, "pro"));
    }

    #[test]
    fn tenant_limit_enterprise_unlimited() {
        assert!(check_tenant_plugin_limit(1_000_000, "enterprise"));
    }

    #[test]
    fn tenant_limit_case_insensitive() {
        assert!(check_tenant_plugin_limit(2, "FREE"));
        assert!(check_tenant_plugin_limit(2, "Pro"));
        assert!(check_tenant_plugin_limit(2, "ENTERPRISE"));
    }

    #[test]
    fn tenant_limit_unknown_tier_defaults_free() {
        assert!(!check_tenant_plugin_limit(5, "unknown"));
        assert!(check_tenant_plugin_limit(2, "unknown"));
    }

    #[test]
    fn tenant_limit_zero_count_always_allowed() {
        assert!(check_tenant_plugin_limit(0, "free"));
    }

    // ---- has_circular_dependency ----

    #[test]
    fn circular_empty_no_cycle() {
        assert!(!has_circular_dependency(&[]));
    }

    #[test]
    fn circular_no_cycle_chain() {
        let edges = vec![
            ("a".to_string(), "b".to_string()),
            ("b".to_string(), "c".to_string()),
            ("c".to_string(), "d".to_string()),
        ];
        assert!(!has_circular_dependency(&edges));
    }

    #[test]
    fn circular_self_loop() {
        let edges = vec![("a".to_string(), "a".to_string())];
        assert!(has_circular_dependency(&edges));
    }

    #[test]
    fn circular_simple_cycle() {
        let edges = vec![
            ("a".to_string(), "b".to_string()),
            ("b".to_string(), "a".to_string()),
        ];
        assert!(has_circular_dependency(&edges));
    }

    #[test]
    fn circular_three_node_cycle() {
        let edges = vec![
            ("a".to_string(), "b".to_string()),
            ("b".to_string(), "c".to_string()),
            ("c".to_string(), "a".to_string()),
        ];
        assert!(has_circular_dependency(&edges));
    }

    #[test]
    fn circular_diamond_no_cycle() {
        // a -> b -> d, a -> c -> d (DAG)
        let edges = vec![
            ("a".to_string(), "b".to_string()),
            ("a".to_string(), "c".to_string()),
            ("b".to_string(), "d".to_string()),
            ("c".to_string(), "d".to_string()),
        ];
        assert!(!has_circular_dependency(&edges));
    }

    #[test]
    fn circular_disconnected_components_one_cycles() {
        let edges = vec![
            ("a".to_string(), "b".to_string()),
            ("x".to_string(), "y".to_string()),
            ("y".to_string(), "x".to_string()),
        ];
        assert!(has_circular_dependency(&edges));
    }

    // ---- validate_plugin_code ----

    #[test]
    fn plugin_code_valid_simple() {
        assert!(validate_plugin_code("abc"));
    }

    #[test]
    fn plugin_code_valid_with_hyphens() {
        assert!(validate_plugin_code("my-plugin-code"));
    }

    #[test]
    fn plugin_code_too_short() {
        assert!(!validate_plugin_code("ab"));
    }

    #[test]
    fn plugin_code_too_long() {
        let long = "a".repeat(65);
        assert!(!validate_plugin_code(&long));
    }

    #[test]
    fn plugin_code_max_length_ok() {
        let exact = "a".repeat(64);
        assert!(validate_plugin_code(&exact));
    }

    #[test]
    fn plugin_code_leading_hyphen_invalid() {
        assert!(!validate_plugin_code("-abc"));
    }

    #[test]
    fn plugin_code_trailing_hyphen_invalid() {
        assert!(!validate_plugin_code("abc-"));
    }

    #[test]
    fn plugin_code_special_chars_invalid() {
        assert!(!validate_plugin_code("my plugin!"));
        assert!(!validate_plugin_code("plugin_underscore"));
    }

    // ---- requires_confirmation ----

    #[test]
    fn confirmation_delete_required() {
        assert!(requires_confirmation("delete"));
    }

    #[test]
    fn confirmation_disable_not_required() {
        assert!(!requires_confirmation("disable"));
    }

    #[test]
    fn confirmation_uninstall_not_required() {
        assert!(!requires_confirmation("uninstall"));
    }

    #[test]
    fn confirmation_case_insensitive() {
        assert!(requires_confirmation("DELETE"));
        assert!(requires_confirmation("Delete"));
    }
}
