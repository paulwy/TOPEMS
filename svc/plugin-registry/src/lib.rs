//! TOPEMS Plugin Registry Service - 从 unified-core 拆分（V68.1 A2.2）

pub mod gate_ratchet;
pub mod modules;
pub mod openapi;
pub mod shared;

pub use shared::{AppState, CoreResponse};
