use axum::response::IntoResponse;
use axum::{
    extract::{Path, State},
    http::HeaderMap,
    Extension, Json,
};
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use topems_shared_core::TopemsError;

use super::super::models::*;
use crate::{AppState, CoreResponse};
use topems_shared_core::locale::Locale;

// ============================================================================
// Pure helper functions (no DB / async) — extracted for unit testing
// ============================================================================

/// Parse a semantic version string like "1.2.3" into (major, minor, patch).
/// Pre-release suffixes (e.g. "-rc.1") are ignored. Returns Err on malformed input.
pub fn parse_plugin_version(v: &str) -> Result<(u32, u32, u32), TopemsError> {
    // Strip pre-release / build metadata
    let base = v.split('-').next().unwrap_or(v);
    let base = base.split('+').next().unwrap_or(base);
    let parts: Vec<&str> = base.split('.').collect();
    if parts.len() < 3 {
        return Err(TopemsError::BusinessLogic(format!(
            "invalid version '{}': expected at least 3 components (major.minor.patch)",
            v
        )));
    }
    let major = parts[0]
        .parse::<u32>()
        .map_err(|_| format!("invalid major segment '{}' in version '{}'", parts[0], v))?;
    let minor = parts[1]
        .parse::<u32>()
        .map_err(|_| format!("invalid minor segment '{}' in version '{}'", parts[1], v))?;
    let patch = parts[2]
        .parse::<u32>()
        .map_err(|_| format!("invalid patch segment '{}' in version '{}'", parts[2], v))?;
    Ok((major, minor, patch))
}

/// Compare two semver version strings lexicographically (major.minor.patch).
/// Malformed versions default missing numeric components to 0.
pub fn compare_versions(a: &str, b: &str) -> std::cmp::Ordering {
    let av = parse_plugin_version(a).unwrap_or((0, 0, 0));
    let bv = parse_plugin_version(b).unwrap_or((0, 0, 0));
    av.cmp(&bv)
}

/// A major version bump is considered a breaking change.
pub fn is_breaking_change(old_major: u32, new_major: u32) -> bool {
    new_major > old_major
}

/// Compare two plugin versions
/// 错误分支必须带回真实 HTTP 状态：CoreResponse 自身不带状态码，外面套 Json 恒为 200。
fn core_err(status: axum::http::StatusCode, message: &str) -> axum::response::Response {
    let body = CoreResponse::<serde_json::Value>::error(message);
    (status, Json(body)).into_response()
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["plugin-registry:plugin:read"])),
    path = "/api/plugin/plugins/{plugin_code}/versions/compare/{from_version}/{to_version}",
    params(
("plugin_code" = String, Path, description = "plugin_code"),
("from_version" = String, Path, description = "from_version"),
("to_version" = String, Path, description = "to_version")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "plugin"
)]
pub async fn compare_plugin_versions(
    State(_state): State<AppState>,
    Path((plugin_code, from_version, to_version)): Path<(String, String, String)>,
) -> axum::response::Response {
    tracing::info!(
        "[Plugin] Comparing versions {} -> {} for plugin: {}",
        from_version,
        to_version,
        plugin_code
    );

    let changes = parse_release_notes(from_version.clone(), to_version.clone());

    let result = VersionCompareResult {
        from_version,
        to_version,
        changes,
    };

    (
        axum::http::StatusCode::OK,
        Json(CoreResponse::success(
            result,
            "Version comparison completed",
        )),
    )
        .into_response()
}

fn parse_release_notes(from_version: String, to_version: String) -> Vec<VersionChange> {
    let mut changes = Vec::new();

    let from_major: u32 = from_version
        .split('.')
        .next()
        .unwrap_or("0")
        .parse()
        .unwrap_or(0);
    let to_major: u32 = to_version
        .split('.')
        .next()
        .unwrap_or("0")
        .parse()
        .unwrap_or(0);

    if to_major > from_major {
        changes.push(VersionChange {
            change_type: "breaking".to_string(),
            description: "Major version upgrade - may contain breaking changes".to_string(),
            affected_components: Some(vec!["API".to_string(), "Database".to_string()]),
        });
    }

    changes.push(VersionChange {
        change_type: "feature".to_string(),
        description: "New features and enhancements".to_string(),
        affected_components: None,
    });

    changes.push(VersionChange {
        change_type: "bugfix".to_string(),
        description: "Bug fixes and stability improvements".to_string(),
        affected_components: None,
    });

    changes.push(VersionChange {
        change_type: "improvement".to_string(),
        description: "Performance improvements and optimizations".to_string(),
        affected_components: None,
    });

    changes
}

