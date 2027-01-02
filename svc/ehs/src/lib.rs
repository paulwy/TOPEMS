pub mod models;
pub mod modules;
pub mod shared;

pub use modules::ApiDoc;

// [2027-01-02] 持久 target 挂载式试点探针：仅注释，用于触发 rust-unit 走新缓存路径，观察完即随本 PR 关闭。
