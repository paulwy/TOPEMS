pub mod accident;
pub mod accident_status;
pub mod dashboard;
pub mod data_sync;
pub mod dict_center;
pub mod drill_status;
pub mod ehs_plugin;
pub mod emergency_drill;
pub mod emergency_plan;
pub mod emergency_plan_status;
pub mod environment;
pub mod environment_indicators;
pub mod environment_monitor_status;
pub mod environmental_compliance;
pub mod hazard;
pub mod hazard_status;
pub mod hazardous_material;
pub mod hazardous_material_status;
pub mod health;
pub mod incident_action_status;
pub mod integration;
pub mod investigation_status;
pub mod occupational_disease;
pub mod occupational_health;
pub mod openapi;
pub mod rectification_status;
pub mod risk;
pub mod risk_control_status;
pub mod risk_status;
pub mod safety;
pub mod safety_hazard_status;
pub mod scopes;
pub mod training;
pub mod training_status;
pub mod treatment_status;

pub use openapi::ApiDoc;

use crate::shared::AppState;
use axum::Router;

pub fn create_api_routes() -> Router<AppState> {
    Router::new()
        .merge(risk::create_routes())
        .merge(safety::create_routes())
        .merge(accident::create_routes())
        .merge(environment::create_routes())
        .merge(environment_indicators::create_routes())
        .merge(training::create_routes())
        .merge(health::create_routes())
        .merge(hazard::create_routes())
        .merge(data_sync::create_routes())
        .merge(dashboard::create_routes())
        .merge(emergency_plan::create_routes())
        .merge(emergency_drill::create_routes())
        .merge(occupational_health::create_routes())
        .merge(occupational_disease::create_routes())
        .merge(hazardous_material::create_routes())
        .merge(environmental_compliance::create_routes())
        .merge(dict_center::create_routes())
        // integration 编排侧 internal 接收端点（/api/internal/ 已在 auth 白名单）
        .merge(integration::integration_routes())
}
