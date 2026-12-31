use axum::{
    extract::{Path, State},
    http::StatusCode,
    Json,
};

use super::super::models::*;
use crate::{AppState, CoreResponse};

// ============================================================================
// Pure helper functions (no DB / async) — extracted for unit testing
// ============================================================================

/// Allowed plugin status transitions:
///   draft       -> review, draft
///   review      -> published, draft
///   published   -> deprecated, review
///   deprecated  -> archived, published
///   archived    -> (terminal)
/// Same-state transitions (e.g. published -> published) are allowed as no-ops.
pub fn is_valid_plugin_transition(from: &str, to: &str) -> bool {
    if from == to {
        return true;
    }
    matches!(
        (from, to),
        ("draft", "review")
            | ("review", "published")
            | ("review", "draft")
            | ("published", "deprecated")
            | ("published", "review")
            | ("deprecated", "archived")
            | ("deprecated", "published")
    )
}

/// Check whether a plugin version is compatible with a platform version,
/// given a minimum supported platform version. The plugin's `min_app_version`
/// (here `plugin_version`) must be >= `min_supported`, and the actual
/// `platform_version` must be >= `min_supported`.
pub fn is_plugin_compatible(
    plugin_version: &str,
    platform_version: &str,
    min_supported: &str,
) -> bool {
    let pv = parse_semver(plugin_version);
    let plat = parse_semver(platform_version);
    let min = parse_semver(min_supported);

    // Platform must meet the minimum supported version
    plat >= min && pv >= min
}

/// Helper: parse "major.minor.patch" into a tuple, defaulting to (0,0,0).
fn parse_semver(v: &str) -> (u32, u32, u32) {
    let base = v.split('-').next().unwrap_or(v);
    let mut parts = base.split('.');
    let major = parts.next().and_then(|s| s.parse().ok()).unwrap_or(0);
    let minor = parts.next().and_then(|s| s.parse().ok()).unwrap_or(0);
    let patch = parts.next().and_then(|s| s.parse().ok()).unwrap_or(0);
    (major, minor, patch)
}

/// Check whether an upgrade type (e.g. "major", "minor", "patch") is allowed
/// by the schedule's allowed_upgrade_types list.
pub fn is_upgrade_type_allowed(allowed: &[String], upgrade_type: &str) -> bool {
    allowed.iter().any(|t| t.eq_ignore_ascii_case(upgrade_type))
}

/// Compute the effective priority for a queue item, lower number = higher priority.
/// Unknown/empty values default to 5 (normal).
pub fn normalize_priority(priority: i32) -> i32 {
    if priority < 1 {
        1
    } else if priority > 10 {
        10
    } else {
        priority
    }
}

/// Get upgrade schedule for a plugin
#[utoipa::path(
    get,
    security(("BearerAuth" = ["plugin-registry:plugin:read"])),
    path = "/api/plugin/plugins/{plugin_code}/upgrade-schedule",
    params(
("plugin_code" = String, Path, description = "plugin_code")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 501, description = "尚未实现：插件自动化升级（升级计划查询）尚未启用"),
        (status = 500, description = "Internal server error")
    ),
    tag = "plugin"
)]
pub async fn get_upgrade_schedule(
    State(_state): State<AppState>,
    Path(plugin_code): Path<String>,
) -> (StatusCode, Json<CoreResponse<UpgradeSchedule>>) {
    tracing::warn!("[Plugin] 升级计划查询尚未实现：plugin={}", plugin_code);
    (
        StatusCode::NOT_IMPLEMENTED,
        Json(CoreResponse::error(
            "尚未实现：插件自动化升级（升级计划查询）尚未启用",
        )),
    )
}

/// Configure upgrade schedule
#[utoipa::path(
    put,
    request_body = UpgradeScheduleRequest,
    security(("BearerAuth" = ["plugin-registry:plugin:write"])),
    path = "/api/plugin/plugins/{plugin_code}/upgrade-schedule",
    params(
("plugin_code" = String, Path, description = "plugin_code")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 501, description = "尚未实现：插件自动化升级（升级计划配置）尚未启用"),
        (status = 500, description = "Internal server error")
    ),
    tag = "plugin"
)]
pub async fn configure_upgrade_schedule(
    State(_state): State<AppState>,
    Path(plugin_code): Path<String>,
    Json(_req): Json<UpgradeScheduleRequest>,
) -> (StatusCode, Json<CoreResponse<UpgradeSchedule>>) {
    tracing::warn!("[Plugin] 升级计划配置尚未实现：plugin={}", plugin_code);
    (
        StatusCode::NOT_IMPLEMENTED,
        Json(CoreResponse::error(
            "尚未实现：插件自动化升级（升级计划配置）尚未启用",
        )),
    )
}

