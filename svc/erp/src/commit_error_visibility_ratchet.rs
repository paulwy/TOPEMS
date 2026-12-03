//! 棘轮：erp 写路径不得吞提交失败，读路径不得把查询失败洗成空结果，
//! 搜索投影不得把「读快照失败」降级成 delete 事件。
//!
//! 背景（B388）：
//! - `modules/customer.rs` 3 处、`modules/sales_order.rs` 4 处、`modules/settings.rs` 6 处
//!   写路径都是 `if let Some(t) = guard.take() { let _ = t.commit().await; }`——事务提交失败
//!   （连接断、约束延迟触发、PG 侧错误）时接口仍回「xx成功」，数据实际已回滚；
//!   searchable_projection 的后置事件、settings 的审计日志还会照发，索引里有、表里没有。
//! - `modules/settings.rs::list_settings` 把 `fetch_all(..).await` 用 `unwrap_or_default()` 兜底：
//!   查询失败等价于「平台参数库是空的」，页面上一切设置消失。
//! - `modules/settings.rs::batch_update_settings` 用 `if let Ok(s) = result { updated.push(s) }`
//!   逐条吞错：部分键失败时仍回「批量更新成功」，审计把已成功的键当全部成功记账。
//! - `modules/searchable_projection.rs::fetch_snapshot_with_tenant` 把 `fetch_optional(..).await`
//!   后面接 `ok()` 再接 `flatten()` 两步兜底：
//!   查询失败被当成「实体不存在」，于是给 search 发 `op: "delete"`，把索引里真实存在的
//!   客户/订单删掉；`searchable_snapshot` 三张表都用 `if let Ok(rows)`，某张表读失败时
//!   backfill 返回残缺快照却自认「已补齐」。
//!
//! 现全部改为显式失败：提交/查询失败 5xx 且不触发后置事件与审计；投影读失败入重试队列、
//! 绝不发 delete；backfill 任一表失败直接 500。本棘轮把这些口径钉死。

const CUSTOMER: &str = include_str!("modules/customer.rs");
const SALES_ORDER: &str = include_str!("modules/sales_order.rs");
const SETTINGS: &str = include_str!("modules/settings.rs");
const PROJECTION: &str = include_str!("modules/searchable_projection.rs");

/// 写路径不得再把事务提交错误丢掉。
#[test]
fn write_paths_never_swallow_commit_errors() {
    for (name, src) in [
        ("customer.rs", CUSTOMER),
        ("sales_order.rs", SALES_ORDER),
        ("settings.rs", SETTINGS),
    ] {
        assert!(
            !src.contains("let _ = t.commit().await;")
                && !src.contains("let _ = tx.commit().await;"),
            "{name} 不得用 `let _ = ..commit().await` 吞掉提交失败（提交失败必须显式 5xx）"
        );
        assert!(
            src.contains("if let Err(e) = t.commit().await")
                || src.contains("if let Err(e) = tx.commit().await"),
            "{name} 的提交点必须显式处理 Err 分支"
        );
    }
}

/// 平台参数列表不得再把查询失败洗成空列表。
#[test]
fn list_settings_never_fakes_an_empty_result() {
    assert!(
        !SETTINGS.contains("ORDER BY category, key\"#,\n    )\n    .bind(&category)\n    .bind(&search)\n    .fetch_all(&mut *tx)\n    .await\n    .unwrap_or_default();"),
        "list_settings 不得用 unwrap_or_default() 把查询失败变成空列表"
    );
    assert!(
        SETTINGS.contains("查询设置列表失败"),
        "list_settings 读失败必须记录并返回 5xx"
    );
}

/// 批量更新不得静默跳过失败键、也不得把部分成功记成整体成功。
#[test]
fn batch_update_settings_reports_per_key_failures() {
    assert!(
        !SETTINGS.contains("if let Ok(s) = result {"),
        "batch_update_settings 不得用 `if let Ok(s) = result` 静默丢弃单键失败"
    );
    assert!(
        SETTINGS.contains("批量更新设置项失败 key="),
        "批量更新单键失败必须记录失败键并整体回滚"
    );
}

/// 投影快照读失败不得退化成 delete 事件（会误删索引数据）。
#[test]
fn projection_never_turns_read_failure_into_delete() {
    assert!(
        !PROJECTION.contains(".await\n            .ok()\n            .flatten();")
            && !PROJECTION.contains(".await\n                .ok()\n                .flatten();"),
        "fetch_snapshot_with_tenant 不得用 `.ok().flatten()` 把查询失败当成实体不存在"
    );
    assert!(
        PROJECTION.contains("跳过本次发布并入重试队列"),
        "投影读快照失败必须记录并转入重试队列，而不是发 delete"
    );
    assert!(
        PROJECTION.contains("未知 entity_type="),
        "未知实体类型必须拒绝构造事件，不得退化成 delete"
    );
}

/// 搜索快照 backfill 不得返回残缺快照。
#[test]
fn searchable_snapshot_fails_loudly_instead_of_partial() {
    assert!(
        !PROJECTION.contains("if let Ok(rows) = sqlx::query("),
        "searchable_snapshot 不得用 `if let Ok(rows)` 跳过读失败的表"
    );
    assert!(
        PROJECTION.contains("searchable-snapshot 读取 customer 失败")
            && PROJECTION.contains("searchable-snapshot 读取 sales_order 失败")
            && PROJECTION.contains("searchable-snapshot 读取 purchase_order 失败"),
        "三张源表任一读失败都必须显式 500，不能返回残缺快照"
    );
    assert!(
        !PROJECTION.contains("entity_id: r.try_get::<Uuid, _>(\"id\").unwrap_or_default()"),
        "快照行 id 解码失败不得静默产出 nil uuid"
    );
}
