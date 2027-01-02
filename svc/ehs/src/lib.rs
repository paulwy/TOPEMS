pub mod models;
pub mod modules;
pub mod shared;

pub use modules::ApiDoc;

// [2027-01-02] 探针：验证 base 已是内联挂载后，head 缺 .github/actions/target-cache 也能跑绿。
