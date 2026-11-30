# 财务报表中心：订阅假数据清零 + 导出诚实下线（B387，2026-11-29）

## 1. 问题定性

`svc/finance/src/modules/financial_reports.rs`（3598 行，挂 `/api/finance/reports/*`）里，合并报表那一段在更早批次已被改成「尚未接入」的诚实口径，但**报表订阅整段与导出两个端点仍是纯内存桩**，返回的一切都是编的：

| # | 端点 | 现状 | 后果 |
|---|------|------|------|
| 1 | `GET /reports/subscriptions` | 写死三条订阅（月度资产负债表订阅/季度利润表订阅/年度现金流量表订阅），id 用 `00000000-0000-0000-0000-00000000000X` 伪造，`org_ids`/`recipients` 固定，`last_run_at`/`next_run_at` 都取「现在」，`total` 取伪造条数 | 前端看到的订阅列表与分页全是幻觉，刷新后时间戳每次都变；`report_type`/`isactive` 过滤只是在这三条假数据上筛 |
| 2 | `POST /reports/subscriptions` | 收下入参 → `Uuid::new_v4()` → 回显「创建成功」 | 一行都没落库，列表里永远看不到刚建的订阅 |
| 3 | `PUT /reports/subscriptions/{id}` | 回显入参 + `updated_at = now()` → 「更新成功」 | 任意 id 都「成功」，实际什么都没改 |
| 4 | `DELETE /reports/subscriptions/{id}` | 直接 `{"deleted": true}` | 未删除任何数据，前端以为删掉了 |
| 5 | `POST .../send-now` | 直接回 `{"status": "sent", "sent_at": now}` | 系统没有任何 SMTP/文件投递通道，也没有执行记录——用户以为报表已发出 |
| 6 | `GET .../history` | 每次返回两条 `status: "success"`、`recipients_count: 3` 的发送记录 | 从未发送过却显示「成功发送 2 次」 |
| 7 | `POST /reports/export/batch` | 按 org × period 生成一批 `status: "completed"` 任务，`url` 拼成 `/exports/{org}_{type}_{period}.{fmt}` | 该路径没有文件产出也没有下载服务，`completed` 是假的 |
| 8 | `GET /reports/export` | 拼 `/exports/...` 地址 + `expires_at` → 「导出成功」 | 同上；且 `report_center.rs::export_report_handler` 早已按「不返回伪造文件大小与下载地址」下线，同一服务里两套口径 |

这 8 条里 1–6 属「看起来有数据、实际没落库」的假成功，7–8 属「看起来有文件、实际不存在」。财务口径的数据被伪造比报错更危险：报表订阅是周期性对账/上报的入口，用户按列表判断「已订阅、已发送」会漏报。

## 2. 修复内容

### 2.1 订阅真落库（迁移 `20261129170000_finance_report_subscriptions.sql`）

新建 `finance.finance_report_subscriptions`：

- 列：`id / tenant_id / name / report_type / org_ids(jsonb) / periods(jsonb) / frequency / format / recipients(jsonb) / enabled / last_run_at / next_run_at / created_by / created_at / updated_at / deleted_at`；
- `ENABLE + FORCE ROW LEVEL SECURITY`，策略 `rls_tenant_isolation`：
  `COALESCE(current_setting('app.rls_system', true), 'off') = 'on' OR tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid`（USING + WITH CHECK 同式）；
- 两个部分索引（`tenant_id, created_at DESC` / `tenant_id, report_type`，均 `WHERE deleted_at IS NULL`）；
- 显式 `GRANT SELECT/INSERT/UPDATE/DELETE ... TO topems_app`（角色不存在则跳过）——本地实测发现：以 `air` 身份跑迁移时 `ALTER DEFAULT PRIVILEGES` 不生效，应用角色会 42501；
- 不落 CHECK 约束：`report_type/frequency/format` 三个白名单在服务侧校验（见 2.2），避免与状态约束基准（`dump-status-checks`）漂移。

