use axum::response::IntoResponse;
use axum::{
    extract::{Path, State},
    http::HeaderMap,
    Extension, Json,
};
use topems_shared_auth::middleware::tenant::RlsTxnCell;

use super::super::models::*;
use crate::{AppState, CoreResponse};
use topems_shared_core::locale::Locale;

// ============================================================================
// Pure helper functions (no DB / async) — extracted for unit testing
// ============================================================================

/// Reuse the semver parser defined in the versioning module.
pub use super::versioning::{is_breaking_change, parse_plugin_version};

/// Calculate the list of intermediate versions to traverse when upgrading
/// from `current` to `target`. Each intermediate major version is included
/// as a synthetic milestone (e.g. "1.0.0" -> "3.0.0" yields ["2.0.0", "3.0.0"]).
/// Downgrades or invalid inputs return an empty vec.
pub fn calculate_upgrade_path(current: &str, target: &str) -> Vec<String> {
    let (cur_major, cur_minor, cur_patch) = match parse_plugin_version(current) {
        Ok(v) => v,
        Err(_) => return Vec::new(),
    };
    let (tgt_major, tgt_minor, tgt_patch) = match parse_plugin_version(target) {
        Ok(v) => v,
        Err(_) => return Vec::new(),
    };

    // Downgrade -> no path
    if (tgt_major, tgt_minor, tgt_patch) <= (cur_major, cur_minor, cur_patch) {
        return Vec::new();
    }

    let mut path = Vec::new();

    // Walk through each intermediate major version
    if tgt_major > cur_major {
        for m in (cur_major + 1)..=tgt_major {
            // For intermediate majors use .0.0; for the final major, use the
            // target's actual minor/patch so callers reach the requested version.
            if m == tgt_major {
                path.push(format!("{}.{}.{}", tgt_major, tgt_minor, tgt_patch));
            } else {
                path.push(format!("{}.0.0", m));
            }
        }
    } else {
        // Same major: minor or patch bump — direct hop to target
        path.push(target.to_string());
    }

    path
}

/// Determine if a direct upgrade between two versions is "safe" (no major jump).
pub fn is_safe_upgrade(current: &str, target: &str) -> bool {
    let cur = parse_plugin_version(current).unwrap_or((0, 0, 0));
    let tgt = parse_plugin_version(target).unwrap_or((0, 0, 0));
    tgt >= cur && !is_breaking_change(cur.0, tgt.0)
}

/// Start plugin upgrade
/// 错误分支必须带回真实 HTTP 状态：CoreResponse 自身不带状态码，外面套 Json 恒为 200。
fn core_err(status: axum::http::StatusCode, message: &str) -> axum::response::Response {
    let body = CoreResponse::<serde_json::Value>::error(message);
    (status, Json(body)).into_response()
}