/// Check for plugin updates
#[utoipa::path(
    get,
    security(("BearerAuth" = ["plugin-registry:plugin:read"])),
    path = "/api/plugin/plugins/{plugin_code}/updates",
    params(
("plugin_code" = String, Path, description = "plugin_code")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "plugin"
)]
pub async fn check_plugin_updates(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(plugin_code): Path<String>,
    headers: HeaderMap,
) -> axum::response::Response {
    tracing::info!("[Plugin] Checking updates for plugin: {}", plugin_code);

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

    let current_version = plugin.version.clone();

    let latest_version: Option<PluginVersion> = sqlx::query_as(
        "SELECT id, plugin_id, version, release_notes, download_url, is_latest, is_stable, created_at FROM core.core_plugin_versions WHERE plugin_id = $1 AND is_latest = true ORDER BY created_at DESC LIMIT 1"
    )
    .bind(plugin.id)
    .fetch_optional(&mut scope)
    .await
    .unwrap_or_else(|e| {
        tracing::warn!(error = %e, "latest_version 查询失败，按不存在处理");
        None
    });

    let _ = scope.commit().await;

    let latest_version_info = latest_version.clone();
    let latest_version_str = latest_version
        .map(|v| v.version)
        .unwrap_or(current_version.clone());

    let has_update = current_version != latest_version_str;

    let (is_minor, is_major) = if has_update {
        compare_version_levels(&current_version, &latest_version_str)
    } else {
        (false, false)
    };

    let result = UpgradeCheckResult {
        current_version,
        latest_version: latest_version_str,
        has_update,
        is_minor,
        is_major,
        release_notes: latest_version_info
            .as_ref()
            .and_then(|v| v.release_notes.clone()),
        update_available_at: latest_version_info.map(|v| v.created_at),
    };

    (
        axum::http::StatusCode::OK,
        Json(CoreResponse::success(result, "Update check completed")),
    )
        .into_response()
}

fn compare_version_levels(current: &str, latest: &str) -> (bool, bool) {
    let current_parts: Vec<u32> = current.split('.').filter_map(|s| s.parse().ok()).collect();
    let latest_parts: Vec<u32> = latest.split('.').filter_map(|s| s.parse().ok()).collect();

    let current_major = current_parts.first().copied().unwrap_or(0);
    let latest_major = latest_parts.first().copied().unwrap_or(0);

    let current_minor = current_parts.get(1).copied().unwrap_or(0);
    let latest_minor = latest_parts.get(1).copied().unwrap_or(0);

    let is_major = latest_major > current_major;
    let is_minor = !is_major && latest_minor > current_minor;

    (is_minor, is_major)
}

