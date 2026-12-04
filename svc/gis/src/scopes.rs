//! gis 子域写门映射（B2-1b 第二十三批）。
//!
//! 切门前写门是 `require_module_write("gis")`——只认 `gis:write` / `gis:admin`。
//! 而源码里各个 handler 的 utoipa 注解一直在声明 `gis:device:read`、
//! `gis:warehouse:write`、`gis:pipeline:write`、`gis:marker:write` 这类细码，
//! 但 `shared/permission.rs` 只映射 gis:read / gis:write / gis:admin 三档，
//! 这些细码**在权限字典里根本不存在**，运行时零校验——注解是文档，不是门。
//!
//! 结果：持 `gis:write` 的人能同时改设备台账、仓库点位、管线、照片、地图标记、
//! 电子围栏、工厂底图与业务位置。
//!
//! 本映射把写门下沉到域，并把注解里已经在用的域命名落成真实码。未命中映射时
//! 退回模块级门（`has_module_write_permission`，即 `gis:write`），纯收紧。
//!
//! 域归属：`/locations`、`/business-locations` 归 business；`/spatial`、
//! `/geodata`、`/geojson`、`/import`、`/sync`、`/search` 归 geodata（空间数据
//! 与导入导出）；`/statistics` 归 dashboard。
//!
//! 映射约束（由 [`tests`] 棘轮锁住）：`src/**` 下每条 `.route("...")` 必须被
//! 某前缀覆盖或在豁免内；匹配按最长前缀且边界为 `/`。

/// 路径前缀 → 资源域（权限码中段，须与 `core_permissions` 真实码域一致）。
pub const WRITE_SCOPES: &[(&str, &str)] = &[
    // ── 设备与轨迹 ──────────────────────────────────────────────
    ("/devices", "device"),
    ("/device-locations", "device"),
    ("/device-tracks", "device"),
    // ── 仓库点位 ────────────────────────────────────────────────
    ("/warehouse-locations", "warehouse"),
    // ── 管线 ────────────────────────────────────────────────────
    ("/pipelines", "pipeline"),
    // ── 现场照片 ────────────────────────────────────────────────
    ("/location-photos", "photo"),
    // ── 地图标记 ────────────────────────────────────────────────
    ("/map-markers", "marker"),
    // ── 地图与工厂底图 ──────────────────────────────────────────
    ("/maps", "map"),
    ("/factory-maps", "factory_map"),
    // ── 电子围栏 ────────────────────────────────────────────────
    ("/fences", "geofence"),
    // ── 业务位置 ────────────────────────────────────────────────
    ("/locations", "business"),
    ("/business-locations", "business"),
    // ── 空间数据 / 导入导出 ─────────────────────────────────────
    ("/spatial", "geodata"),
    ("/geodata", "geodata"),
    ("/geojson", "geodata"),
    ("/import", "geodata"),
    ("/sync", "geodata"),
    ("/search", "geodata"),
    // ── 统计看板 ────────────────────────────────────────────────
    ("/statistics", "dashboard"),
];

/// 不参与子域写门判定的前缀：健康检查、指标、插件信息、OpenAPI、WebSocket 升级。
pub const EXEMPT_PREFIXES: &[&str] = &["/", "/health", "/metrics", "/api-docs", "/ws", "/api"];

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

    use super::{EXEMPT_PREFIXES, WRITE_SCOPES};
    use std::fs;
    use std::path::Path;

    fn matches_prefix(path: &str, prefix: &str) -> bool {
        path == prefix
            || (path.starts_with(prefix) && path.as_bytes().get(prefix.len()) == Some(&b'/'))
    }

    fn collect_routes(dir: &Path, out: &mut Vec<String>) {
        for entry in fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                collect_routes(&path, out);
                continue;
            }
            if path.extension().and_then(|e| e.to_str()) != Some("rs") {
                continue;
            }
            if path.file_name().and_then(|n| n.to_str()) == Some("scopes.rs") {
                continue;
            }
            let src = fs::read_to_string(&path).unwrap();
            let mut rest = src.as_str();
            while let Some(idx) = rest.find(".route(") {
                rest = &rest[idx + ".route(".len()..];
                // 跳过空白，取字符串字面量
                let trimmed = rest.trim_start();
                let Some(after_quote) = trimmed.strip_prefix('"') else {
                    continue;
                };
                let Some(q2) = after_quote.find('"') else {
                    break;
                };
                let candidate = &after_quote[..q2];
                let looks_like_route = candidate.starts_with('/')
                    && !candidate.contains(' ')
                    && !candidate.contains('\n')
                    && !candidate.contains('\t');
                if looks_like_route {
                    out.push(candidate.to_string());
                }
            }
        }
    }

    fn all_route_paths() -> Vec<String> {
        let mut out = Vec::new();
        collect_routes(&Path::new(env!("CARGO_MANIFEST_DIR")).join("src"), &mut out);
        out
    }

    #[test]
    fn every_route_maps_to_a_scope() {
        let paths = all_route_paths();
        assert!(!paths.is_empty(), "未扫到任何路由，检查扫描路径");
        let mut unmapped = Vec::new();
        for path in paths {
            if EXEMPT_PREFIXES.iter().any(|p| matches_prefix(&path, p)) {
                continue;
            }
            if !WRITE_SCOPES.iter().any(|(p, _)| matches_prefix(&path, p)) {
                unmapped.push(path);
            }
        }
        unmapped.sort();
        unmapped.dedup();
        assert!(
            unmapped.is_empty(),
            "以下 gis 路由未映射到子域写门（补 WRITE_SCOPES 或 EXEMPT_PREFIXES）：{unmapped:?}"
        );
    }

    #[test]
    fn longest_prefix_wins() {
        let pick = |path: &str| -> Option<&'static str> {
            let mut best = None;
            let mut best_len = 0;
            for (prefix, scope) in WRITE_SCOPES {
                if prefix.len() > best_len && matches_prefix(path, prefix) {
                    best = Some(*scope);
                    best_len = prefix.len();
                }
            }
            best
        };
        assert_eq!(pick("/devices/3"), Some("device"));
        assert_eq!(pick("/device-locations/map/2"), Some("device"));
        assert_eq!(pick("/warehouse-locations"), Some("warehouse"));
        assert_eq!(pick("/pipelines/9"), Some("pipeline"));
        assert_eq!(pick("/location-photos/4"), Some("photo"));
        assert_eq!(pick("/map-markers/5"), Some("marker"));
        assert_eq!(pick("/maps"), Some("map"));
        assert_eq!(pick("/factory-maps/1"), Some("factory_map"));
        assert_eq!(pick("/fences/7"), Some("geofence"));
        assert_eq!(pick("/business-locations/2"), Some("business"));
        assert_eq!(pick("/locations/2"), Some("business"));
        assert_eq!(pick("/geojson/export"), Some("geodata"));
        assert_eq!(pick("/statistics"), Some("dashboard"));
        assert_eq!(pick("/devicesx"), None);
        assert_eq!(pick("/unknown"), None);
    }
}