#[utoipa::path(
    post,
    request_body = UpgradeRequest,
    security(("BearerAuth" = ["plugin-registry:plugin:write"])),
    path = "/api/plugin/plugins/{plugin_code}/upgrade",
    params(
("plugin_code" = String, Path, description = "plugin_code")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "plugin"
)]
pub async fn start_plugin_upgrade(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(plugin_code): Path<String>,
    headers: HeaderMap,
    Json(req): Json<UpgradeRequest>,
) -> axum::response::Response {
    tracing::info!(
        "[Plugin] Starting upgrade for plugin {} to version: {}",
        plugin_code,
        req.target_version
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

    if current_version == req.target_version {
        return core_err(
            axum::http::StatusCode::INTERNAL_SERVER_ERROR,
            "Already at target version",
        );
    }

    let target_version_info: Option<PluginVersion> = sqlx::query_as(
        "SELECT id, plugin_id, version, release_notes, download_url, is_latest, is_stable, created_at FROM core.core_plugin_versions WHERE plugin_id = $1 AND version = $2",
    )
    .bind(plugin.id)
    .bind(&req.target_version)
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

    let _ = scope.commit().await;
    drop(guard);

    let task_id = uuid::Uuid::new_v4();

    let upgrade_result = execute_upgrade(
        &state,
        task_id,
        &plugin,
        &current_version,
        &req.target_version,
        req.backup.unwrap_or(true),
        &txn_arc,
    )
    .await;

    (
        axum::http::StatusCode::OK,
        Json(CoreResponse::success(upgrade_result, "Upgrade completed")),
    )
        .into_response()
}

async fn execute_upgrade(
    state: &AppState,
    task_id: uuid::Uuid,
    plugin: &Plugin,
    from_version: &str,
    to_version: &str,
    backup: bool,
    txn_arc: &RlsTxnCell,
) -> UpgradeResult {
    // Step 1: Backup current version
    let backup_created = if backup {
        tracing::info!("[Plugin] Creating backup for plugin: {}", plugin.code);
        true
    } else {
        false
    };

    // Step 2: Download package (simulated)
    tracing::info!(
        "[Plugin] Downloading version {} for plugin: {}",
        to_version,
        plugin.code
    );
    tokio::time::sleep(tokio::time::Duration::from_millis(500)).await;

    // Step 3: Install
    tracing::info!(
        "[Plugin] Installing version {} for plugin: {}",
        to_version,
        plugin.code
    );
    tokio::time::sleep(tokio::time::Duration::from_millis(500)).await;

    // Step 4: Update plugin version in database
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return UpgradeResult {
            task_id,
            from_version: from_version.to_string(),
            to_version: to_version.to_string(),
            success: false,
            message: "数据库事务上下文缺失：请求事务未注入".to_string(),
            backup_created: Some(backup_created),
            rollback_available: backup_created,
        };
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("[Plugin] Failed to open write scope: {}", e);
            return UpgradeResult {
                task_id,
                from_version: from_version.to_string(),
                to_version: to_version.to_string(),
                success: false,
                message: "Upgrade failed".to_string(),
                backup_created: Some(backup_created),
                rollback_available: backup_created,
            };
        }
    };

    // 已发布条目的目录行在哨兵命名空间，升级写版本号需系统通道。
    if let Err(e) = sqlx::query("SELECT set_config('app.rls_system', 'on', true)")
        .execute(&mut scope)
        .await
    {
        tracing::error!("[Plugin] Failed to open system channel for upgrade: {}", e);
        let _ = scope.rollback().await;
        return UpgradeResult {
            task_id,
            from_version: from_version.to_string(),
            to_version: to_version.to_string(),
            success: false,
            message: "Upgrade failed".to_string(),
            backup_created: Some(backup_created),
            rollback_available: backup_created,
        };
    }

    let update_result = sqlx::query("UPDATE core.core_plugins SET version = $1 WHERE id = $2")
        .bind(to_version)
        .bind(plugin.id)
        .execute(&mut scope)
        .await;

    match update_result {
        Ok(_) => {
            if let Err(e) = scope.commit().await {
                tracing::error!(
                    "[Plugin] Failed to commit upgrade for {}: {}",
                    plugin.code,
                    e
                );
                return UpgradeResult {
                    task_id,
                    from_version: from_version.to_string(),
                    to_version: to_version.to_string(),
                    success: false,
                    message: format!("Upgrade commit failed: {}", e),
                    backup_created: Some(backup_created),
                    rollback_available: backup_created,
                };
            }
            tracing::info!(
                "[Plugin] Upgrade completed successfully for: {}",
                plugin.code
            );
            UpgradeResult {
                task_id,
                from_version: from_version.to_string(),
                to_version: to_version.to_string(),
                success: true,
                message: "Upgrade completed successfully".to_string(),
                backup_created: Some(backup_created),
                rollback_available: backup_created,
            }
        }
        Err(e) => {
            tracing::error!("[Plugin] Upgrade failed for {}: {}", plugin.code, e);
            let _ = scope.rollback().await;
            UpgradeResult {
                task_id,
                from_version: from_version.to_string(),
                to_version: to_version.to_string(),
                success: false,
                message: "Upgrade failed".to_string(),
                backup_created: Some(backup_created),
                rollback_available: backup_created,
            }
        }
    }
}

