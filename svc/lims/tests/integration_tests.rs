#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]
#![cfg(feature = "db-tests")]
// LIMS 服务集成测试

use sqlx::PgPool;

#[cfg(test)]
mod tests {
    use super::*;

    fn test_database_url() -> String {
        std::env::var("TEST_DATABASE_URL").expect(
            "[test-dsn] 未设置 TEST_DATABASE_URL：测试库 DSN 必须显式提供，禁止回退到 DATABASE_URL 或硬编码开发库",
        )
    }

    async fn setup_test_pool() -> Result<PgPool, sqlx::Error> {
        // 建表 DDL 已收敛至迁移链（D7）；这里不再跑 schema 自检 —— 原先那行
        // `models::run_schema_defense(&pool)` 与 lib/shared-db 的签名（要 schema +
        // table_defs + service_tag）不符，db-tests feature 下长期编译不过。
        PgPool::connect(&test_database_url()).await
    }

    async fn ensure_db_available() -> bool {
        if tokio::net::TcpStream::connect("localhost:5432")
            .await
            .is_err()
        {
            return false;
        }
        match PgPool::connect(&test_database_url()).await {
            Ok(pool) => sqlx::query_scalar::<_, i64>(
                // 判据用现役表：lims 旧表已归档为 _deprecated_*（20261202000023），
                // 拿 archived 表的存在性判「库可用」会永远为假。
                "SELECT COUNT(*) FROM information_schema.tables WHERE table_schema = 'lims' AND table_name = 'qa_lab_samples'",
            )
            .fetch_one(&pool)
            .await
            .map(|c| c > 0)
            .unwrap_or(false),
            Err(_) => false,
        }
    }

    #[tokio::test]
    async fn test_database_connection() {
        assert!(
            ensure_db_available().await,
            "需要本地 PostgreSQL(localhost:5432) 且已执行迁移；禁止静默跳过"
        );
        let pool = setup_test_pool().await;
        assert!(pool.is_ok(), "数据库连接应该成功");
    }

    #[tokio::test]
    async fn test_lims_schema_table_count() {
        assert!(
            ensure_db_available().await,
            "需要本地 PostgreSQL(localhost:5432) 且已执行迁移；禁止静默跳过"
        );
        let pool = setup_test_pool().await.unwrap();
        let count: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM information_schema.tables WHERE table_schema = 'lims'",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert!(
            count >= 10,
            "lims schema 应该至少有 10 个表，实际有 {}",
            count
        );
        eprintln!("lims schema 表数量: {}", count);
    }
}
