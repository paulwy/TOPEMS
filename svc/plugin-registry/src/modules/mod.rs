//! V68.1 A2.2: modules/plugin/ 从 unified-core 拆出后的 modules 根

pub mod plugin;

pub use plugin::{create_routes, create_routes_with_prefix};