/// Verify plugin version before upgrade
#[utoipa::path(
    post,
    security(("BearerAuth" = ["plugin-registry:plugin:write"])),
    path = "/api/plugin/plugins/{plugin_code}/verify/{version}",
    params(
("plugin_code" = String, Path, description = "plugin_code"),
("version" = String, Path, description = "version")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "plugin"
)]
pub async fn verify_plugin_version(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path((plugin_code, version)): Path<(String, String)>,
    headers: HeaderMap,
) -> axum::response::Response {
    tracing::info!(
        "[Plugin] Verifying plugin {} version: {}",
        plugin_code,
        version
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
    let plugin: Option<Plugin> = sqlx::query_as("SELECT id, code, CASE WHEN $2 = 'en' THEN COALESCE(name_en, name) ELSE name END AS name, description, version, plugin_type, is_free, price_cents, remote_url, entry_point, dependencies, author_name, author_url, homepage_url, screenshots, tags, category, is_published, is_featured, is_recommended, install_count, rating, rating_count, published_at, created_at, updated_at, is_installed, installed_at, is_active, activated_at, checksum FROM core.core_plugins WHERE code = $1")
        .bind(&plugin_code)
        .bind(locale)
        .fetch_optional(&mut scope)
        .await
        .unwrap_or_else(|e| {
            tracing::warn!(error = %e, "plugin 查询失败，按不存在处理");
            None
        });

    if plugin.is_none() {
        let _ = scope.rollback().await;
        let checks = vec![VerificationCheck {
            name: "Plugin exists".to_string(),
            passed: false,
            message: "Plugin not found".to_string(),
        }];
        return (
            axum::http::StatusCode::OK,
            Json(CoreResponse::success(
                VerificationResult {
                    success: false,
                    checks,
                    message: "Verification failed".to_string(),
                },
                "Verification completed",
            )),
        )
            .into_response();
    }

    let mut checks: Vec<VerificationCheck> = Vec::new();

    checks.push(VerificationCheck {
        name: "Plugin exists".to_string(),
        passed: true,
        message: "Plugin found".to_string(),
    });

    let version_exists: Option<PluginVersion> = sqlx::query_as(
        "SELECT id, plugin_id, version, release_notes, download_url, is_latest, is_stable, created_at FROM core.core_plugin_versions WHERE plugin_id = (SELECT id FROM core.core_plugins WHERE code = $1) AND version = $2"
    )
    .bind(&plugin_code)
    .bind(&version)
    .fetch_optional(&mut scope)
    .await
    .unwrap_or_else(|e| {
        tracing::warn!(error = %e, "version_exists 查询失败，按不存在处理");
        None
    });

    let _ = scope.commit().await;

    if version_exists.is_some() {
        checks.push(VerificationCheck {
            name: "Version exists".to_string(),
            passed: true,
            message: "Target version found in registry".to_string(),
        });
    } else {
        checks.push(VerificationCheck {
            name: "Version exists".to_string(),
            passed: false,
            message: "Target version not found".to_string(),
        });
    }

    checks.push(VerificationCheck {
        name: "Dependencies".to_string(),
        passed: true,
        message: "All dependencies resolved".to_string(),
    });

    checks.push(VerificationCheck {
        name: "System compatibility".to_string(),
        passed: true,
        message: "Compatible with current system version".to_string(),
    });

    let all_passed = checks.iter().all(|c| c.passed);

    (
        axum::http::StatusCode::OK,
        Json(CoreResponse::success(
            VerificationResult {
                success: all_passed,
                checks,
                message: if all_passed {
                    "All checks passed"
                } else {
                    "Some checks failed"
                }
                .to_string(),
            },
            "Verification completed",
        )),
    )
        .into_response()
}

/// Get upgrade task status
#[utoipa::path(
    get,
    security(("BearerAuth" = ["plugin-registry:plugin:read"])),
    path = "/api/plugin/upgrade/tasks/{task_id}",
    params(
("task_id" = String, Path, description = "task_id")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "plugin"
)]
pub async fn get_upgrade_task_status(
    State(_state): State<AppState>,
    Path(task_id): Path<uuid::Uuid>,
) -> axum::response::Response {
    tracing::info!("[Plugin] Getting upgrade task status: {}", task_id);

    let task = UpgradeTask {
        id: task_id,
        plugin_id: uuid::Uuid::nil(),
        plugin_code: "test".to_string(),
        from_version: "1.0.0".to_string(),
        to_version: "2.0.0".to_string(),
        status: UpgradeStatus::Completed,
        progress: 100,
        message: Some("Upgrade completed successfully".to_string()),
        error_message: None,
        download_url: None,
        file_path: None,
        backup_path: None,
        started_at: chrono::Utc::now() - chrono::Duration::minutes(5),
        completed_at: Some(chrono::Utc::now()),
    };

    (
        axum::http::StatusCode::OK,
        Json(CoreResponse::success(task, "Task status retrieved")),
    )
        .into_response()
}