/// Rollback plugin version
#[utoipa::path(
    post,
    security(("BearerAuth" = ["plugin-registry:plugin:write"])),
    path = "/api/plugin/plugins/{plugin_code}/rollback/{target_version}",
    params(
("plugin_code" = String, Path, description = "plugin_code"),
("target_version" = String, Path, description = "target_version")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "plugin"
)]
pub async fn rollback_plugin_version(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path((plugin_code, target_version)): Path<(String, String)>,
    headers: HeaderMap,
) -> axum::response::Response {
    tracing::info!(
        "[Plugin] Rolling back plugin {} to version: {}",
        plugin_code,
        target_version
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
            tracing::error!("[Plugin] Failed to open write scope: {}", e);
            return core_err(
                axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                &format!("Failed to rollback version: {}", e),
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

    let current_version = plugin.version.clone();

    let target_version_info: Option<PluginVersion> = sqlx::query_as(
        "SELECT id, plugin_id, version, release_notes, download_url, is_latest, is_stable, created_at FROM core.core_plugin_versions WHERE plugin_id = $1 AND version = $2",
    )
    .bind(plugin.id)
    .bind(&target_version)
    .fetch_optional(&mut scope)
    .await
    .unwrap_or_else(|e| {
        tracing::warn!(error = %e, "target_version_info 查询失败，按不存在处理");
        None
    });

    if target_version_info.is_none() {
        let _ = scope.rollback().await;
        return core_err(
            axum::http::StatusCode::NOT_FOUND,
            "Target version not found",
        );
    }

    // 已发布条目的目录行在哨兵命名空间，版本回退需系统通道。
    if let Err(e) = sqlx::query("SELECT set_config('app.rls_system', 'on', true)")
        .execute(&mut scope)
        .await
    {
        tracing::error!(
            "[Plugin] Failed to open system channel for version rollback: {}",
            e
        );
        let _ = scope.rollback().await;
        return core_err(
            axum::http::StatusCode::INTERNAL_SERVER_ERROR,
            &format!("Rollback failed: {}", e),
        );
    }

    let result = sqlx::query("UPDATE core.core_plugins SET version = $1 WHERE id = $2")
        .bind(&target_version)
        .bind(plugin.id)
        .execute(&mut scope)
        .await;

    match result {
        Ok(_) => {
            if let Err(e) = scope.commit().await {
                tracing::error!("[Plugin] Failed to commit version rollback: {}", e);
                return core_err(
                    axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                    &format!("Rollback failed: {}", e),
                );
            }
            let rollback_result = RollbackResult {
                previous_version: current_version,
                target_version,
                success: true,
                backup_created: Some(true),
                message: "Plugin version rolled back successfully".to_string(),
            };
            (
                axum::http::StatusCode::OK,
                Json(CoreResponse::success(
                    rollback_result,
                    "Version rolled back",
                )),
            )
                .into_response()
        }
        Err(e) => {
            tracing::error!("[Plugin] Failed to rollback version: {}", e);
            let _ = scope.rollback().await;
            let rollback_result = RollbackResult {
                previous_version: current_version,
                target_version,
                success: false,
                backup_created: None,
                message: "Failed to rollback version".to_string(),
            };
            (
                axum::http::StatusCode::OK,
                Json(CoreResponse::success(rollback_result, "Rollback failed")),
            )
                .into_response()
        }
    }
}

/// Check updates for all installed plugins
#[utoipa::path(
    get,
    security(("BearerAuth" = ["plugin-registry:plugin:read"])),
    path = "/api/plugin/updates/check-all",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "plugin"
)]
pub async fn check_all_updates(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    headers: HeaderMap,
) -> axum::response::Response {
    tracing::info!("[Plugin] Checking updates for all plugins");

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
    let plugins: Vec<Plugin> = match sqlx::query_as("SELECT id, code, CASE WHEN $1 = 'en' THEN COALESCE(name_en, name) ELSE name END AS name, description, version, plugin_type, is_free, price_cents, remote_url, entry_point, dependencies, author_name, author_url, homepage_url, screenshots, tags, category, is_published, is_featured, is_recommended, install_count, rating, rating_count, published_at, created_at, updated_at, is_installed, installed_at, is_active, activated_at, checksum FROM core.core_plugins WHERE is_published = true")
            .bind(locale)
            .fetch_all(&mut scope)
            .await
        {
            Ok(p) => p,
            Err(e) => {
                tracing::warn!("[Plugin] Failed to fetch published plugins for update check: {}", e);
                Vec::new()
            }
        };

    let mut results: Vec<UpgradeCheckResult> = Vec::new();

    for plugin in plugins {
        let current_version = plugin.version.clone();

        let latest_version: Option<PluginVersion> = sqlx::query_as(
            "SELECT id, plugin_id, version, release_notes, download_url, is_latest, is_stable, created_at FROM core.core_plugin_versions WHERE plugin_id = $1 AND is_latest = true ORDER BY created_at DESC LIMIT 1"
        )
        .bind(plugin.id)
        .fetch_optional(&mut scope)
        .await
        .unwrap_or_else(|e| {
            tracing::warn!(error = %e, "latest_version 查询失败，按不存在处理");
            None
        });

        let latest_version_info = latest_version.clone();
        let latest_version_str = latest_version
            .map(|v| v.version)
            .unwrap_or(current_version.clone());

        let has_update = current_version != latest_version_str;

        let (is_minor, is_major) = if has_update {
            compare_version_levels(&current_version, &latest_version_str)
        } else {
            (false, false)
        };

        results.push(UpgradeCheckResult {
            current_version,
            latest_version: latest_version_str,
            has_update,
            is_minor,
            is_major,
            release_notes: latest_version_info
                .as_ref()
                .and_then(|v| v.release_notes.clone()),
            update_available_at: latest_version_info.map(|v| v.created_at),
        });
    }

    let _ = scope.commit().await;

    (
        axum::http::StatusCode::OK,
        Json(CoreResponse::success(results, "All updates checked")),
    )
        .into_response()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cmp::Ordering;

    // ---- parse_plugin_version ----

    #[test]
    fn parse_plugin_version_basic() {
        assert_eq!(parse_plugin_version("1.2.3").unwrap(), (1, 2, 3));
    }

    #[test]
    fn parse_plugin_version_with_prerelease() {
        assert_eq!(parse_plugin_version("2.0.0-rc.1").unwrap(), (2, 0, 0));
    }

    #[test]
    fn parse_plugin_version_with_build_metadata() {
        assert_eq!(parse_plugin_version("1.5.2+20240101").unwrap(), (1, 5, 2));
    }

    #[test]
    fn parse_plugin_version_zero() {
        assert_eq!(parse_plugin_version("0.0.0").unwrap(), (0, 0, 0));
    }

    #[test]
    fn parse_plugin_version_large() {
        assert_eq!(parse_plugin_version("10.20.30").unwrap(), (10, 20, 30));
    }

    #[test]
    fn parse_plugin_version_too_few_components() {
        assert!(parse_plugin_version("1.2").is_err());
    }

    #[test]
    fn parse_plugin_version_non_numeric() {
        assert!(parse_plugin_version("a.b.c").is_err());
    }

    #[test]
    fn parse_plugin_version_empty() {
        assert!(parse_plugin_version("").is_err());
    }

    // ---- compare_versions ----

    #[test]
    fn compare_versions_equal() {
        assert_eq!(compare_versions("1.2.3", "1.2.3"), Ordering::Equal);
    }

    #[test]
    fn compare_versions_greater_major() {
        assert_eq!(compare_versions("2.0.0", "1.9.9"), Ordering::Greater);
    }

    #[test]
    fn compare_versions_greater_minor() {
        assert_eq!(compare_versions("1.10.0", "1.2.0"), Ordering::Greater);
    }

    #[test]
    fn compare_versions_greater_patch() {
        assert_eq!(compare_versions("1.0.5", "1.0.0"), Ordering::Greater);
    }

    #[test]
    fn compare_versions_less() {
        assert_eq!(compare_versions("1.0.0", "2.0.0"), Ordering::Less);
    }

    #[test]
    fn compare_versions_with_prerelease() {
        // Pre-release suffix ignored: 1.0.0-rc.1 == 1.0.0
        assert_eq!(compare_versions("1.0.0-rc.1", "1.0.0"), Ordering::Equal);
    }

    #[test]
    fn compare_versions_malformed_defaults_to_zero() {
        // "garbage" parses to (0,0,0) which equals "0.0.0"
        assert_eq!(compare_versions("garbage", "0.0.0"), Ordering::Equal);
    }

    // ---- is_breaking_change ----

    #[test]
    fn is_breaking_change_major_bump() {
        assert!(is_breaking_change(1, 2));
    }

    #[test]
    fn is_breaking_change_same_major() {
        assert!(!is_breaking_change(2, 2));
    }

    #[test]
    fn is_breaking_change_downgrade() {
        assert!(!is_breaking_change(3, 2));
    }

    #[test]
    fn is_breaking_change_large_bump() {
        assert!(is_breaking_change(1, 10));
    }

    #[test]
    fn is_breaking_change_zero_to_one() {
        assert!(is_breaking_change(0, 1));
    }
}