/// Get upgrade queue
#[utoipa::path(
    get,
    security(("BearerAuth" = ["plugin-registry:plugin:read"])),
    path = "/api/plugin/upgrade/queue",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 501, description = "尚未实现：插件自动化升级（升级队列）尚未启用"),
        (status = 500, description = "Internal server error")
    ),
    tag = "plugin"
)]
pub async fn get_upgrade_queue(
    State(_state): State<AppState>,
) -> (StatusCode, Json<CoreResponse<Vec<UpgradeQueueItem>>>) {
    tracing::warn!("[Plugin] 升级队列查询尚未实现");
    (
        StatusCode::NOT_IMPLEMENTED,
        Json(CoreResponse::error(
            "尚未实现：插件自动化升级（升级队列）尚未启用",
        )),
    )
}

/// Add to upgrade queue
#[utoipa::path(
    post,
    request_body(content = Object, description = "任意 JSON 请求体"),
    security(("BearerAuth" = ["plugin-registry:plugin:write"])),
    path = "/api/plugin/upgrade/queue",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 501, description = "尚未实现：插件自动化升级（升级队列入队）尚未启用"),
        (status = 500, description = "Internal server error")
    ),
    tag = "plugin"
)]
#[allow(clippy::as_conversions, clippy::cast_possible_truncation)]
pub async fn add_to_upgrade_queue(
    State(_state): State<AppState>,
    Json(_req): Json<serde_json::Value>,
) -> (StatusCode, Json<CoreResponse<UpgradeQueueItem>>) {
    tracing::warn!("[Plugin] 升级队列入队尚未实现");
    (
        StatusCode::NOT_IMPLEMENTED,
        Json(CoreResponse::error(
            "尚未实现：插件自动化升级（升级队列入队）尚未启用",
        )),
    )
}

/// Cancel queued upgrade
#[utoipa::path(
    post,
    security(("BearerAuth" = ["plugin-registry:plugin:write"])),
    path = "/api/plugin/upgrade/queue/{item_id}",
    params(
("item_id" = String, Path, description = "item_id")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 501, description = "尚未实现：插件自动化升级（队列取消）尚未启用"),
        (status = 500, description = "Internal server error")
    ),
    tag = "plugin"
)]
pub async fn cancel_upgrade_queue_item(
    State(_state): State<AppState>,
    Path(item_id): Path<uuid::Uuid>,
) -> (StatusCode, Json<CoreResponse<serde_json::Value>>) {
    tracing::warn!("[Plugin] 队列取消尚未实现：item={}", item_id);
    (
        StatusCode::NOT_IMPLEMENTED,
        Json(CoreResponse::error(
            "尚未实现：插件自动化升级（队列取消）尚未启用",
        )),
    )
}

/// Batch upgrade
#[utoipa::path(
    post,
    request_body = BatchUpgradeRequest,
    security(("BearerAuth" = ["plugin-registry:plugin:write"])),
    path = "/api/plugin/upgrade/batch",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 501, description = "尚未实现：插件自动化升级（批量升级）尚未启用"),
        (status = 500, description = "Internal server error")
    ),
    tag = "plugin"
)]
#[allow(
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap
)]
pub async fn batch_upgrade(
    State(_state): State<AppState>,
    Json(req): Json<BatchUpgradeRequest>,
) -> (StatusCode, Json<CoreResponse<BatchUpgradeResult>>) {
    tracing::warn!(
        "[Plugin] 批量升级尚未实现：目标插件 {} 个",
        req.plugins.len()
    );
    (
        StatusCode::NOT_IMPLEMENTED,
        Json(CoreResponse::error(
            "尚未实现：插件自动化升级（批量升级）尚未启用",
        )),
    )
}