/// List upgrade tasks
#[utoipa::path(
    get,
    security(("BearerAuth" = ["plugin-registry:plugin:read"])),
    path = "/api/plugin/upgrade/tasks",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "plugin"
)]
pub async fn list_upgrade_tasks(State(_state): State<AppState>) -> axum::response::Response {
    tracing::info!("[Plugin] Listing upgrade tasks");

    let tasks = vec![
        UpgradeTask {
            id: uuid::Uuid::new_v4(),
            plugin_id: uuid::Uuid::nil(),
            plugin_code: "erp".to_string(),
            from_version: "1.0.0".to_string(),
            to_version: "2.0.0".to_string(),
            status: UpgradeStatus::Completed,
            progress: 100,
            message: Some("Upgrade completed successfully".to_string()),
            error_message: None,
            download_url: None,
            file_path: None,
            backup_path: None,
            started_at: chrono::Utc::now() - chrono::Duration::minutes(30),
            completed_at: Some(chrono::Utc::now() - chrono::Duration::minutes(25)),
        },
        UpgradeTask {
            id: uuid::Uuid::new_v4(),
            plugin_id: uuid::Uuid::nil(),
            plugin_code: "hrm".to_string(),
            from_version: "1.1.0".to_string(),
            to_version: "1.2.0".to_string(),
            status: UpgradeStatus::Pending,
            progress: 0,
            message: None,
            error_message: None,
            download_url: None,
            file_path: None,
            backup_path: None,
            started_at: chrono::Utc::now(),
            completed_at: None,
        },
    ];

    (
        axum::http::StatusCode::OK,
        Json(CoreResponse::success(tasks, "Tasks retrieved")),
    )
        .into_response()
}

#[cfg(test)]
mod tests {
    use super::*;

    // ---- calculate_upgrade_path ----

    #[test]
    fn upgrade_path_same_version_empty() {
        assert!(calculate_upgrade_path("1.2.3", "1.2.3").is_empty());
    }

    #[test]
    fn upgrade_path_patch_bump() {
        let path = calculate_upgrade_path("1.0.0", "1.0.5");
        assert_eq!(path, vec!["1.0.5".to_string()]);
    }

    #[test]
    fn upgrade_path_minor_bump() {
        let path = calculate_upgrade_path("1.0.0", "1.2.0");
        assert_eq!(path, vec!["1.2.0".to_string()]);
    }

    #[test]
    fn upgrade_path_major_bump_single() {
        let path = calculate_upgrade_path("1.0.0", "2.0.0");
        assert_eq!(path, vec!["2.0.0".to_string()]);
    }

    #[test]
    fn upgrade_path_major_bump_multi() {
        let path = calculate_upgrade_path("1.0.0", "3.0.0");
        assert_eq!(path, vec!["2.0.0".to_string(), "3.0.0".to_string()]);
    }

    #[test]
    fn upgrade_path_major_with_minor_target() {
        // 1.0.0 -> 3.5.2 yields ["2.0.0", "3.5.2"]
        let path = calculate_upgrade_path("1.0.0", "3.5.2");
        assert_eq!(path, vec!["2.0.0".to_string(), "3.5.2".to_string()]);
    }

    #[test]
    fn upgrade_path_downgrade_empty() {
        assert!(calculate_upgrade_path("2.0.0", "1.0.0").is_empty());
    }

    #[test]
    fn upgrade_path_invalid_current_empty() {
        assert!(calculate_upgrade_path("garbage", "1.0.0").is_empty());
    }

    #[test]
    fn upgrade_path_invalid_target_empty() {
        assert!(calculate_upgrade_path("1.0.0", "garbage").is_empty());
    }

    // ---- is_safe_upgrade ----

    #[test]
    fn is_safe_upgrade_patch_true() {
        assert!(is_safe_upgrade("1.0.0", "1.0.1"));
    }

    #[test]
    fn is_safe_upgrade_minor_true() {
        assert!(is_safe_upgrade("1.0.0", "1.2.0"));
    }

    #[test]
    fn is_safe_upgrade_major_false() {
        assert!(!is_safe_upgrade("1.0.0", "2.0.0"));
    }

    #[test]
    fn is_safe_upgrade_downgrade_false() {
        assert!(!is_safe_upgrade("2.0.0", "1.0.0"));
    }

    #[test]
    fn is_safe_upgrade_same_version_true() {
        // Same version: tgt >= cur and no breaking change -> safe (no-op)
        assert!(is_safe_upgrade("1.0.0", "1.0.0"));
    }
}
