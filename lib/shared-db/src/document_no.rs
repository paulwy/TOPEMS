//! 业务单据号的唯一生成口径。
//!
//! 背景：WMS 用 `COUNT(*)+1`、EHS 用 `MAX(regexp_replace(...))+1`、两处 EHS 各抄一份，
//! 三者都没有并发保护；WMS 在查询失败时还会回退 `{prefix}-000001`，等于直接产重号。
//! 本模块是仓库内唯一实现：
//!
//! - `pg_advisory_xact_lock` 按「租户 + 前缀」串行化，事务结束自动释放；
//! - 序号取「当天已用最大号 + 1」，删除行也计入，**编号不复用**（GMP/ISO 口径）；
//! - 解析用 `regexp_match`，非数字尾缀返回 NULL 而不是抛 `invalid input syntax`；
//! - 失败向上抛错，由调用方拒绝写入，不再有兜底号。

use sqlx::{PgConnection, Row};
use uuid::Uuid;

/// 允许出现在表名/列名里的字符。调用方传的都是编译期常量，这里只做兜底断言，
/// 防止未来把用户输入拼进 SQL。
fn assert_identifier(what: &str, ident: &str) -> Result<(), sqlx::Error> {
    let ok = !ident.is_empty()
        && ident
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '.');
    if ok {
        Ok(())
    } else {
        Err(sqlx::Error::Protocol(format!(
            "next_daily_serial: 非法 {what} `{ident}`"
        )))
    }
}

/// 生成 `<prefix>-<seq>`，`prefix` 由调用方拼好（通常含业务日期），
/// `width` 是零填充宽度（WMS 6 位、EHS 3 位）。
///
/// 调用必须在**写事务**内，`advisory` 锁随事务结束释放。
pub async fn next_daily_serial(
    conn: &mut PgConnection,
    table: &str,
    column: &str,
    prefix: &str,
    tenant: Uuid,
    width: usize,
) -> Result<String, sqlx::Error> {
    assert_identifier("table", table)?;
    assert_identifier("column", column)?;

    // 串行化键：同租户同前缀共享一把锁，跨租户互不阻塞。
    sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1, 0))")
        .bind(format!("{tenant}|{prefix}"))
        .execute(&mut *conn)
        .await?;

    let sql = format!(
        "SELECT COALESCE(MAX((regexp_match({column}, '-([0-9]+)$'))[1]::bigint), 0) \
         FROM {table} WHERE tenant_id = $1 AND {column} LIKE $2"
    );
    let row = sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(tenant)
        .bind(format!("{prefix}-%"))
        .fetch_one(&mut *conn)
        .await?;
    let max: i64 = row.try_get::<Option<i64>, _>(0)?.unwrap_or(0);

    Ok(format!("{}-{:0width$}", prefix, max + 1, width = width))
}