/// Get upgrade history
#[utoipa::path(
    get,
    security(("BearerAuth" = ["plugin-registry:plugin:read"])),
    path = "/api/plugin/plugins/{plugin_code}/upgrade-history",
    params(
("plugin_code" = String, Path, description = "plugin_code")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 501, description = "尚未实现：插件自动化升级（升级历史）尚未启用"),
        (status = 500, description = "Internal server error")
    ),
    tag = "plugin"
)]
pub async fn get_upgrade_history(
    State(_state): State<AppState>,
    Path(plugin_code): Path<String>,
) -> (StatusCode, Json<CoreResponse<Vec<UpgradeHistory>>>) {
    tracing::warn!("[Plugin] 升级历史查询尚未实现：plugin={}", plugin_code);
    (
        StatusCode::NOT_IMPLEMENTED,
        Json(CoreResponse::error(
            "尚未实现：插件自动化升级（升级历史）尚未启用",
        )),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    // ---- is_valid_plugin_transition ----

    #[test]
    fn transition_same_state_allowed() {
        assert!(is_valid_plugin_transition("draft", "draft"));
        assert!(is_valid_plugin_transition("published", "published"));
    }

    #[test]
    fn transition_draft_to_review() {
        assert!(is_valid_plugin_transition("draft", "review"));
    }

    #[test]
    fn transition_review_to_published() {
        assert!(is_valid_plugin_transition("review", "published"));
    }

    #[test]
    fn transition_review_to_draft_reject() {
        assert!(is_valid_plugin_transition("review", "draft"));
    }

    #[test]
    fn transition_published_to_deprecated() {
        assert!(is_valid_plugin_transition("published", "deprecated"));
    }

    #[test]
    fn transition_deprecated_to_archived() {
        assert!(is_valid_plugin_transition("deprecated", "archived"));
    }

    #[test]
    fn transition_draft_to_published_rejected() {
        // Cannot skip the review step
        assert!(!is_valid_plugin_transition("draft", "published"));
    }

    #[test]
    fn transition_archived_to_anything_rejected() {
        // Archived is terminal (except to itself)
        assert!(!is_valid_plugin_transition("archived", "published"));
        assert!(!is_valid_plugin_transition("archived", "draft"));
    }

    #[test]
    fn transition_unknown_states_rejected() {
        assert!(!is_valid_plugin_transition("unknown", "draft"));
        assert!(!is_valid_plugin_transition("draft", "unknown"));
    }

    // ---- is_plugin_compatible ----

    #[test]
    fn compatible_when_platform_meets_minimum() {
        assert!(is_plugin_compatible("1.0.0", "2.0.0", "1.0.0"));
    }

    #[test]
    fn incompatible_when_platform_below_minimum() {
        assert!(!is_plugin_compatible("1.0.0", "0.9.0", "1.0.0"));
    }

    #[test]
    fn incompatible_when_plugin_below_minimum() {
        assert!(!is_plugin_compatible("0.9.0", "2.0.0", "1.0.0"));
    }

    #[test]
    fn compatible_exact_minimum() {
        assert!(is_plugin_compatible("1.0.0", "1.0.0", "1.0.0"));
    }

    #[test]
    fn compatible_higher_versions() {
        assert!(is_plugin_compatible("1.5.0", "3.2.1", "1.0.0"));
    }

    #[test]
    fn compatible_with_prerelease_platform() {
        // Pre-release suffix ignored: "2.0.0-rc.1" parses to (2,0,0)
        assert!(is_plugin_compatible("1.0.0", "2.0.0-rc.1", "1.0.0"));
    }

    // ---- is_upgrade_type_allowed ----

    #[test]
    fn upgrade_type_allowed_case_insensitive() {
        let allowed = vec!["minor".to_string(), "patch".to_string()];
        assert!(is_upgrade_type_allowed(&allowed, "MINOR"));
        assert!(is_upgrade_type_allowed(&allowed, "patch"));
    }

    #[test]
    fn upgrade_type_not_in_list() {
        let allowed = vec!["minor".to_string(), "patch".to_string()];
        assert!(!is_upgrade_type_allowed(&allowed, "major"));
    }

    #[test]
    fn upgrade_type_empty_list() {
        assert!(!is_upgrade_type_allowed(&[], "minor"));
    }

    // ---- normalize_priority ----

    #[test]
    fn normalize_priority_normal() {
        assert_eq!(normalize_priority(5), 5);
    }

    #[test]
    fn normalize_priority_too_low() {
        assert_eq!(normalize_priority(-3), 1);
        assert_eq!(normalize_priority(0), 1);
    }

    #[test]
    fn normalize_priority_too_high() {
        assert_eq!(normalize_priority(99), 10);
    }

    #[test]
    fn normalize_priority_boundaries() {
        assert_eq!(normalize_priority(1), 1);
        assert_eq!(normalize_priority(10), 10);
    }
}
