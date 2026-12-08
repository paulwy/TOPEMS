// GIS 服务 OpenAPI 文档
#![allow(dead_code)]

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use utoipa::{OpenApi, ToSchema};
use uuid::Uuid;

use crate::modules::location::CreateLocation;
use crate::modules::map::{CreateMap, UpdateMap};

// ==================== 基础类型 ====================

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct GisLayer {
    pub id: Uuid,
    pub name: String,
    pub layer_type: String,
    pub source: Option<String>,
    pub bounds: Option<serde_json::Value>,
    pub properties: Option<serde_json::Value>,
    pub status: String,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct GisFeature {
    pub id: Uuid,
    pub layer_id: Uuid,
    pub geometry: serde_json::Value,
    pub properties: serde_json::Value,
    pub style: Option<serde_json::Value>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct MapProject {
    pub id: Uuid,
    pub name: String,
    pub description: Option<String>,
    pub center: Option<serde_json::Value>,
    pub zoom: Option<i32>,
    pub layers: Option<Vec<Uuid>>,
    pub status: String,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct SpatialAnalysis {
    pub id: Uuid,
    pub analysis_type: String,
    pub parameters: serde_json::Value,
    pub results: Option<serde_json::Value>,
    pub status: String,
    pub created_at: DateTime<Utc>,
}

// ==================== 设备管理类型 ====================

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct DevicePoint {
    pub id: Uuid,
    pub tenant_id: Uuid,
    pub name: String,
    pub device_type: Option<String>,
    pub latitude: f64,
    pub longitude: f64,
    pub status: String,
    pub description: Option<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct CreateDevicePointRequest {
    pub name: String,
    pub device_type: Option<String>,
    pub latitude: f64,
    pub longitude: f64,
    pub status: String,
    pub description: Option<String>,
}

// ==================== 轨迹管理类型 ====================

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct TrackRecord {
    pub id: Uuid,
    pub tenant_id: Uuid,
    pub device_id: Uuid,
    pub device_name: String,
    pub start_time: DateTime<Utc>,
    pub end_time: DateTime<Utc>,
    pub total_distance: f64,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct TrackPosition {
    pub id: Uuid,
    pub track_id: Uuid,
    pub position: serde_json::Value,
    pub altitude: Option<f64>,
    pub speed: Option<f64>,
    pub heading: Option<f64>,
    pub accuracy: Option<f64>,
    pub battery_level: Option<i32>,
    pub timestamp: DateTime<Utc>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct TrackStatistics {
    pub total_distance: f64,
    pub avg_speed: f64,
    pub max_speed: f64,
    pub min_speed: f64,
    pub total_duration: i64,
    pub point_count: i32,
    pub start_time: DateTime<Utc>,
    pub end_time: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct CreateTrackRequest {
    pub device_id: Uuid,
    pub device_name: String,
}

// ==================== 取证管理类型 ====================

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct EvidenceRecord {
    pub id: Uuid,
    pub tenant_id: Uuid,
    pub title: String,
    pub evidence_type: String,
    pub position: serde_json::Value,
    pub file_url: Option<String>,
    pub thumbnail_url: Option<String>,
    pub duration: Option<i32>,
    pub file_size: Option<i64>,
    pub file_hash: Option<String>,
    pub recorded_by: Uuid,
    pub recorded_at: DateTime<Utc>,
    pub tags: Option<Vec<String>>,
    pub description: Option<String>,
    pub metadata: Option<serde_json::Value>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct CreateEvidenceRequest {
    pub title: String,
    pub evidence_type: String,
    pub position: serde_json::Value,
    pub file_url: Option<String>,
    pub thumbnail_url: Option<String>,
    pub duration: Option<i32>,
    pub file_size: Option<i64>,
    pub file_hash: Option<String>,
    pub recorded_by: Uuid,
    pub recorded_at: DateTime<Utc>,
    pub tags: Option<Vec<String>>,
    pub description: Option<String>,
    pub metadata: Option<serde_json::Value>,
}

// ==================== 离线同步类型 ====================

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct PositionItem {
    pub position: serde_json::Value,
    pub altitude: Option<f64>,
    pub speed: Option<f64>,
    pub heading: Option<f64>,
    pub accuracy: Option<f64>,
    pub battery_level: Option<i32>,
    pub timestamp: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct BatchPositionUpload {
    pub device_id: Uuid,
    pub positions: Vec<PositionItem>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct EvidenceItem {
    pub local_id: String,
    pub title: String,
    pub evidence_type: String,
    pub position: serde_json::Value,
    pub file_url: Option<String>,
    pub thumbnail_url: Option<String>,
    pub duration: Option<i32>,
    pub file_size: Option<i64>,
    pub file_hash: Option<String>,
    pub recorded_by: Uuid,
    pub recorded_at: DateTime<Utc>,
    pub tags: Option<Vec<String>>,
    pub description: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct BatchEvidenceUpload {
    pub evidence_list: Vec<EvidenceItem>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct SyncedEvidenceResult {
    pub local_id: String,
    pub server_id: Uuid,
    pub success: bool,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct SyncResponse {
    pub synced_evidence: Vec<SyncedEvidenceResult>,
    pub synced_positions: usize,
    pub errors: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct SyncStatus {
    pub last_sync_time: DateTime<Utc>,
    pub pending_positions: i64,
    pub pending_evidence: i64,
    pub sync_enabled: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct OfflineDataDownload {
    pub device_points: Vec<DevicePoint>,
    pub tracks: Vec<TrackRecord>,
    pub evidence: Vec<EvidenceRecord>,
    pub synced_at: DateTime<Utc>,
}

#[derive(OpenApi)]
#[openapi(
    paths(
        crate::modules::device::get_device_history,
        crate::modules::device::update_device_location,
        crate::modules::device::report_device_location,
        crate::modules::device::get_device_tracking,
        crate::modules::geodata::list_geodata,
        crate::modules::geodata::upload_geodata,
        crate::modules::geodata::get_geodata,
        crate::modules::geodata::update_geodata,
        crate::modules::geodata::delete_geodata,
        crate::modules::geodata::convert_geodata,
        crate::modules::geodata::list_geofeatures,
        crate::modules::location::nearby_locations,
        crate::modules::location::plan_route,
        crate::modules::location::search_locations,
        crate::modules::map::list_map_layers,
        crate::modules::map::add_map_layer,
        crate::modules::map::delete_map_layer,
        crate::modules::spatial::buffer_analysis,
        crate::modules::spatial::cluster_analysis,
        crate::modules::spatial::difference_analysis,
        crate::modules::spatial::distance_calculation,
        crate::modules::spatial::intersect_analysis,
        crate::modules::spatial::nearest_query,
        crate::modules::spatial::union_analysis,
        crate::modules::spatial::within_analysis,
        crate::modules::sync::batch_upload_evidence,
        crate::modules::sync::download_offline_data,
        crate::modules::sync::batch_upload_positions,
        crate::modules::map::list_maps,
        crate::modules::map::get_map,
        crate::modules::map::create_map,
        crate::modules::map::update_map,
        crate::modules::map::delete_map,
        crate::modules::location::list_locations,
        crate::modules::location::get_location,
        crate::modules::location::create_location,
        crate::modules::device::list_devices,
        crate::modules::device::get_device,
        crate::modules::marker::list_map_markers,
        crate::modules::marker::get_map_marker,
        crate::modules::marker::create_map_marker,
        crate::modules::marker::update_map_marker,
        crate::modules::marker::delete_map_marker,
        crate::modules::business::list_business_locations,
        crate::modules::business::create_business_location,
        crate::modules::business::get_business_location,
        crate::modules::business::update_business_location,
        crate::modules::business::delete_business_location,
        crate::modules::photo::list_location_photos,
        crate::modules::photo::create_location_photo,
        crate::modules::photo::get_location_photo,
        crate::modules::photo::delete_location_photo,
        crate::modules::photo::list_location_photos_by_map,
        crate::modules::pipeline::list_pipelines,
        crate::modules::pipeline::create_pipeline,
        crate::modules::pipeline::get_pipeline,
        crate::modules::pipeline::update_pipeline,
        crate::modules::pipeline::delete_pipeline,
        crate::modules::pipeline::list_pipelines_by_map,
        crate::modules::warehouse::list_warehouse_locations,
        crate::modules::warehouse::create_warehouse_location,
        crate::modules::warehouse::get_warehouse_location,
        crate::modules::warehouse::update_warehouse_location,
        crate::modules::warehouse::delete_warehouse_location,
        crate::modules::warehouse::list_warehouse_locations_by_map,
        crate::modules::import_export::import_data,
        crate::modules::import_export::export_geojson,
        crate::modules::search::search_locations,
        crate::modules::stats::get_statistics,
        // === Device locations supplement (RC4a) ===,
        crate::modules::device::list_device_locations,
        crate::modules::device::get_device_location,
        crate::modules::device::register_device,
        crate::modules::device::update_device,
        crate::modules::device::delete_device,
        crate::modules::device::list_device_tracks,
        crate::modules::device::get_device_track_statistics,
        crate::modules::device::list_devices_with_tracks,
        crate::modules::factory_map::list_factory_maps,
        crate::modules::factory_map::create_factory_map,
        crate::modules::factory_map::get_factory_map,
        crate::modules::factory_map::update_factory_map,
        crate::modules::factory_map::delete_factory_map,
        crate::modules::websocket::websocket_handler,
        crate::modules::websocket::websocket_device_handler,
        crate::modules::geofence::list_geofences,
        crate::modules::geofence::get_geofence,
        crate::modules::geofence::create_geofence,
        crate::modules::geofence::update_geofence,
        crate::modules::geofence::delete_geofence,
        crate::modules::business::list_business_locations_by_type,
        crate::modules::gis_plugin::plugin_health_check,
        crate::embedded::list_device_locations_by_map,
        crate::embedded::create_device_location,
        crate::embedded::update_device_location,
        crate::embedded::delete_device_location,

        crate::modules::openapi::_doc_devices_register_post,
    ),
    components(
        schemas(
            GisLayer,
            GisFeature,
            MapProject,
            SpatialAnalysis,
            DevicePoint,
            CreateDevicePointRequest,
            TrackRecord,
            TrackPosition,
            TrackStatistics,
            CreateTrackRequest,
            EvidenceRecord,
            CreateEvidenceRequest,
            PositionItem,
            BatchPositionUpload,
            EvidenceItem,
            BatchEvidenceUpload,
            SyncedEvidenceResult,
            SyncResponse,
            SyncStatus,
            OfflineDataDownload,
            CreateLocation,
            CreateMap,
            UpdateMap,
        ),
    ),
    tags(
        (name = "layer", description = "图层管理 API"),
        (name = "feature", description = "要素管理 API"),
        (name = "project", description = "地图项目 API"),
        (name = "analysis", description = "空间分析 API"),
        (name = "device", description = "设备管理 API"),
        (name = "track", description = "轨迹管理 API"),
        (name = "marker", description = "地图标记 API"),
        (name = "evidence", description = "取证管理 API"),
        (name = "sync", description = "离线同步 API"),
        (name = "business", description = "业务位置 API"),
        (name = "photo", description = "位置照片 API"),
        (name = "pipeline", description = "管线 API"),
        (name = "warehouse", description = "库位 API"),
        (name = "import-export", description = "导入导出 API"),
        (name = "search", description = "GIS 搜索 API"),
        (name = "stats", description = "GIS 统计 API"),
    ),
    info(
        title = "TOPEMS GIS API",
        version = "1.0.0",
        description = "地理信息系统 API - 包含图层管理、要素管理、空间分析、设备管理、轨迹管理、取证管理和离线同步等功能"
    )
)]
pub struct GisApiDoc;

impl utoipa::Modify for GisApiDoc {
    fn modify(&self, openapi: &mut utoipa::openapi::OpenApi) {
        let components = openapi.components.get_or_insert_with(Default::default);
        // 设备上报双通道中的设备凭证通道（X-Device-Token）；与 Bearer JWT 为 OR 关系。
        components.security_schemes.insert(
            "DeviceTokenAuth".to_string(),
            utoipa::openapi::security::SecurityScheme::ApiKey(
                utoipa::openapi::security::ApiKey::Header(
                    utoipa::openapi::security::ApiKeyValue::with_description(
                        "X-Device-Token",
                        "设备凭证：明文 token 的 sha256 摘要与 gis.devices.device_token 比对；\
                         与 Bearer JWT 通道满足其一即可（OR）。",
                    ),
                ),
            )
            .into(),
        );
    }
}

/// 文档用：/devices/register（POST）
#[utoipa::path(
    post,
    path = "/devices/register",
    tag = "GIS",
    responses(
        (status = 200, description = "OK"),
        (status = 400, description = "Bad request"),
        (status = 401, description = "Unauthorized"),
        (status = 404, description = "Not found")
    ),
    security(("BearerAuth" = ["gis:device:write"]))
)]
#[allow(dead_code)]
fn _doc_devices_register_post() {}