**为什么不复用 `bi.report_subscriptions`**：该表只有 `template_id/user_id/email/frequency/enabled`，装不下 `report_type/org_ids/periods/format/recipients`，硬映射等于继续撒谎；且 finance 服务边界白名单只有 `erp/hrm`，跨 schema 写 BI 域表也不符合边界约定。

### 2.2 handler 改造（6 个订阅 + 2 个导出）

1. **`get_report_subscriptions`**：`COUNT(*)` + 分页查询真实表，支持 `report_type` / `isactive` 过滤（SQL 里 `$1::text IS NULL OR ...`），行解码走 `subscription_column_json()`，任一列解码失败 → 500 明确说明（不再 `.ok()` 洗成 null）。读作用域 `commit()` 失败显式 500。
2. **`create_report_subscription`**：`name` 非空、`report_type/frequency/format` 白名单（400 并列出支持值）、`org_ids/periods/recipients` 必须是 JSON 数组（否则 400，不再静默洗成 `[]`）；`tenant_id` 用 `try_tenant_id_from_claims`（缺失/非法 → 400「缺少租户上下文」，不再回落到平台租户）；`INSERT ... RETURNING` 回真实行，提交失败显式 500。
3. **`update_report_subscription`**：`subscription_id` 必须 UUID（400）；只校验真正传了的字段；`COALESCE($n, 原值)` 部分更新；`WHERE id = $1 AND deleted_at IS NULL` + `RETURNING`，取不回 → 404「报表订阅不存在或不属于当前租户」。
4. **`delete_report_subscription`**：软删 `deleted_at = now()`，`RETURNING id`，未命中 → 404（不再无条件 `deleted: true`）。
5. **`send_report_now`**：先查订阅存在（不存在 404），存在则 `ApiResponse::not_implemented(..)`（501），文案明确「未发送任何邮件，也未记录执行历史」。
6. **`get_subscription_history`**：先查订阅存在（404），存在则空集 + `total: 0` + `note` 字段说明「执行记录表（analytics.report_execution_records）未与报表中心打通」。
7. **`batch_export_reports` / `export_report`**：与 `report_center::export_report_handler` 统一为 `not_implemented("... 已下线伪造任务列表/伪造下载地址")`，不再返回任何 `completed` 或 `/exports/...`。
8. **注解口径**：update/delete/send-now 的 `security` 由空的 `[]` 改为 `finance:admin`（写操作），history 改为 `finance:report:read`；路径统一为 `/reports/subscriptions...`，响应补 400/404/501 说明。

## 3. 棘轮（`svc/finance/src/financial_reports_fake_data_ratchet.rs`，6 条）

盯「行为」而非「没有某个写法」：

- `report_subscriptions_come_from_the_real_table`：必须出现 `INSERT INTO finance.finance_report_subscriptions` / `UPDATE ...` / 软删语句；反向禁伪造 id、三条写死订阅名、`"last_run_at": now`。
- `subscription_history_never_fabricates_success_rows`：禁 `"status": "success"`；必须保留 `analytics.report_execution_records` 与「订阅执行历史尚未接入」说明。
- `send_now_never_claims_sent_without_a_channel`：禁 `"status": "sent"`；必须有「报表订阅投递通道尚未接入」。
- `exports_never_return_fabricated_urls`：禁 `format!("/exports/{}_{}_{}.{}"`、`/exports/`、`"status": "completed"`、`批量导出成功`；必须保留两条「尚未实现真实文件生成与存储」。
- `subscription_scope_commits_report_failure`：订阅小节内禁 `let _ = scope.commit().await;`，且「提交失败: {e}」出现 ≥ 6 处（6 个 handler 全覆盖）。
- `subscription_fields_are_validated_against_whitelists`：三个白名单常量与三条 400 文案必须同时存在。

## 4. 验证

