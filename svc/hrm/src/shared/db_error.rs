//! DB 写约束违例 → 可读 4xx 错误分类。
//!
//! 各单据 create/update 写链路此前把所有 SQL 错误一律兜底为 Internal(500)，
//! 唯一冲突 / 外键不存在 / CHECK 越界等客户端可纠正的问题也裸显 500。
//! 本模块按 PostgreSQL SQLSTATE 把可识别的约束违例收敛到对应 4xx；
//! 不可识别（连接层、未知状态码）返回 `None`，仍由调用方兜底 Internal。

use sqlx::Error as SqlxError;
use topems_shared_core::error::TopemsError;

/// PostgreSQL 约束违例状态码。
mod sqlstate {
    /// 23503：外键违例——被引用的主记录不存在。
    pub const FOREIGN_KEY: &str = "23503";
    /// 23505：唯一约束冲突。
    pub const UNIQUE: &str = "23505";
    /// 23514：CHECK 约束违例。
    pub const CHECK: &str = "23514";
    /// 23502：非空约束违例。
    pub const NOT_NULL: &str = "23502";
}

/// 把写链路 SQL 错误归类为可读 4xx 错误。
///
/// 返回 `None` 表示非约束违例（连接失败、未知状态码等），调用方应继续按 Internal 兜底。
pub fn classify_write_violation(e: &SqlxError) -> Option<TopemsError> {
    let db = e.as_database_error()?;
    let code = db.code()?;
    match &*code {
        sqlstate::FOREIGN_KEY => Some(TopemsError::ValidationFailed(
            "关联记录不存在：所选员工、岗位等引用在档案中不存在或已归档".to_string(),
        )),
        sqlstate::UNIQUE => Some(TopemsError::ResourceAlreadyExists(
            "记录已存在：唯一键冲突".to_string(),
        )),
        sqlstate::CHECK => Some(TopemsError::ValidationFailed(
            "数据不满足字段约束：取值不在标准范围内".to_string(),
        )),
        sqlstate::NOT_NULL => Some(TopemsError::ValidationFailed("必填字段缺失".to_string())),
        _ => None,
    }
}
