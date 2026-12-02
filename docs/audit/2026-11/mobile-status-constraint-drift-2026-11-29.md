# mobile 状态约束漂移：旧 dump 升级库上推送/任务创建稳定 500（B383）

- 日期：2026-11-29
- 范围：`database/migrations/`、`svc/mobile`
- 结论：`mobile.push_notifications` / `mobile.mobile_tasks` 的旧状态约束在「先有旧表、后跑 canonical 迁移」的库上不会被重建，导致 `POST /api/mobile/push/notifications`、`/broadcast`、`POST /api/mobile/task` 稳定 500。已补幂等修复迁移 + 4 条棘轮，迁移在旧库克隆上已验证，冒烟从 111/114 回到 114/114。

## 1. 缺口定性

`20261121110000_mobile_schema_canonical.sql` 用 `CREATE TABLE IF NOT EXISTS` 建表、用 `IF NOT EXISTS (... conname='ck_mobile_tasks_status_standard')` 建约束。这在「库里已经有旧表/同名旧约束」时是**静默跳过**：

| 对象 | 旧库里的约束 | 应用实际写入/读取 | 结果 |
| --- | --- | --- | --- |
| `mobile.push_notifications.status` | `ck_push_notifications_status_standard` 只允许 `active/inactive/archived` | `push_notification.rs` 写入 `sent`，列默认 `pending`，读取 `pending/sent/failed/active` | `POST /push/notifications`、`/broadcast` → `new row ... violates check constraint` → 500 |
| `mobile.mobile_tasks.status` | 同名旧约束只允许 `active/inactive/archived` | 写入 `pending/in_progress/completed/cancelled/on_hold` | `POST /task` → 500 |

canonical 迁移对 push 表根本没有定义这条约束（`status` 只有 `DEFAULT 'pending'`），所以旧约束不会被任何后续迁移清掉 —— 这类库上推送功能是「代码写成功、DB 拒收」的稳定 500，属约束层的假成功。

实测现场（本机 `topems_prepare`，旧 dump 升级库）：改前 `mobile-contract-smoke` 111/114 PASS，3 个 FAIL 全部是这条约束：

```
FAIL POST /push/notifications            -> http=500 (check constraint "ck_push_notifications_status_standard")
FAIL POST /push/notifications/broadcast  -> http=500 (同上)
FAIL POST /task                          -> http=500 (check constraint "ck_mobile_tasks_status_standard")
```

## 2. 修复

新增 `database/migrations/20261129120000_mobile_status_constraint_drift.sql`，两张表各一个 `DO` 块：

1. `to_regclass('mobile.<table>') IS NOT NULL` 守护，表不存在整段跳过；
2. 先把遗留值归一到现行语义：`active → pending`、`inactive/archived → cancelled`（必须先归一，否则加新约束会被旧行直接顶回来）；
3. `WHILE EXISTS (SELECT 1 FROM pg_constraint ...)` 逐份删同名旧约束（历史 DDL 在部分库上把同名约束叠了多份，单条 `DROP CONSTRAINT` 删不干净）；
4. 按 canonical 口径重建：
   - `ck_push_notifications_status_standard`：`pending/sent/failed/cancelled`
   - `ck_mobile_tasks_status_standard`：`pending/in_progress/completed/cancelled/on_hold`

全迁移幂等，可重复执行。

## 3. 棘轮

`svc/mobile/src/status_constraint_ratchet.rs`（4 条，已注册 `svc/mobile/src/lib.rs`）：

1. `drift_migration_drops_and_rebuilds_both_constraints`：两条约束都必须同时出现 `DROP CONSTRAINT IF EXISTS` 与 `ADD CONSTRAINT`（防「只删不建」或「只建不删」）。
2. `drift_migration_normalizes_legacy_status_before_rebuild`：必须先 `UPDATE ... SET status='pending'`/`'cancelled'` 归一，且归一语句在 `ADD CONSTRAINT` 之前。
3. `drift_migration_uses_canonical_status_sets`：允许集合必须覆盖 canonical 值，且每条 `ADD CONSTRAINT` 的片段内不得再出现 `inactive/archived`。
4. `push_module_writes_only_canonical_statuses`：扫 `push_notification.rs` 里所有 `status: "..."` 字面量，必须在允许集合内 —— 以后有人加新状态却没扩迁移会直接红。

## 4. 验证

- 迁移在 `topems_prepare` 克隆库（旧约束仍在）上**连跑两遍**：两遍都返回 `DO`，无报错；重建后 `mobile.push_notifications` 约束为 `pending/sent/failed/cancelled`、`mobile.mobile_tasks` 为 canonical 五态。
- 同一克隆库上跑 `bash scripts/mobile_smoke_precommit.sh`：**114/114 PASS，0 FAIL**（改前 111/114，3 个 500 全部消失）。
- `cargo test -p topems-mobile --lib status_constraint_ratchet`：4 通过。
- `cargo fmt --all` 已跑；`cargo clippy -p topems-mobile --all-targets -- -D warnings` 干净。

## 5. 未覆盖 / 已知边界

1. **`public.push_notifications` 旧影子表**：该库仍有一张 `public.push_notifications` 带同名旧约束（`20261105203000_p4a2_drop_12_public_mobile_shadows.sql` 未在该库执行）。应用只读写 `mobile.` 前缀（`only_own_schema_query!`），不影响本修复；影子表清理属既有迁移的投放问题。
2. **归一映射依赖旧三态语义**：`active/inactive/archived` 分别映射到 `pending/cancelled/cancelled` 是按「active=待发、inactive/archived=不再发」的语义判断，没有业务侧确认。若后续出现新的遗留值（如 `delivered`），迁移与棘轮都要同步扩。
3. **没有加「旧库升级后推送真能发出去」的长期集成用例**：验证是一次性的（旧库克隆 + 冒烟），未固化到 CI（CI 的库由迁移链从零建，天然是新约束，不会复现该漂移）。

## 6. 门禁现状（本批实测）

- `manifest-drift`：本批新增迁移已登记 `database/migration_manifest.yaml`（`status: to_apply`）与 `database/checksums.txt`，`gen-manifest.sh --check` 无漂移。
- `mobile-contract-smoke`：本批在旧库克隆上 114/114 PASS。
- 其余门禁见提交时的 pre-push 全量结果。

## 7. 状态目录（status-catalog）同步

本批改了 `database/migrations/**`，会触发 pre-commit 的 `status-catalog`（校验库 `topems_status_baseline_verify`，`--changed-only` 只看迁移涉及的表）。首次跑报：

```
constraints: 库中有目录无 1（mobile.push_notifications.ck_push_notifications_status_standard）
uncovered:   目录有库中无 1（mobile.push_notifications.status）
```

按目录语义做了最小同步（不用 `--out` 全量重生成 —— 本机校验库水位与目录的来源库不同，全量重生成会带进 620 条与本批无关的差异）：

- `constraints` 增加 `mobile.push_notifications.ck_push_notifications_status_standard`（`values: cancelled/failed/pending/sent`，`definition` 与迁移一致）；
- `uncovered` 移除 `mobile.push_notifications.status`（该列现在有 CHECK 了）。

同步后 `node scripts/ci/dump-status-checks.mjs --check --changed-only` PASS（涉及表 3 张：`if`、`mobile.mobile_tasks`、`mobile.push_notifications`）。目录 diff 为 +15/−9 行，无其他表变动。

> 本机 `topems_status_baseline_verify` 库此前已不存在（历史环境债），本批按迁移路径重建：`topems_prepare` 克隆 → 跑本迁移 → 作为校验库，仅用于本机验证，未提交任何库文件。