- 迁移本地实跑（`psql -v ON_ERROR_STOP=1 -f ...`）：建表/两个索引/策略/GRANT 全部成功；重复执行幂等（`DROP POLICY` 提示 skipping 后重建）。
- RLS 实测（`SET LOCAL ROLE topems_app`）：
  - 租户 A 插入 1 行 → A 可见 1 行；
  - 切到租户 B → `count(*) = 0`，`UPDATE ... RETURNING` 影响 0 行（跨租户不可见不可改）；
  - 切回租户 A → 行仍在、未被改名。
- `cargo test -p topems-finance --lib financial_reports_fake_data`：**6 passed / 0 failed**。
- `cargo test -p topems-finance --lib`：全量 lib 用例通过（1184 条被过滤外的既有用例 + 本批 6 条）。
- `cargo clippy -p topems-finance --all-targets -- -D warnings`：干净。
- `bash scripts/migration/gen-manifest.sh --check`：`registered=326 unregistered_pending=0 checksum_mismatch=0`，无漂移。

## 5. 留档 / 未覆盖

1. **投递通道与执行记录仍未接**：`send-now` 继续 501，`history` 继续空集。真实接通需要「报表文件生成 + SMTP/通知投递 + `analytics.report_execution_records` 写入」三件事，另批立项（与 `report_center` 导出下线同源）。
2. **导出仍无真实实现**：`export_report` / `batch_export_reports` / `report_center::export_report_handler` 三处现统一 501。真实 xlsx/pdf 生成 + 对象存储 + 签名下载地址是一整块工程。
3. **`created_by` 列暂未写入**：当前只在表结构里预留，等订阅审计口径（用 username 还是 user_id）确定后补。
4. **订阅执行计划（`next_run_at` 自动推进）**：本次只存字段，未接调度器；谁推进 `next_run_at` / 谁触发投递属调度域，另批。
5. **本地以 `air` 身份应用迁移**：表 owner 为 `air`，`topems_owner` 的默认权限未覆盖；迁移里已显式 GRANT 兜住应用角色，生产以 `topems_owner` 跑时同样幂等。

## 6. 门禁现状（本批改动面）

- Rust：`topems-finance` 单 crate + 迁移 + manifest/checksums + 文档 + TODO。
- 注解路径由 `/api/finance/reports/subscriptions/...` 统一为 `/reports/subscriptions/...`，`openapi.json` 需按门禁重生成基线（如报漂移）。
- 未动前端、未动其他服务；`bi/analytics` 边界未新增（表在 finance 自有 schema）。

**`cargo clippy --workspace --all-targets -D warnings`（pre-push 全仓）**：`9c21dc654` 新增的 `lib/shared-service-client/src/service_client/trait_api.rs` 两处 —— ① `.map_or(true, |c| c == 200)` 被 `clippy::unnecessary_map_or` 拦（改 `is_none_or`）；② `unwrap_platform_envelope` 定义写在了 `mod tests` 之后，`clippy::items_after_test_module` 直接 error（把函数整体前移到测试模块之前）。语义不变。

**`cargo-fmt-check`（pre-push 全仓）**：main 上 `lib/shared-auth/src/auth.rs`（`any`/`all` 闭包换行）、`svc/erp/src/modules/addressbook.rs` 未 rustfmt，`cargo fmt --all` 机械重排（纯格式，无语义）。

**`request-txn`（hrm）**：`9c21dc654` 新增的 `GET /hrm/departments/tree` 用裸 `&mut **txn` 查部门表，hrm 计数 243 → 244 卡门禁。改为 `state.db.scope_with(txn)` + `fetch_all(&mut scope)`，读作用域 `commit()` 失败显式 500，hrm 回落 243（全仓 1659 → 1658）。

**`mobile-contract-smoke` / `web-contract-smoke`（本机环境类，非代码）**：mobile 冒烟脚本固定找 `<worktree>/target/debug/topems-mobile`，而本批用外部 `CARGO_TARGET_DIR`，故建 `target -> /tmp/b387target` 软链后再跑；web 冒烟脚本需要 `lsof`，门禁环境 PATH 补 `/usr/sbin:/sbin`。两者都只是跑法对齐，未改任何脚本。
