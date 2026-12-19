# 数据库门禁已知缺陷登记

编号沿用当前的 K 系列（本文件首条为 **K6**）。未修复条目写现状与建议修复方案，已修复条目写修法、提交号与自测结论。

## K6 ledger-ddl-drift 门禁对「无 _sqlx_migrations 的库」放行 —— 已修复（2026-11-15）

- **状态**：已修复，提交 `522bbf166`（`scripts/migration/check-ledger-ddl-drift.mjs`）。
- **位置**：[scripts/migration/check-ledger-ddl-drift.mjs](../../scripts/migration/check-ledger-ddl-drift.mjs)，pre-push 门禁 `ledger-ddl-drift`（`lefthook.yml`）。
- **原现象**：目标库可连接但没有 `_sqlx_migrations` 表（空库、新建库、误指其他库）时，清单内 12 项断言全部按「源迁移未记账」打 NOTE 跳过，最后输出 `PASS 断言 12 项，记账校验 0 项` 并 **exit 0**，只留一条 WARN。
- **原实测（2026-11-15）**：`MIGRATION_DRIFT_DB_URL` 指向本地 `topems_test`（无账本）执行 `bash scripts/ci/check-ledger-ddl-drift.sh`，输出前述 NOTE 与 `PASS`，退出码 0。
- **修法（fail-closed）**：以下三种「无有效账本」情形一律 `FAILED` + exit 1，并打印目标库、现状与修复指引：
  1. 可连但 `to_regclass('_sqlx_migrations') IS NULL`；
  2. 表存在但 `count(*) = 0`；
  3. 表有行、但断言清单涉及的版本命中 0 条（指向了非本仓库迁移链的库）。
  仅当显式设置 `MIGRATION_DRIFT_ALLOW_EMPTY_LEDGER=1` 才放行，且输出以 `!!!!` 包裹的显眼 `WARN`（含目标库、命中 0 条原因、`本次未执行任何结构断言，本结论不可用于发布判定`），CI 不应设置该变量。
  有账本时 12 项断言的判定逻辑（`isDrift`、`expectedLabel`、`skip_if_applied`、`success=false` 失败）**未做任何放宽**。
- **自测（2026-11-15，本地）**：
  - 有账本且一致（`topems`，688 行）→ `PASS 断言 12 项，记账校验 9 项`，exit 0；
  - 有账本且漂移（临时库仅插 `_sqlx_migrations` 12 个 version、无实际表）→ `FAILED 12 项漂移`，exit 1；
  - 可连但无账本（`topems_test`）→ `FAILED 目标库无 _sqlx_migrations 表`，exit 1；
  - 同场景加 `MIGRATION_DRIFT_ALLOW_EMPTY_LEDGER=1` → `PASS(WARN)`，exit 0 且 WARN 可见。
- **复现命令**（本地 socket 库，连接串按需替换）：

  ```bash
  # A 有账本且一致 → PASS / 0
  MIGRATION_DRIFT_DB_URL="postgresql:///topems?host=/tmp&user=$USER" node scripts/migration/check-ledger-ddl-drift.mjs
  # C 可连但无账本 → FAILED / 1
  MIGRATION_DRIFT_DB_URL="postgresql:///topems_test?host=/tmp&user=$USER" node scripts/migration/check-ledger-ddl-drift.mjs
  # D 同 C + 显式豁免 → PASS(WARN) / 0
  MIGRATION_DRIFT_ALLOW_EMPTY_LEDGER=1 MIGRATION_DRIFT_DB_URL="postgresql:///topems_test?host=/tmp&user=$USER" node scripts/migration/check-ledger-ddl-drift.mjs
  # B 有账本但结构漂移（临时库：只建 _sqlx_migrations 并插入断言源版本，不建业务表）→ FAILED / 1
  createdb -h /tmp topems_k6_drift
  psql "postgresql:///topems_k6_drift?host=/tmp&user=$USER" -c "CREATE TABLE _sqlx_migrations(version bigint, success boolean); INSERT INTO _sqlx_migrations VALUES (20260918000014,true),(20260926120000,true),(20261007000005,true),(20261007140000,true),(20261106000000,true),(20261107000005,true),(20261107000006,true),(20261107000017,true),(20261107000018,true); CREATE TABLE public.core_permissions(id bigint, code text, description text); CREATE TABLE public.core_role_permissions(permission_id bigint, role_id bigint); CREATE TABLE public.core_roles(id bigint, name text);"
  MIGRATION_DRIFT_DB_URL="postgresql:///topems_k6_drift?host=/tmp&user=$USER" node scripts/migration/check-ledger-ddl-drift.mjs
  dropdb -h /tmp topems_k6_drift
  ```
- **建议后续（未做）**：CI 侧禁止注入该豁免变量；如需更强约束，可要求豁免必须同时提供工单号（`MIGRATION_DRIFT_ALLOW_EMPTY_LEDGER_TICKET`）并写审计日志。

## K9 plugin-registry 全量 `Db::scope*` 缺 RLS 上下文 —— OPEN（2026-11-15 登记，不修）

- **现象**：2026-11-15T08:11:51Z（主机本地 16:11:51，UTC+08）同一页面加载触发两条 ERROR，间隔 47ms：
  ```
  2026-11-15T08:11:51.095164Z  INFO  topems_plugin_registry::modules::plugin::handlers::marketplace: [Plugin] Listing plugins with filters: PluginFilters { category: None, search: None, is_free: None, sort_by: None, page: None, page_size: None }
  2026-11-15T08:11:51.096724Z ERROR  topems_plugin_registry::modules::plugin::handlers::marketplace: [Plugin] Failed to open read scope: encountered unexpected or invalid data: RLS context missing: 无租户上下文，禁止执行租户数据查询；后台任务/脚本请改用 Db::scope_system()/scope_read_system() 或按租户遍历
  2026-11-15T08:11:51.135479Z  INFO  topems_plugin_registry::modules::plugin::handlers::runtime: [Plugin] Fetching navigation config for tenant: Some("00000000-0000-0000-0000-000000000001")
  2026-11-15T08:11:51.142988Z ERROR  topems_plugin_registry::modules::plugin::handlers::runtime: [Plugin] Failed to open read scope: encountered unexpected or invalid data: RLS context missing: 无租户上下文，禁止执行租户数据查询；后台任务/脚本请改用 Db::scope_system()/scope_read_system() 或按租户遍历
  ```
  对应端点：`GET /api/plugin/marketplace/list`、`GET /api/plugin/navigation-config`。
- **根因**（两处叠加）：
  1. plugin-registry 用的是**自己实现**的 `jwt_auth_middleware`（[svc/plugin-registry/src/shared/middleware.rs:13](../../svc/plugin-registry/src/shared/middleware.rs#L13)），只校验 JWT 并注入 `Claims`，**从不调用** `topems_shared_auth::middleware::tenant::scope_request_tenant`；而 `Db::scope_read()` 的 `apply_request_tenant()` 只认 task-local `RLS_REQUEST_TENANT`（[lib/shared-db/src/scope.rs:273](../../lib/shared-db/src/scope.rs#L273)），缺失即 `sqlx::Error::Protocol`。
  2. `marketplace` 系列路由被单独挂在**无鉴权**的 `stateful_public`（[svc/plugin-registry/src/main.rs:85](../../svc/plugin-registry/src/main.rs#L85)-129），且路径前缀被 `is_public_path` 豁免（[lib/shared-auth/src/auth.rs:894](../../lib/shared-auth/src/auth.rs#L894)-911），连 Claims 都没有。
- **影响面**：机制上是**系统性**的——plugin-registry 内任何走 `Db::scope*` 的 handler 都会这样失败，不只是这两个端点。当前生产日志覆盖 2026-11-14T06:58Z 起至今，该错误全量仅 2 次（两个端点各 1 次），说明其余 scope 路径尚未被真实调用。
- **风险评估**：**当前无数据泄漏**。失败发生在作用域事务建立之前，零 SQL 下发，handler 直接返回错误（fail-closed）。**禁止**用"未设 GUC 即豁免/兜底放行"的方式消除报错：那会让 `navigation-config` 这类租户表查询（`iam.core_tenant_plugins`）失去 RLS 兜底，等于把 K8 刚收紧的 fail-open 重新打开。
- **修复方向（未实施）**：
  - 首选：plugin-registry 的 `jwt_auth_middleware` 内补 `scope_request_tenant(rls_request_tenant(&claims), next.run(req))`，与其它服务对齐；
  - 或：把这些 handler 显式改走 `scope_read_system()` 并在 SQL 里显式绑定租户谓词；
  - `marketplace` 查的是全局目录表 `core.core_plugins`（按设计无租户谓词），走 system 作用域合理；`navigation-config` 必须保留租户谓词与 RLS。
- **状态**：OPEN，与 B 类 8 列（代码引用不存在的列）一起在代码轮处理，不在补列迁移内动手；本批只登记。

## K10 382 条 RLS 策略「未设上下文即放行」 —— OPEN（2026-11-16 登记，不修，不阻断）

- **来源**：§17.2 `scope_with` 方案定稿时按「未设 `app.tenant_id` 是否必须 0 行」这一判据（方案文档 §7 判据 ②-b）做全量策略分类时发现。
- **取数**（只读查 `pg_policies`，`cmd IN ('SELECT','ALL')` 且 `qual` 非空，共 1030 条；其中 962 条谓词含 `app.tenant_id`，68 条为 owner/角色类非租户谓词）：

  | 谓词形态 | 条数 | 含义 |
  |---|---|---|
  | 有 `app.rls_system='on'` 逃生口 + 未设即拒 | **579** | 正确态 |
  | 无逃生口、未设即**放行** | **370** | 跨租户放行风险 |
  | 既有逃生口、又有未设即放行分支 | **12** | 两种旁路叠加 |
  | 无逃生口、未设即拒 | **1** | 安全但系统通道不可用 |
  | 非租户谓词（owner/角色） | **68** | 不适用该判据 |

- **样例**：`pm.projects` 为正确态 `app.rls_system='on' OR tenant_id = current_setting('app.tenant_id')`；`rs.projects` 为 `current_setting(...) IS NULL OR tenant_id IS NULL OR tenant_id = '000…0'`，即**未设 GUC 直接返回全表**。
- **影响**：只要出现「事务未带 `app.tenant_id` 却查了租户表」，这 382 条策略不会 fail-closed。当前请求链路由 `tenant_middleware` 强制写入 GUC，故线上未观测到实际泄漏；风险集中在后台任务、异常路径、以及未来新增的裸 `pool` 查询。
- **为什么不修**：属**策略定义**缺陷（W7 RLS 收口 + 本文档台账范围），与 §17.2 的「事务复用」是两个变更面；在本批改策略会混淆变更边界，且需要逐表确认业务语义。
- **为什么暂不阻断**：已作为 §17.2 门禁的**非阻断判据 ②-b**——若纳入阻断，门禁会长期红（382 条），失去信号价值。方案里的判据 ②-a（假租户 UUID → 0 行）对 962 条租户策略均成立，已作为批次门禁使用。
- **转阻断的前置条件**：W7 把上述 382 条改为「未设即拒」后，再在 `check-request-txn` 或 RLS 专项门禁中把 ②-b 提为阻断项。
- **定案（2026-11-16，M-2：本轮零 DDL）**：本轮**不执行任何生产 schema 变更**（`ALTER POLICY` 一条不跑，也不做 `ANALYZE` 等写操作）。只出窗口申请材料，见 [m2-window-application-2026-11-16.md](./m2-window-application-2026-11-16.md)：8 批批次表、逐批回滚 SQL 落点（`rls-policy-backup-batch01..08.sql`）、四档验证判据、影响面与耗时预估。窗口时间等业务方确认后单独执行；材料备齐即停在本条。

## K11 请求事务内「写后返回非 2xx」存量 58 处，且门禁仅对 scm 触发 —— OPEN（2026-11-16 登记，不修，不阻断）

- **来源**：13 服务请求事务类型统一（`RlsTxnCell`）提交时，pre-commit 的 `[Gate TXN-2XX]`（[check-txn-write-non2xx.py](../../scripts/ci/check-txn-write-non2xx.py)）被触发并报出 58 处命中。
- **取数**：`python3 scripts/ci/check-txn-write-non2xx.py --changed-only`（暂存 173 个 svc 文件）→ 58 处，分布 tms 24、erp 20、hrm 8、wms 3、crm 2、integration 1，其余服务 0。
- **是否为本次引入**：**否**。把 29 个命中文件的 `HEAD` 版本取出到独立目录重跑同一脚本，得到**完全相同的 58 处**（差集为空），故全部为存量，与类型统一无关（类型统一只改签名类型名，不改语句顺序）。
- **命中形态**（两类，需区分）：
  1. **误报**：`UPDATE/DELETE ... WHERE id=$1` 的 `rows_affected=0` 分支返回 404（如 [dict.rs](../../svc/erp/src/modules/dict.rs) `delete_dict_type`），实际未产生写入，属脚本文档所述「未命中行 → 404」合法分支，应登记 allowlist；
  2. **真实风险**：写入语句已执行、随后在另一分支返回非 2xx 且中间无 `rollback()`/`guard.take()`，请求事务按非 2xx 回滚，写入被静默丢弃（如 `delete_dict_type` 先 `UPDATE dict_items` 再判断 `dict_types` 是否命中）。
- **门禁接线缺陷**：[lefthook.yml](../../lefthook.yml) 中该 hook 的触发条件是 `^svc/scm/.*\.rs$`，因此除 scm 外的服务改动不会触发检查，58 处存量长期不可见；「仅 scm」看起来是试点遗留，而非有意收窄。
- **为什么不修**：58 处需要逐函数区分「误报」与「真实丢弃」，属独立变更面（写路径语义），与本次类型统一不同批；且真实风险项改了会影响接口返回码与事务边界，需业务确认。
- **建议处置（未实施）**：①先按文件+函数把这批登记进 [txn-write-non2xx-allowlist.json](../../scripts/ci/txn-write-non2xx-allowlist.json) 并把 hook 触发范围从 `svc/scm` 扩到 `svc/**`；②再逐条复核 allowlist 里的真实风险项，改为「先回滚再返回」或把失败分支前移。
- **状态**：OPEN，不阻断；扩触发范围前必须先落地基线，否则门禁会在任何服务提交上直接红。
- **定案（2026-11-16，口径唯一）**：写后失败统一返回 **500**，禁止用「HTTP 200 + 内层错误码」表达失败；任何「已写、再失败」的分支必须**显式 `rollback()` / `guard.take()`** 后再返回非 2xx，不依赖中间件隐式回滚。据此：
  - 87 条误报按 [k11-triage-2026-11-16.md](./k11-triage-2026-11-16.md) 登记 allowlist（一条一 `reason`），不因误报改返回码；
  - 2 条真实风险（mes 批量重排序）改为「先全量校验、再写」，失败分支显式回滚后返回 500；
  - 该口径是后续复核的唯一口径，不再出现「200 + 内层错误码」的处置建议。

## K12 finance update_reconcile_item 的「最佳努力」聚合事务无法并入请求事务 —— OPEN（2026-11-16 登记，业务口径未定）

- **位置**：[svc/finance/src/modules/reconcile_orders.rs](../../svc/finance/src/modules/reconcile_orders.rs) `update_reconcile_item`（2 处 `own_txn`：明细写入事务 + 聚合重算事务）。
- **现状**：先更新 `finance.reconcile_items` 明细并提交，再用**另一条连接**的事务重算订单聚合金额；聚合那步用 `let _ =` 忽略失败，注释明确「原实现忽略该步失败，不影响明细更新结果」。同文件其余 8 个 handler 已在 2026-11-16 收敛到请求事务。
- **为什么不能直接收敛**：
  1. 并入请求事务 → 聚合 SQL 一旦失败就 abort 整个事务，明细写入被一起回滚，由「忽略失败」变成「整体失败」，业务语义改变；
  2. 若聚合仍用独立连接 → 读不到明细在请求事务中未提交的更新，聚合金额会按旧值计算（静默算错）。
- **需要的业务判断（未决）**：A. 接受「聚合失败即整体回滚」（口径收紧，需确认对账金额允许因此失败）；B. 改为同一事务内的显式聚合查询（改动 SQL 与失败处理，需确认聚合口径与性能）。
- **当前处置**：保留原两事务实现，不纳入本批收敛；该文件 `own_txn` 维持 2。
- **状态**：OPEN，不阻断，等业务口径确认后再动。
- **定案（2026-11-16，保留现状）**：维持现有「明细事务 + 聚合事务（`let _ =` 忽略聚合失败）」两段式语义，即上述 A/B/C 三方案中的 **C（不改）**，不做 A/B 重构。
  - 为什么不改：A（并入请求事务）把「忽略聚合失败」变成「整体失败」，直接降低对账录入成功率；B（同事务内聚合）要重写聚合 SQL，并在大单据下把行锁持有时间放大到整段聚合计算。两者都改变业务可观测结果，收益仅 `own_txn -2`，与风险不成比例。
  - 将来改的触发条件（命中任一再立项）：① 出现因聚合金额滞后导致的账实差异工单；② 业务方要求明细与汇总在同一事务内强一致；③ 连接池容量再次成为瓶颈，且只读观测证实这 2 条独立事务是主要占用。

## K13 finance settlement_center 的「提交后发布事件」与请求事务复用冲突 —— OPEN（2026-11-16 登记，需定发布时机方案）

- **位置**：[svc/finance/src/modules/settlement_center/service.rs](../../svc/finance/src/modules/settlement_center/service.rs) 5 个写函数：`create_reconciliation`、`manual_reconcile`、`create_settlement`、`approve_reconciliation`、`approve_settlement`（各 1 处 `own_txn`）。
- **现状**：这些函数写完本地快照后先 `scope.commit()` 再 `publisher.publish_event(...)`，失败入 ZSET 重试队列；注释（D6）明确「写快照已落库（scope.commit 已提交），此处仅发布」。同文件其余 17 处已收敛到请求事务。
- **为什么不能直接收敛**：请求事务的提交发生在 handler 返回 2xx 之后（`tenant_middleware` 的 `finalize_request_txn`），若改为 `scope_with` 复用请求事务，事件发布将**早于数据可见**：
  1. 消费方（erp / pm）收到事件后回读 finance 快照，在独立连接上看不到未提交行，事件被当成脏数据丢弃或重试失败；
  2. 若 handler 随后返回非 2xx，请求事务回滚，已发布事件描述一条不存在的单据（幻影事件）。
- **需要的方案（未决）**：A. 增加「提交后回调」机制（中间件在 commit 成功后统一 flush 待发事件），再把这 5 处并入请求事务；B. 接受发布早于提交，由消费方做「事件+回读不到则延迟重试」补偿；C. 维持现状（5 处保留独立事务 + 提交后发布）。
- **当前处置**：**已按 A 试点落地（2026-11-16），未推广**：
  - 通用钩子：[lib/shared-auth/src/middleware/tenant.rs](../../lib/shared-auth/src/middleware/tenant.rs) 新增 `PostCommitQueue` + task-local + `defer_post_commit()`；`tenant_middleware` 在 `transaction.commit()` 成功后 `flush()`，回滚/非 2xx/提交失败时 `discard()` 并记录 `discarded` 数量。
  - 试点范围：仅 [settlement_center/service.rs](../../svc/finance/src/modules/settlement_center/service.rs) 的 5 个函数改为入队（`publish_after_commit`）；发布失败仍走原 `commit_retry::push_retry_typed` ZSET 重试，未新造重试；无请求上下文（后台/CLI 直调 service）时回退为立即发布，语义不变。
  - 未推广：其他服务的发布路径一行未改；`tenant_middleware_no_txn` 不设该队列，行为不变。
- **验证**：`cargo test -p topems-shared-auth --lib request_finalizer_tests` 7 passed，其中 `discard_drops_post_commit_actions` 证明回滚丢弃后动作不会补发；`cargo check -p topems-finance` 通过；`cargo test -p topems-finance --lib` 1094 passed / 3 failed（forecast_v53 测试库权限，与本改动无关）/ 1 ignored；门禁 finance `own_txn` 64 → 59，settlement_center 归零。
- **状态**：A 方案试点完成、未推广；推广到其他服务需单独评估（不在本次范围）。
- **定案（2026-11-16，M-3：不推广）**：`PostCommitQueue` 保持 finance `settlement_center` 5 处试点，**不推广**到其他服务；`tenant_middleware_no_txn` 服务维持「写后立即发布」现状，行为不变。
  - 推广前置条件（三条同时满足才立项）：① 试点观测窗口 ≥ 4 周且覆盖月末结算高峰，`discarded` 计数为 0（无「回滚丢弃」）；② 试点发布失败率不高于推广前基线（ZSET 重试入队率），且无「事务回滚但事件已发」的幻影事件样本；③ 事件丢失判据成立——消费方（erp / pm）回读不到已发事件的样本数为 0。
  - 未满足前任一服务不接入；满足后仍需按服务单独评估（每个服务的事件消费语义不同），不随 M-1 一并推进。

## K14 finance 批量导入/批量删除的「逐行独立事务 + 部分成功」语义 —— RESOLVED（2026-11-16，按「放宽 + SAVEPOINT」落地）

- **位置**：[svc/finance/src/modules/mod.rs](../../svc/finance/src/modules/mod.rs)：
  - `import_opening_balances`（2 处：逐行 `read_scope` 校验科目 + `write_scope` 插入，每行独立提交，失败行计入 `failed_count` 并继续下一行）；
  - `batch_delete_vouchers`（1 处：循环内每个 id 一个 `scope()` 独立提交，失败 id 静默跳过）。
- **问题**：直接并入请求事务后，任一行 SQL 报错会让 PostgreSQL 事务进入 aborted 状态，后续行全部失败；最终返回 200 时中间件提交失败会整体回滚，与「部分成功 + 逐行错误明细」语义冲突。
- **落地方式**：
  1. [lib/shared-db/src/scope.rs](../../lib/shared-db/src/scope.rs) `Db::scope_with` 的事务形参由 `&mut Transaction<'static, Postgres>` 放宽为 `&mut Transaction<'_, Postgres>`（内部只保存 `&mut PgConnection`，`ScopedTxn` 生命周期数量不变，全部既有调用点零改动）；
  2. 新增 `Db::scope_savepoint(&mut Transaction<..>)`：内部 `Acquire::begin` 开 SAVEPOINT，`commit()` = `RELEASE SAVEPOINT`，`rollback()` = `ROLLBACK TO SAVEPOINT`，未收尾时由 sqlx 在下次语句前执行回滚；同样叠加 `SET LOCAL search_path` 与请求租户 GUC；
  3. 两个函数改为「请求事务 + 逐行 SAVEPOINT」：失败行 `rollback()` 到本行保存点后继续下一行，`failed_count`/`errors`/静默跳过与返回码口径完全不变；`import_opening_balances` 的只读校验保存点统一用 `rollback()` 收尾（无写入，且能把连接从 aborted 状态恢复）。
- **验证**：
  - 新增集成测试 [lib/shared-db/tests/scope_search_path_it.rs](../../lib/shared-db/tests/scope_search_path_it.rs) `scope_savepoint_isolates_failed_rows`：行 1 成功、行 2 主键冲突（`duplicate key ... sp_pilot_pkey`）、行 3 继续写入成功，最终 `ids = [1, 3]` —— 证明失败行不落库、失败后外层事务仍可用；临时表随事务回滚消失，无持久副作用。实跑（本地 PG 18）通过。
  - 同文件既有 7 个用例全部通过（8 passed），证明放宽生命周期与新增入口未破坏既有 `scope_with` 行为。
  - `cargo check`：`topems-shared-db` / `topems-shared-auth` / `topems-finance` / `topems-pm` / `topems-crm` 全部通过，0 warning。
  - `cargo test -p topems-finance --lib`：1094 passed / 3 failed（forecast_v53 测试库权限，改动前即存在）/ 1 ignored，无新增失败。
  - 门禁：finance `own_txn` 12 → 9（本文件 3 处归零）。
- **状态**：RESOLVED（试点）；`scope_savepoint` 未被其他服务使用。

## K15 `search_logs.duration_ms` 口径未定，写入侧写死 0 —— RESOLVED（2026-11-16，定口径并修写入点）

- **定案**：`duration_ms` 填**服务端处理耗时**，毫秒整数；未采集写 **NULL**，不写 0，也不用客户端耗时冒充。
- **现状核查**：全仓 `search_logs` 写入点只有 1 处——[svc/search/src/handlers.rs](../../svc/search/src/handlers.rs) 搜索 handler 的后台双写（`tokio::spawn` 内 `INSERT INTO public.search_logs`），原实现 `VALUES ($1,$2,$3,$4, 0)` 写死 0，违反定案。
- **改动**：在 handler 入口取 `Instant::now()`，在调度后台写之前定格 `elapsed_ms = started_at.elapsed().as_millis()`，以第 5 个参数绑定写入；后台双写与网络传输不计入该值。列本身允许 NULL（`20261115142400_public_platform_3tables_25cols.sql` 中 `duration_ms integer DEFAULT 0`，`is_nullable=YES`），后续若某条路径无法采集，按定案写 `NULL` 而非 0。
- **读取侧影响**：`/suggestions` 只按 `query` 做 `GROUP BY` 词频，不消费 `duration_ms`，无兼容影响。
- **验证**：`cargo check -p topems-search --all-targets --offline` 通过。
- **状态**：RESOLVED（口径 + 唯一写入点）。

## K16 flow 变量写入不校验 `instance_id` / `task_id` / `workflow_id` 归属 —— 实例维度 RESOLVED（2026-11-17，提交 `5a66579f5`）；task/global 维度 OPEN

- **位置**：
  - [svc/unified-core/src/modules/flow/variable.rs](../../svc/unified-core/src/modules/flow/variable.rs) `upsert_variable`（单键写入）与 `set_instance_variables_batch`（批量写入）调用链；
  - 路由：[svc/unified-core/src/routes/flow.rs](../../svc/unified-core/src/routes/flow.rs) 的 `POST /variables/instance/{instance_id}`、`POST /variables/instance/{instance_id}/{key}`、`POST /variables/task/{task_id}/{key}`、`POST /variables/global/{workflow_id}/{key}`。
- **现状**：写入只依赖 RLS 约束 `tenant_id`，SQL 不校验 `instance_id` / `task_id` / `workflow_id` 是否属于当前租户或是否存在。2026-11-17 克隆库端到端实测：租户 B 对租户 A 的实例 id 调用 `POST /variables/instance/{A 的实例}/amount` 返回 **200**，并在 `core_flow_variables` 落下一行 `tenant_id=B、instance_id=A 的实例` 的数据；A 侧因 RLS 看不到该行，B 读 A 实例变量也看不到 A 的数据。跨租户跳实例的 `skip` 等实例写操作已返回 404，仅变量写入缺这层校验。
- **影响**：
  1. 数据完整性：产生指向他租户实例的孤儿/脏变量行，租户内统计与变量聚合会把它算进 B，但实际业务对象属于 A；
  2. 语义误导：调用方拿到 200，误以为写入了目标实例；
  3. 不构成读取越权（RLS 仍隔离），但为后续跨租户关联查询/服务通道聚合埋下脏数据；
  4. 批量接口可一次性写入多条，放大面更大。
- **修法（建议，先不实施）**：
  1. 在写入前做归属校验：`SELECT 1 FROM core_workflow_instances WHERE id=$1 AND deleted_at IS NULL`（task/global 分别校验 `core_workflow_tasks` / `core_workflows`），查询走同一请求事务 `ScopedTxn`，租户谓词由 RLS 保证；服务身份则显式带 `tenant_id = $2`；
  2. 校验失败返回 404（与实例写操作一致），不落任何行；批量接口整批 400/404 或返回逐条失败明细（按 D-01 口径，整批回滚）；
  3. 仅补校验，不改 upsert 的 `ON CONFLICT` 口径与历史表写入。
- **验证方式（修后）**：
  1. 克隆库：B 写 A 实例变量 → 404，`core_flow_variables` 无新增；A 写本租户 → 200；B 读 A 实例变量 → 空；
  2. 服务身份按显式租户写 → 200，跨租户写 → 404；
  3. 批量接口含 1 条越权 id → 整批回滚、无部分成功；
  4. 复跑 `check-txn-write-non2xx.py`、`cargo check -p topems-unified-core`、阶段三端点矩阵无 0 行回归。
- **状态**：实例维度 RESOLVED（2026-11-17，提交 `5a66579f5`）；task/global 维度仍 OPEN（本轮未动，按同一修法后续处理）。不阻断当前窗口（生产 flow 表 0 行，无存量脏数据）。
- **实际修法（2026-11-17）**：新增 `instance_owned_by_request(&mut ScopedTxn, Uuid)`，在同一请求事务内查 `public.core_workflow_instances`：`id=$1 AND deleted_at IS NULL AND (COALESCE(app.rls_system,'off')='on' OR tenant_id = (NULLIF(app.tenant_id,''))::uuid)`，与表策略同型、租户为空即 fail-closed。`set_instance_variable` 与 `set_instance_variables_batch` 在写前调用；失败返回 404「流程实例不存在」，不落任何行；批量在循环前一次性校验，项级失败仍走既有整批回滚。
- **自测读数（克隆库 `m2_dryrun_20261116`）**：
  1. 修复前复现：租户 B 直接插入 `tenant_id=B / instance_id=A` → `INSERT 0 1`（脏行可落）；
  2. 归属谓词五档：GUC 未设 `0`、空串 `0`、A `1`、B `0`、系统通道（`rls_system=on` + B）`1` → B 走 404 分支，不再产生脏行；
  3. `cargo check -p topems-unified-core --all-targets` 通过；全仓 `--all-targets` 0 error；`check-pool-direct-system-scope.py`、`check-txn-write-non2xx.py` 均 OK；
  4. 夹具清零（`core_flow_variables` 中 `k16-%` 0 行、实例 0 行）。

## K17 平台超管执行 `run_quality_check` 必 500（`tenant_of=None` 落全零租户，被严格 RLS 拒绝） —— OPEN（2026-11-17 登记，不修，不阻断）

- **位置**：
  - [svc/master-data/src/modules/quality_v51.rs](../../svc/master-data/src/modules/quality_v51.rs) `tenant_of()` 与 `run_quality_check()`；
  - 端点：`POST /api/master-data/quality-v51/checks`（服务前缀 `/api/master-data`，模块 `create_routes()` 内 `/quality-v51` + `/checks`）。
- **触发条件**（两者同时满足）：
  1. 调用方 `claims.is_superuser = true`（平台超管，需带 `x-tenant-id` 才能进入租户作用域）；
  2. 走 `run_quality_check` 的**写路径**（POST `/checks`），该路径会把结果写入 `master_data.mdm_quality_checks`。
- **链路**：`tenant_of(&claims)` 对超管固定返回 `None` → 写入绑定 `tenant.unwrap_or_else(uuid::Uuid::nil)` → `tenant_id = 00000000-0000-0000-0000-000000000000`；而 `master_data.mdm_quality_checks` 在生产是 `ENABLE + FORCE` 严格策略（`app.rls_system='on' OR tenant_id = app.tenant_id`），请求 GUC 是所选真实租户 → 全零行命中 `WITH CHECK` 失败 → PG `42501`（`new row violates row-level security policy`）→ handler `ApiResponse::server_error` 返回 **500**。
- **影响面**：
  - 只影响该端点的超管写入：`POST /api/master-data/quality-v51/checks`。同模块 `GET /checks`（`list_quality_checks`）与 `GET /checks/{entity_type}/{entity_id}` 只读，不受影响；
  - 普通租户用户（`is_superuser=false` 且 `tenant_id` 有值）不受影响，写入落本租户；
  - 失败是 **fail-closed 幂等失败**：不产生脏行、不产生部分写入（写入前即被 RLS 拒绝），但调用方拿到 500 而非 4xx；
  - 生产现状：`master_data.mdm_quality_checks` 0 行、`mdm_quality_rules` 0 行，暂无存量脏数据；超管当前也无法用它产出数据。
- **风险**：功能可用性（超管看板/手动质检报 500）+ 语义错误（应为 4xx/按选定租户落库，而不是全零租户）。
- **建议修法（未实施）**：
  1. `tenant_of` 的「超管 → None」只适用于**读**；写入侧改为「超管必须显式选定租户」，即从 `claims.tenant_id` 取租户（`x-tenant-id` 中间件已强制要求），拿不到则 400；
  2. 或超管写入走 `Db::scope_system()` 并显式绑定 `tenant_id = 选定租户`，同时把 `unwrap_or_else(nil)` 全量替换为 `ok_or(...)`，让「无租户」在编译期/运行期早失败；
  3. 同步排查 `metadata_v60.rs` 等其它 `tenant.unwrap_or_else(nil)` 写入点（同类缺陷面，未登记为独立条目）。
- **状态**：OPEN，仅登记，不改代码、不阻断当前窗口。

## K18 scm `review_valid_until` 仍以 `Option<String>` 承载日期 —— OPEN（2026-12-07 登记，同日按 main 现状收窄）

- **来源**：PR #287（run `47698114061`）date-type-audit 门禁（job `146242068372`）失败归因。
- **现状核对（2026-12-07，main）**：`reviewed_on` 已是 `Option<NaiveDate>`（[po_health_supplier_scorecard.rs:138](../../svc/scm/src/modules/po_health_supplier_scorecard.rs#L138)），原登记点已合规，不再作为本条对象；仍残留的是 `review_valid_until: Option<String>`（同文件 140），值来自 202 行 / 278 行 `valid_until::text` 与 306 行 `try_get("valid_until")`。故本条目收窄为「`review_valid_until` 用 String 承载日期」。
- **现象**：日期以字符串过界，前端只能按文本比较/排序；与服务端 `(CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Shanghai')::date` 的口径存在格式与时区两处错位面。
- **修复方向（未实施）**：实体改 `Option<NaiveDate>`，SQL 侧两处 `RETURNING ... valid_until::text` 去掉 `::text`；`review_days_left: Option<i64>` 保持。
- **与本批关系**：非 finance 批次回归。本批 diff 仅 10 个 finance `.rs` 的 security 注解行 + `ratchet.json`，未触碰 scm；本地复跑 date-type-audit 为绿，远端命中行属 main 既有 scm 类型债。
- **状态**：OPEN（范围已收窄为 `review_valid_until`），不放宽门禁基线。

## K19 erp `elimination_flow` 测试调用漏传 `db: &Db`（4 处 E0061） —— RESOLVED（2026-12-07 由 #326 修复合入）

- **来源**：PR #287 run `47698114061`，db-tests（job `146242068305`）编译中断；Rust Tests / Rust Coverage 同因连带。
- **位置**：[svc/erp/src/modules/consolidation/elimination_flow.rs](../../svc/erp/src/modules/consolidation/elimination_flow.rs)。
  - 生产签名：`reconciliation_core(db: &Db, txn, scope_id, period, period_end)`（674，5 参）；`preview_core(db: &Db, txn, scope_id, period, period_end, ...)`（821，6 参）。
  - 测试 mod 内 4 处调用漏传首个 `db: &Db` 参数：E0061「takes 5 but 4 supplied」调用点 1419:23（定义 674:21）；E0061「takes 6 but 5 supplied」调用点 1428:23 / 1473:23 / 1517:23（定义 821:21）。
- **现象**：函数签名已加 `db: &Db` 句柄，但测试调用点未跟上，test target 编译失败；db-tests 跑到 erp 即 `set -e` 中断，finance/unified-core 未执行。
- **修复（已实施）**：测试调用点补传测试内构造的 `Db` 句柄（`&db`），使实参与签名一致；属测试代码漂移，不改生产事务语义。已由 PR #326（merge commit `f2be59ae1`，2026-12-07 03:45Z）合入 main；main 上 4 处调用点（1419 / 1428 / 1473 / 1517）已带 `&db`。
- **与本批关系**：非 finance 批次回归，本批未触碰 erp。
- **状态**：RESOLVED，仅留档归因。

## K20 RLS 策略引用缺失角色 `topems_app` —— 待 CI 复核（2026-12-07 登记，同日按新快照修正锚点）

- **来源**：PR #287 run `47698114061`，runtime SQL contract 门禁（job `146242068414`）exit 3。
- **原锚点（旧快照）**：`fixtures/full_schema_contract.sql:61820`，策略 `scm_po_health_followup_escalations_tenant_isolation ... TO topems_app`，导入期报 `role "topems_app" does not exist`。
- **现状核对（2026-12-07，fixture 已由 #315 按生产库重生成）**：
  - 新快照 45,265 行（旧快照为 2,977,286B / 61,820 行量级），`grep -c topems_app` = **0**；
  - 同一策略现在在 44,562 行为 `CREATE POLICY scm_po_health_followup_escalations_tenant_isolation ON scm.po_health_followup_escalations USING (...) WITH CHECK (...)`，**无 `TO` 子句**（默认 PUBLIC），不再引用该角色；
  - 本机新建库实跑 `psql -v ON_ERROR_STOP=1 -f fixtures/full_schema_contract.sql` → **exit=0**，落库 1,120 张表，未出现角色缺失报错。
  - 结论：原报错形态在当前快照上不可复现，根因里「快照带 `TO topems_app`」这一侧已消失。
- **修复方向**：若 CI 复跑仍红，优先查该 job 的角色初始化（对照 migration-test job 的 `CREATE ROLE topems_app NOLOGIN`），而不是改快照；转绿后把本条置 RESOLVED。
- **与本批关系**：非 finance 批次回归，本批未触碰 schema/迁移/快照。
- **状态**：OPEN（待 CI 复核），不据此放宽任何基线。

## K21 27 条 `/api/core/*` 路由 live 有 / spec 无，覆盖漂移 —— RESOLVED（2026-12-08 全量收口）

- **来源**：PR #287 run `47698114061`，OpenAPI Contract Gate W6-C（job `146242068441`）失败归因。
- **coverage 读数**：live 5881 / openapi paths 5664；missing 217 = 假缺口 0 + 设计豁免 190 + **待办新现 27**；extra 0。
- **27 条新漂移（全部 `/api/core/*`，无一 finance）**：
  - `GET /api/core/file/files/stats`
  - `GET /api/core/monitor/analysis/departments`、`/analysis/trend`、`/analysis/users`
  - `GET /api/core/monitor/instances/{p}`、`/api/core/monitor/sla-compliance`
  - `GET /api/core/tasks/my/cc`、`/my/count`、`/my/created`、`/my/involved`
  - `GET /api/core/tasks/{p}/attachments`、`/comments`、`/history`、`/timeline`、`/variables`
  - `GET /api/core/v1/rate-limit/config`、`/config/anti-replay`
  - `POST /api/core/approval-tasks/{p}/approve`、`/reject`
  - `POST /api/core/monitor/instances/{p}/force-complete`、`/force-terminate`
  - `POST /api/core/tasks/{p}/attachments`、`/comments`、`/urge`、`/variables`
  - `PUT /api/core/v1/rate-limit/config`、`/config/anti-replay`
- **修复方向（未实施）**：逐端点补注并注册到 openapi（真缺口）；若为 AST 假阳性则附线上实测证据登记 `docs/api/route-graph-known-gaps.json`；若属设计豁免则写入 `baseline.classification.design_exemptions` 并写明 reason。不得放宽 coverage 基线。
- **与本批关系**：非 finance 批次回归。本批未新增/删除任何路由；本地 route-annotation-path strict 自核 [OK]、漂移 0。
- **2026-12-07 根因①收口（5 条）**：
  - 根因细分三类：①注解缺失 / 路径段错误（本批修）；②handler 多路径复用，单注解覆盖不全（tasks/my/* 4 条，待办）；③注解前缀含 flow/iam 段、coverage 归一不含（tasks/{p}/*、approval-tasks 共 18 条，待办）。
  - rate-limit `GET/PUT /iam/v1/rate-limit/config`、`/config/anti-replay` 4 条：原 0 注解，补 `#[utoipa::path]` 并登记进 unified-core 聚合 `openapi.rs`；后端门 `system:rate-limit:read/write` 为种子 ILLEGAL 漂移码（另案治理），注解先对齐合法粗码 `system:read/write`。
  - `GET /api/core/file/files/stats`：注解 path 段由 `/file/stats` 修正为 `/file/files/stats`；同源兼容别名 `GET /api/core/file/stats`（`/stats` 静态别名）归 `legacy-alias` 设计豁免，不重复登记文档。
  - 实测复核：待办 27 → **22**，新出现 0，extra 0，coverage ✅ PASS；棘轮空占位持平、占位守卫 ✅。
- **2026-12-08 全量收口（A/C/D 类 + 基线清理）**：
  - **A 类 9 条 task_contract**（comments/attachments/variables/history/timeline/urge 的 GET/POST）：补 `openapi.rs` 聚合注册并重生快照，#524 已合并（merge `0db19b52a`）。
  - **gaps 陈旧登记清理**：#551 删除 #524 已覆盖但残留在 `missing_in_openapi` 的 9 条历史待办（merge `c2113f6cf`）。
  - **C 类 13 条双路由复用别名**：同一 handler 被 A/B 两套路由复用、utoipa 单注解只能覆盖 A 套；为 B 套新增纯委托薄 wrapper（独立注解，security/params/responses 沿用原 handler），路由改指 wrapper，A 套与原注解不动。覆盖 tasks/my 4、approval-tasks approve/reject 2、monitor analysis/sla/force/实例详情 7；#572 已合并（merge `80c40edd9`），openapi.json +13 path；K21 目标路径（tasks/approval/monitor/instance）coverage 待办归零，棘轮 79/79、占位守卫 PASS。
  - **D 类 `GET /api/integration/external-erp`（基线独立误登记，非原始 27 条）**：经最新 route-graph 导出与后端源码核实，裸根路径为前端 SPA 菜单路由（`apps/web/src/module-configs/integration/config.ts` 的 `externalErp`），后端仅挂载 `/external-erp/connections/*`、`/sync*`、`/export/*` 等子路径（均已补文档），当前 AST 已不抽出该裸路径；属 `missing_in_openapi` 陈旧误登记，直接清空。不登记 `design_exemptions`——豁免面向“线上存在但不进契约”的真实端点，裸根后端不存在。
  - 最终 `gaps.missing_in_openapi` 中 K21 相关条目全部清零。注：2026-12-08 用最新 route-graph 全量 AST 复跑时，全仓另有 `/api/communication/notification/*` 约 52 条新漂移（notification 收口并行批次，见 #580），以及 #581/#583 新增 form 端点的 spec 同步，均不属 K21（`/api/core/*`）范围，由对应批次处理；K21 子集无新增。
- **状态**：RESOLVED（2026-12-08）。原始 27 条 = 根因①5 + A 类 9 + C 类 13，全部收口；另清理基线中独立的 D 类前端误登记。K21（`/api/core/*`）范围内无遗留真缺口；全仓其他模块漂移另案。

## K22 Rust Tests / Rust Coverage 在列清单阶段守卫 panic（`TEST_DATABASE_URL` 未注入）—— FIXED（2026-12-07 合入 main）

- **位置**：`.github/workflows/ci.yml` 的 `rust-test` 与 `rust-coverage` 两个 job（job 级 `env` 缺 `TEST_DATABASE_URL` / `TOPEMS_TEST_DSN`）。
- **现象**：含 `#[sqlx::test]` 的 crate 二进制在**启动 / nextest 列清单（`--no-run`）阶段**就 panic（SIGABRT / exit 101、104），`Rust Tests`、`Rust Coverage` 红，`Quality Gate` 连带红。
- **根因**：
  1. 测试侧 `[test-dsn]` 守卫**只认 `TEST_DATABASE_URL`，且明确不回退 `DATABASE_URL`**（各 crate 测试内 `std::env::var("TEST_DATABASE_URL").expect("[test-dsn] 未设置 … 禁止回退到 DATABASE_URL 或硬编码开发库")`，如 `svc/lims/tests/integration_tests.rs`、`svc/unified-core/tests/tenant_admin_scope_test.rs`）；两个 job 此前只在个别 step 内设 `DATABASE_URL`，job 级没有 `TEST_DATABASE_URL` → 列清单阶段（尚未进入 step 的 `env` 覆盖范围）即被守卫拦住；
  2. `portal` 的 `retired_routes` 自读 `TOPEMS_TEST_DSN`，同样从未注入。
- **修法（已实施）**：两个 job 的 job 级 `env` 注入 `TEST_DATABASE_URL` 与 `TOPEMS_TEST_DSN`，均指向 service 已建的 `topems_test`（`postgres://topems_test:topems_test_secret@localhost:5432/topems_test`），覆盖 `--no-run` 列清单阶段；不动守卫、不回退 `DATABASE_URL`、不改 service / 角色。
- **守卫生产特征校验**：库名 `topems_test`、用户 `topems_test`、主机 `localhost` 均不命中生产指纹白名单，注入不会触发「疑似生产」拒绝。
- **验证**：`Rust Tests` / `Rust Coverage` 两个 job 的 `env` 与 `services.postgres` 的 `POSTGRES_USER/PASSWORD/DB` 逐项对齐；守卫口径由 `svc/lims/tests/integration_tests.rs:12`、`svc/unified-core/tests/tenant_admin_scope_test.rs:317` 的 `[test-dsn]` expect 文本确认（无 `DATABASE_URL` 回退分支）。
- **状态**：FIXED，随 CI 配置入库；后续新增含 `#[sqlx::test]` 的 crate 不需要再补注入。

## K23 erp `elimination_flow` 4 例 DB 集成测试缺 RLS 请求租户上下文（运行期 `RLS context missing`）—— RESOLVED（2026-12-07 本地回归 + CI erp 段复核转绿，随 PR #363 合并 main）

- **来源**：PR #326（run `47742064680`，DB integration job `146376104850`）；门禁 Gate L / Rust Lint / Rust Smoke 均绿，E0061 编译债已由 K19/#326 消除；启用 RLS fail-closed 断言后 DB integration 949 passed / **4 failed**。
- **位置**：[svc/erp/src/modules/consolidation/elimination_flow.rs](../../svc/erp/src/modules/consolidation/elimination_flow.rs) 测试 mod 4 例：
  - `scan_only_produces_candidates_for_eligible_company_pair`
  - `reconciliation_marks_difference_and_preview_blocks`
  - `preview_equal_confirmed_pair_is_not_blocked`
  - `disputed_pair_is_blocked_and_not_eliminable`
- **现象**：`Result::unwrap()` on `Err: Db(Protocol("RLS context missing: 无租户上下文，禁止执行租户数据查询；后台任务/脚本请改用 Db::scope_system()/scope_read_system() 或按租户遍历"))`。
- **根因**：4 例各自裸 `pool.begin()` + `Db::new(pool.clone(), "erp, public, shared")` 直调 `scan_core` / `reconciliation_core` / `preview_core`；core 内 `db.scope_with(txn)` → `apply_request_tenant()` 读取 task-local `current_request_tenant()`。测试绕过请求中间件、未注入上下文，被 M-1 fail-closed 断言拦下。**非编译债**（all-targets 编译绿）、**非生产业务缺陷**（生产由 `tenant_middleware` 注入上下文）；属旧测试夹具未适配 RLS fail-closed 断言的残留债——#326 编译修复把原先被编译错误挡住的用例暴露到运行期。
- **修复（已实施）**：测试体用 `scope_request_tenant(RlsRequestTenant { tenant, system: false }, async { … })` 包裹 core 调用及同事务内的二次 `fetch_all` 查询，注入 task-local 租户；对齐 `svc/unified-core/tests/documents_e2e.rs` 现成范式；不改生产事务语义，不改 core 签名。测试专用导入下沉到 `mod tests`（`#[cfg(feature = "db-tests")]` 守卫）。
- **验证**：本地 `topems_test_runner` 库（7 张夹具依赖表齐备）`cargo test -p topems-erp --lib --features db-tests -- elimination_flow` → **10 passed / 0 failed**，含原 4 例；`cargo fmt --check`、`cargo clippy --lib --features db-tests` 均绿。
- **CI 复核（2026-12-07，PR #363 run `47760757909`，DB integration job `146449562946`）**：erp 段 `test result: ok. 953 passed; 0 failed`，原 4 例 `scan_only_produces_candidates_for_eligible_company_pair` / `reconciliation_marks_difference_and_preview_blocks` / `preview_equal_confirmed_pair_is_not_blocked` / `disputed_pair_is_blocked_and_not_eliminable` 均 **ok**，`RLS context missing` 已消除。该 job 整体红由 finance/crm 共享库缺表（42P01）的既存债导致，见 **K24**，与本条 erp 用例无关。
- **与本批关系**：仅测试代码适配 RLS 上下文，未触碰生产链路、schema、迁移或快照。
- **状态**：RESOLVED（本地回归 + CI erp 段复核转绿）。

## K24 CI db-tests 共享库未初始化业务 schema，finance/crm 连共享库用例批量 42P01 缺表失败 —— OPEN（2026-12-07 登记）

- **来源**：PR #363 run `47760757909`，DB integration job `146449562946`：`test result: FAILED. 1309 passed; 95 failed; 1 ignored`。失败全部落在 `topems-finance` 段（voucher / report / reconciliation / voucher_generation / voucher_template 等 `b3_*_db_tests`），erp 段 `953 passed / 0 failed`。
- **现象**：panic 均为 `PgDatabaseError 42P01: relation "…" does not exist`，缺表归集：
  - `public.core_tenants`(32)、`public.core_user_roles`(1)；
  - `erp_receivables`(21)、`erp_collection_records`(5)、`erp.erp_master_data_refs`(1)；
  - `finance.core_finance_payment_approval_config`(6)、`finance.core_finance_aux_accounts`(6)、`finance.core_finance_accounts`(4)、`finance.core_finance_reconciliation_sessions`(3)、`finance.finance_voucher_templates`(2)、`finance.finance_voucher_generation_rules`(2)、`finance.core_finance_voucher_lines`(2)、`finance.core_finance_reconciliation_items`(2)、`finance.core_finance_ledger`(2)、`finance.finance_voucher_template_lines`(1)；
  - `crm.billing_records`(2)。
- **根因**：ci.yml `db-tests` job 仅建测试角色 `topems_db_test` 与**空库** `topems_db_test`，步骤内**没有**跑迁移、也没有导入 `fixtures/full_schema_contract.sql` 快照或业务夹具；而 finance/crm 这批用例是 `#[tokio::test]` + `PgPool::connect(TEST_DATABASE_URL)` 直连共享库，`seed_tenant_with_company_accounts` 等夹具只 `INSERT` 种子（假定 `public.core_tenants` / `hrm.companies` / `finance.*` 等表与 `finance.bootstrap_defaults()` 已存在），不在用例内 `CREATE TABLE`。空库下首条 INSERT 即 42P01。
- **与本批关系**：非 #363 回归。#363 diff 仅 `svc/erp/.../elimination_flow.rs` 测试体 + 本台账；未触碰 finance/crm 源码、迁移、快照。该债在 main 基线同型存在（共享库空 schema 是 CI 配置现状）。
- **修复方向（未实施）**：在 db-tests job 跑测试前，对 `topems_db_test` 初始化业务 schema（对齐本地 `topems_test_runner` 库：跑迁移链或导入全量 schema 快照 + 播种必要基础数据/角色）；与 `#[sqlx::test]` 自建临时库的范式区分清楚，不要让连共享库的用例依赖隐式已迁移环境。
- **状态**：OPEN，仅登记；不据此回退 K23 erp 段结论。

## K25 已合并 PR 的 CI workflow run 不收敛为 completed（僵尸 run 占并发槽） —— OPEN（2026-12-07 登记）

- **现象**：一批已 MERGED PR 的 CI run，其全部 job 已 `completed`（success 或个别 failure），但 run 整体状态仍 `in_progress`、`conclusion=null`、未完成 job 数 = 0；仍被计入活跃并发槽，阻塞后续 PR 的 Rust/DB 重 job 调度（长期 queued 不分配 runner）。
- **判定法**：`GET /actions/runs/{id}/jobs` 中 `completed` 数 = job 总数、`in_progress=0`、`queued=0`，而 run `status=in_progress` / `conclusion=null`，即僵尸（**jobs 必须 `?per_page=100` 拉全量**：默认首屏仅 30 条，会把仍在跑的重作业截掉，误判成"全部 completed"的假僵尸）；再 `gh pr list --head <branch>` 确认 PR 已 MERGED 后按口径 `gh run cancel` 释放槽位。
- **已处置（2026-12-07）**：累计手动 cancel 17 个僵尸 run，对应 PR 均已合并。第一批 14 个：#322 / #328 / #330 / #333 / #338 / #345 / #348 / #349 / #350 / #352 / #354 / #355 / #359 / #361；第二批（#414 推送后复核）3 个：#362（fix/gitleaks-incremental，run `47759809376`）/ #363（fix/erp-elimination-test-context，run `47760757909`）/ #372（fix/erp-announcement-e2e-category，run `47764069572`），三者 job 均 30/30 completed、running=0、queued=0，PR 状态 MERGED。另有 3 个同型残留 run（feat/i18n-scm-setting-pages / chore/i18n-hardcoded-batch3 / batch2）head_sha 未并入 main、远端分支已删，判为未合并废弃分支，按保守口径未取消。
- **2026-12-08 第三批（复核更正）**：当日 `gh run cancel` 处置的 2 条 run 对应 PR 均已 MERGED（#525 `style/fmt-finance-mes-20261207`，run `47852461545`；#514 `ci/injectable-full-scan`，run `47838291011`），API 均返回 submitted，两 run 于 04:33:38 / 04:34:12 CST 收敛为 `completed/cancelled`，并发槽已释放。但**初始"僵尸"判定不成立**：当时依据的是 `jobs` 默认首屏 30 条（`47852461545` 21 success / 7 skipped / 2 failure、`47838291011` 25 success / 1 skipped / 4 failure），而两条 run 实际各 **49 个 job**；补 `?per_page=100` 后可见 `Rust Tests`（`47852461545` 19:15:46Z 起、`47838291011` 18:07:44Z 起）与 `Rust Coverage` 仍在 `in_progress` 60+ 分钟，属长跑重作业被并发槽挤压，不是 run 聚合失联。cancel 终止了这两条仍在跑的 Rust 作业（对应 PR 均已合入，无代码影响）；终态 `47852461545` = 21 success / 20 skipped / 3 failure / 5 cancelled，`47838291011` = 31 success / 8 skipped / 6 failure / 4 cancelled。
- **根因（未定位）**：workflow 各门禁 job 仅 `needs: changes`，无最终聚合/汇总 job 串联；初步指向平台侧 run 完成回调/状态回写丢失（run 聚合门禁 job 未触发，或 GitHub 回写异常）。workflow 配置层面尚未发现缺聚合 job 的硬缺陷。
- **风险**：僵尸持续占用 GitHub-hosted 并发槽，新 PR 重 job 排队积压；手动 cancel 只是缓解，不收敛根因。
- **修复方向 A（已实施 · 2026-12-08）**：`ci.yml` 末尾新增 `ci-converge` 收敛锚点 —— `needs` 覆盖其余全部 49 个 job、`if: always()`、不 checkout / 不起服务 / 不判门禁，恒绿退出；它给 run 一个必然最后执行并结束的终态节点，使 run 收敛为 `completed` 而不再悬空占槽。配套漂移防线：`environment-check` 解析 `ci.yml`，锚点缺失 / `if` 非 `always()` / `needs` 漏覆盖任何 job / 引用不存在 job，任一即红。
- **修复方向 B（未实施）**：根因排查（run 收敛事件链路：聚合门禁 job 是否被 `if` 跳过 / webhook 回写丢失）；必要时再加定时清理僵尸 run 的脚本兜底。
- **状态**：OPEN；收敛锚点已落地（`ci-converge`），需观察后续已合并 PR 的 run 是否仍出现不收敛；根因与定时兜底脚本仍未实施。

## K26 finance `/api/finance/expense-limits/*` 4 条路由 OpenAPI 覆盖漂移 —— RESOLVED（2026-12-08 复核：spec 已覆盖、coverage 无新漂移）

- **来源**：PR #363 run `47760757909`，OpenAPI Contract Gate W6-C job `146449562811`：`实测 missing 221 = 假缺口 0 + 设计豁免 190 + 待办 31；待办拆分 已登记 27 + 新出现 4`，新现 4 条全为 finance expense-limits：
  - `GET /api/finance/expense-limits`、`POST /api/finance/expense-limits`、`PUT /api/finance/expense-limits/{p}`、`DELETE /api/finance/expense-limits/{p}`。
- **现状核对**：4 条路由在 `origin/main` 源码已存在（`svc/finance/src/modules/expense_limits.rs:155/280/352/434`，`svc/finance/src/modules/mod.rs:11474/11490`），但未补 OpenAPI 注解、也未登记 `docs/api/route-graph-known-gaps.json` 或 baseline 设计豁免。
- **复核结论（2026-12-08，RESOLVED）**：上条“未补 OpenAPI 注解”系误判——4 条路由的 `#[utoipa::path]`（含 security/params/request_body/responses）自 #328（`b30e3fd3d`）起即存在，位于 `expense_limits.rs:152/277/349/431`（handler 函数在 `169/290/364/443`）。`docs/api/openapi.json` 已含 `/api/finance/expense-limits`（GET/POST）与 `/api/finance/expense-limits/{id}`（PUT/DELETE），POST/PUT 带 `ExpenseLimitUpsert` 请求体、200 响应与 Bearer 权限；`docs/api/openapi-baseline-gaps.json` 已无该 4 条。本地 `check-openapi-coverage.cjs`（route-graph AST）实测 missing 204、新出现 0、`✅ PASS`；#524（run `47847901112`）OpenAPI Contract Gate W6-C pass。12-07 #363 当时的“新出现 4 条”是注解已在但聚合 spec 未重生成的瞬时缺口，后续 #493/#524 等重生成 spec 后消除；无需再改代码或放宽 coverage 基线。
- **与本批关系**：非 #363 回归；#363 diff 不含 finance 路由/注解。与 K21（27 条 `/api/core/*`）同属 OpenAPI 覆盖漂移谱系，前缀与模块不同，独立登记。
- **修复方向（未实施，已由后续 spec 重生成完成）**：逐端点补注并注册到 openapi（真缺口）；若为 AST 假阳性附线上实测证据登记 known-gaps；若属设计豁免写入 `baseline.classification.design_exemptions` 写明 reason。不得放宽 coverage 基线。
- **状态**：RESOLVED（2026-12-08 复核）。注解、聚合 spec、coverage 基线与 CI gate 均已覆盖，无遗留动作。

## K27 Glossary Gate runner 缺 pnpm 可执行文件，job 在脚本执行前失败（环境配置债） —— RESOLVED（2026-12-07 首绿验证通过）

- **来源**：PR #363 run `47760757909`，Glossary Gate job `146434408055`（当时该 job 仍挂在 CI 大工作流里）：`##[error]Unable to locate executable file: pnpm. …`，job 在 `verify-glossary --strict` 步骤前失败退出。
- **复核（2026-12-07 二次核实，纠正本台账上一版的错误结论）**：该债**没有**随拆分消失。独立工作流 `.github/workflows/glossary-gate.yml`（`385724ac3` 落地）至今 100 次运行：success **0**、failure **26**、cancelled 46、未完成 19；逐条查失败运行（如 `47777721533`），失败步骤统一是 `Run actions/setup-node@v5`，日志明确 `package-manager-cache: true` 后报 `Unable to locate executable file: pnpm`。根因：`package.json:6` 声明 `"packageManager": "pnpm@9.15.9"`，setup-node v5 的 `package-manager-cache` 默认 true，会据此解析 pnpm；runner 未预装 pnpm、工作流也没 `pnpm/action-setup`。本工作流只跑纯 node 脚本，根本不需要包管理器缓存。
- **定性**：**CI 环境/action 配置债，非 glossary 内容漂移**。本地 `node scripts/ci/verify-glossary.cjs --strict` → exit 0（61 词条 / 67 命名空间 / 0 违规）。上一版把"未复现 pnpm 报错"记为已消失，是只抽了 cancelled 样本导致的误判，此处更正。
- **修复（#419 `e69d273c6` 已合入 main）**：`setup-node` 显式加 `package-manager-cache: false`，不再探测 pnpm，也不引入 `pnpm/action-setup` 这种无谓依赖；当前 `glossary-gate.yml:50` 已是该配置。
- **后续**：首绿已达成；剩余收尾为把 `Glossary Gate` 回填分支保护 required context（当前 `contexts=[]`，尚未回填）。
- **状态**：RESOLVED（#419 已关 `package-manager-cache`；main push 侧首绿 run `47800739281` / sha `a7fa1a11c`，2026-12-07 10:30:00Z `Glossary Gate` job success）。仅余分支保护上下文回填一项治理收尾，非缺陷本身。

## K28 迁移台账 WARN / 锁死区护栏（main 基线既存，归属 db 修复面） —— OPEN（2026-12-07 登记，docs PR 不处置）

- **背景**：anchor `20261207060000`；`<= anchor` 已应用迁移内容被 `checksums.txt` 锁死不得改，`> anchor` 前向补丁可改内容但须同步 checksum 与 manifest 登记。在对齐最新 `origin/main`（含 `298de5b0a`）的干净工作区复跑 `gen-manifest.sh --check` / `validate.sh --check`：`unregistered_pending=0`、`checksum_mismatch=0`、`checksum_missing=0`，登记/磁盘/checksums 三者一致，仅剩非阻断 WARN 与锁死区观察项，均非本 docs 台账提交引入（提交面仅台账 `.md`）：
  1. **【RESOLVED·登记面】`20261207150000_mes_work_orders_tenant_plan_start_index.sql` 漏登已收口**：本批排查时该迁移 `pending_forward_patches` 无 manifest 条目、checksums 无行（`unregistered_pending=1`）；main 提交 `1324505d8`（chore(db) 补登 150000）已补 to_apply 条目（effect/destructive_scan/note 齐全）+ checksum 行，ERR 消除。SQL 为 `CREATE INDEX IF NOT EXISTS idx_work_orders_tenant_plan_start ON mes.work_orders(tenant_id, plan_start_date, created_at DESC) INCLUDE(status) WHERE deleted_at IS NULL` + `ANALYZE`：纯覆盖索引、幂等、无 DML。
  2. **【RESOLVED·锁死区】`20260831191000_drop_erp_accounting_subjects.sql` checksum 已收口**：#402（`beeca9426`）撤回注释回退旧 blob；#417（`d02180770`，已合并）补回 checksums 旧哈希，磁盘与登记一致（`881d4e3b…`），validate 不再报该 mismatch。
  3. **【RESOLVED·#431 收口】`20261207160000_core_menus_path_alignment.sql` / `20261207170000_rls_failopen_hardening.sql` 漏登已补登**：#423（`ed98d3979`）带入时 `pending_forward_patches` 无 manifest 条目、checksums 无行；#431（`d9f133b16`，已合并）补 to_apply 条目 + checksum 行（160000 另补第二组破坏性标记），两条 ERR 消除。160000 为菜单 path 对齐前端路由的条件 UPDATE（幂等，生产 no-op，destructive-gate `allow`，kind UPDATE，owner web，ticket MENU-PATH-ALIGN）；170000 为 5 张表 RLS 由 fail-open 收敛 fail-closed（`DROP POLICY IF EXISTS` + `CREATE POLICY` 幂等，不动已应用迁移 `20261206093000` 字节）。
  4. **【RESOLVED·#435 收口】`20261207180000_mes_work_orders_created_id_index.sql` 漏登已补登**：#432（`0fcc44655`，keyset 深翻页配套索引）带入时 `pending_forward_patches` 无 manifest 条目、checksums 无行；#435（`298de5b0a`，已合并）补 to_apply 条目 + checksum 行 + docs 索引，ERR 消除。SQL 为 `CREATE INDEX IF NOT EXISTS idx_work_orders_tenant_created_id ON mes.work_orders (tenant_id, created_at DESC, id DESC) WHERE deleted_at IS NULL` + `ANALYZE mes.work_orders`：纯覆盖索引、幂等、无 DML，为既有 `idx_work_orders_tenant_created` 的超集（补 `id DESC` 决胜列供行比较）。
  5. **【WARN，非阻断】缺 down migration**：`20261207140000_finance_loan_menu_icon_align.sql`、`20261207150000_…index.sql` 无对应 `.rollback.sql`。
  6. **【WARN，非阻断】幂等性提示**：`20261207070000_finance_expense_limit_admin.sql`、`20261207120000_finance_loan_menu_icon.sql`、`20261207130000_finance_loan_menu_icon_system_scope.sql`、`20261207140000_…align.sql` 被 `validate` 列为 may not be idempotent（复核：120000/140000 为 `icon IS DISTINCT FROM` 条件 UPDATE，实际幂等，属静态启发式告警）。
- **勘误（相对初判）**：`20261207140000_…align.sql` 在 main manifest 已登记为 `to_apply`（非漏登）；`20261207120000_…menu_icon.sql` 当前非 checksum mismatch，仅幂等 WARN。初判的两条 checksum mismatch 来自工作区被回退的脏状态（已 stash 隔离，见 `stash@{0}`），不计入基线债。
- **边界**：本条仅台账登记，不在 docs PR 内回写 manifest/checksums、不改迁移 SQL；后续改动已应用（`<= anchor`）迁移注释前必须先评估锁死约束。
- **状态**：OPEN（仅剩非阻断 WARN）。两条 down migration 补齐由 db 修复面收口；180000 随 #435（`298de5b0a`）、160000/170000 随 #431（`d9f133b16`）、191000 checksum 随 #417（`d02180770`）、150000 登记面随 main `1324505d8` 收口。

## K29 Gate ST 在无前端依赖 runner 上 Props 棘轮 / mutation 自证恒红（顶层 `require('typescript')` 缺依赖即 exit 2） —— RESOLVED（2026-12-07 登记，#475 合入后 Gate ST 97 项自证全过转绿）

- **来源**：#466 `chore/db-drop-erp-core-erp-materials-20261207`（head `0c8c09a1a`）run `47810031794` / Gate ST job `146597739647`（completed failure，2m29s）。同支红灯在 #469 自身 ST job `146589003504`（run `47807466659`）即已存在，合并时未阻断。
- **现象**：
  1. `check-props-alignment.cjs --selftest` 四条双分支反证全部 `rc=2`（期望 0 或 1）：无基线低于阈值、基线内同分放行、页面零解构劣化、新增路由低于阈值；末尾 `--json` 子进程 stdout 为空，父进程 `JSON.parse(json.stdout)`（cjs selftest 段）抛 `SyntaxError: Unexpected end of JSON input`，整步退出非零。
  2. `mutation-spot-check.py` 六类外部坏输入中五类 ✓，`✗ Props 棘轮：声明了 Props 但页面零解构必须红 —— dirty rc=2 / clean rc=2`（应 dirty=1 / clean=0），双分支不成立，整步 FAIL。汇总 `GATE_SELFTEST_FAIL（2 项）`。
- **根因**：`scripts/ci/check-props-alignment.cjs` 在模块顶层 `ts = require('typescript')`，缺依赖走 catch `process.exit(2)`。Gate ST job `gate-selftest`（`.github/workflows/ci.yml`）只 `actions/setup-node`，未安装任何前端/根 JS 依赖；selftest `spawnSync` 出的子进程一加载模块即命中缺依赖分支 exit(2)、stdout 空，父进程再 parse 空输入崩。#469（`fix/gate-st-runner-selftests`，merge `2d9f81e09`）已对该文件上移注释，但顶层 require 与 exit(2) 原样保留，注释意图「自证用临时 web 树不需要 TypeScript，只有真扫主仓才要求」与代码不符——require 在模块顶层，selftest 子进程同样被拦。
- **与本批关系**：非 #466 回归。#466 diff 仅 `database/checksums.txt`、`database/migration_manifest.yaml`、`database/migrations/20261207200000_drop_erp_core_erp_materials.sql`、`database/rls_policy_expected.json` 四个 DB 迁移/清单文件，与 cjs、扫描脚本、前端依赖、CI workflow 零交集。本地装有 `node_modules/typescript`，复跑 `node scripts/ci/check-props-alignment.cjs --selftest` 六条全 ok、EXIT=0；closure / flow-design / candidates 本地亦绿。差异纯来自 runner 缺根 JS 依赖。
- **#469 已收口的相邻三支**：旧 run（#469 合并前 head `e1468df51`，run `47806782518`）另有三类假红，已随 #469 收口：`audit-status-flow-closure.py` / `selftest-status-generators.py` 在无 Postgres 时显式 SKIP（不再把「没库」误报自证失败）；`gen-status-flow-design.py` 与 `status-flow-design-2026-11-30.json/.md` 快照对齐。本条目仅记录遗留的 Props 支。
- **承接修复**：#475 `fix/gate-st-js-deps-20261207`（head `f8628a16e`；已合入，merge `302d5cd7d`，2026-12-07T12:09:16Z），仅改 `.github/workflows/ci.yml`：ST job 补 `pnpm/action-setup@v4` + `pnpm install --frozen-lockfile --ignore-scripts --filter .`（只装根 typescript，不装 web workspace），runner 装入 typescript 6.0.3。另有未推送本地分支 `fix/gate-st-install-deps`（`1fc7eb549`，#469 后续同方向 WIP，未开 PR）。
- **修复方向**：首选随 #475 在 ST job 装根 JS 依赖（已落地）；备选把 `typescript` require 懒加载到主仓扫描分支，selftest / 临时树 / `--json` 路径不强制 require，或父进程对子进程空 stdout / exit(2) 识别为环境缺依赖并 SKIP，而非 parse 崩——备选未实施，留作后续可选加固。
- **边界**：本条仅台账登记，不在 docs PR 内改 cjs / ci.yml、不改迁移 SQL / manifest / checksums；不代行 approve / merge。
- **转绿验证**：#475 合入后，#466（head `3bdc179b6`，merge-base 即 `302d5cd7d`）Gate ST run `47817245276` / job `146622434538`（pass，4m41s）复跑：Props 字段真实性棘轮段、mutation 抽查（21 类外部坏输入）双分支均通过，末尾 `GATE_SELFTEST_OK（97 项自证全部通过）`。本地装有 `node_modules/typescript` 时复跑 `node scripts/ci/check-props-alignment.cjs --selftest` 六条全 ok、EXIT=0；closure / flow-design / candidates 本地亦绿。
- **状态**：RESOLVED；#475 已合入（`302d5cd7d`），Gate ST 在装根 JS 依赖后的 runner 上 97 项自证全过，Props 棘轮 / mutation 双分支转绿。备选懒加载方向（见下）未实施，留作后续可选优化。

## K30 `check-props-alignment` 退场：泛型被收口后扫描恒为 0 路由，假绿门禁予以撤除（2026-12-08）

- **现象**：`node scripts/ci/check-props-alignment.cjs` 输出 `Routes scanned: 0 / Average realness: 0%`、`exit code: 0`；`scripts/ci/props-alignment-baseline.json` 的 `routes` 为空对象（`generated_at 2026-12-07T09:48:53Z`）。也就是说这条门禁自 12-07 起**扫不到任何路由、永远不会红**，CI 里却仍以「Props realness 棘轮」名义常绿。
- **根因**：`#438`（`9487edafc`，2026-12-07，`refactor(web): 收口 RouteConfigV2 死泛型（props 债 247→0，编译期守死复发）`）把 `apps/web/src/module-configs/*/config.ts` 里的 `RouteConfigV2<PropsType>` 泛型全部去掉，改为裸 `RouteConfigV2`。扫描器的输入契约正是「带泛型的 RouteConfigV2 声明」，泛型消失后匹配集合为空；其宣称的 247 条 props 债也在同一次收口里清零。
- **判定**：该指标已不存在（无 Props 泛型即无可测的「声明未解构」），保留只能是假绿。替代保证由 TypeScript 编译期提供（`#438` 的设计目标即「编译期守死复发」），无需运行时扫描。
- **处置**：撤除门禁本体与全部接线 —— 删 `scripts/ci/check-props-alignment.cjs`、`scripts/ci/props-alignment-baseline.json`；移除 `.github/workflows/ci.yml` 的 `Run props field realness ratchet (baseline)` 步骤；移除 `scripts/ci/run-gate-selftests.sh` 自证行；移除 `scripts/ci/mutation-spot-check.py` 的 `case_props_alignment` 与两处登记；同步 `scripts/MAP.md`、`docs/ci/selftest-mutation-spot-check.md`；`gate-selftest-coverage-baseline.json` 以 `--write-baseline` 重生成（pre-push 67→67、CI-only 55→54、mutation 可注入 23→22，均 100% 覆盖）。
- **边界**：不恢复 Props 泛型（那是 `#438` 的既定方向，回退会重新引入 247 条债），不动其余门禁口径。
- **状态**：RESOLVED（门禁撤除，覆盖率基线同步收紧）。

## K31 单个 `lane-2` job 长期 queued 把 run 钉在 `queued`，同 ref 的新 run 全 `pending`（并发组死锁） —— OPEN（2026-12-10 登记）

- **现象（2026-12-10，PR #1228 / run `48438237484`）**：run 级 `status=queued`、`conclusion=null` 持续 1 小时以上；`?per_page=100` 拉全量后是 **54 个 job / 53 completed / 0 running / 1 queued**，唯一 queued 的是 `Quality Gate`（`labels=["self-hosted","linux","x64","topems-ci","lane-2"]`，`started_at=00:59:29Z` 即进入队列的时间）。因为这条 job 没跑完，run 永远不落 `completed`，`concurrency` 组 `ci-refs/pull/1228-pull_request` 一直被它占着；同一 PR 之后每次 push 产生的新 run 都是 `pending`、`jobs=0`，一个 job 都起不来。
- **死锁成因**：`cancel-in-progress: ${{ github.event_name == 'pull_request' }}` 只取消同组里 **`in_progress`** 的 run；旧 run 处于 `queued`（既不是 in_progress，也不是 completed）时，新 run 进组后是 `pending`，而 pending run 不会触发对旧 run 的取消。于是「新 run 等旧 run 结束」+「旧 run 等一个空闲的 `lane-2` runner」形成环，环里没有任何一环在推进。
- **判定法（区别于 K25 的僵尸 run）**：先 `?per_page=100` 拉全量 job（**默认首屏 30 条会漏掉后 24 条，K25 已就此翻过车**）；若 `queued >= 1` 且那条 job 的 `started_at` 是「进入队列时间」而非「开跑时间」，即为本条（真排队），**不是** K25 的「全部 completed 但 run 不收敛」。我 2026-12-10 初次判定把它当成僵尸 run（当时只看到默认页的 30 条全 completed），用 `gh run cancel` 与 `POST /cancel` 各取消一次（均返回 202），状态一动不动——**killed 的前提就不成立，取消当然无效**，这条更正也作为反例留在记录里。
- **与 K25 的区别**：K25 是 run 聚合失联（job 全部终态、run 仍 `in_progress`）；K31 是**真有一个 job 排不到 runner**，run 状态如实反映。两者表现相近，处置完全不同：K25 cancel 即可释放，K31 cancel 会丢掉正在排队的那个 job，必须解决「谁占着 runner / 该不该让新 run 先跑」。
- **风险**：只要有 1 个 job 卡在排队（例如重活全在 `lane-2`、而 `lane-2` 被别的 run 占满），该 ref 的所有后续 push 都拿不到任何 CI 结论；main 上同样成立（`48441763439` 之后的 main run 一律 `pending`），这正是「main 长期没有完整结论」的直接机制之一。
- **修复方向 A（口径）**：`concurrency.group` 给 pull_request 带上 `github.event.pull_request.head.sha`，让新 commit 进独立组、不被旧 queued run 挡住；代价是同一 PR 的旧 run 不再被自动取消，需要配合 B 的清扫。
- **修复方向 B（清扫）**：定时（或 push 后）扫描「run `queued` 且 `queued job >= 1` 超过 N 分钟」的 run，对已被新 sha 取代的旧 run 直接 cancel，释放并发组。
- **修复方向 C（容量）**：把 `lane-2` 的重活从 required 语义里摘出（已由 `ci-fast` 承担必过口径），并按实测给 `lane-2` 增加 runner 或给重活设独立 lane，避免一个 job 卡住整个 ref。
- **状态**：方向 A 已落地（2026-12-10，PR #1236）：`concurrency.group` 改为 `ci-${{ github.event_name == 'pull_request' && github.event.pull_request.head.sha || github.ref }}-${{ github.event_name }}`，pull_request 按 head sha 成组、旧 queued run 不再挡住新 commit；push/schedule 仍按 ref 串行，避免 main 每次合并都多跑一整轮 55 个 job。B（旧 run 清扫）已落地（2026-12-10）：`scripts/ci/sweep-stale-runs.py` + `.github/workflows/sweep-stale-runs.yml`，每 15 分钟扫一次，保守口径为「同 workflow + 同 head_branch 已有更晚创建且 head sha 不同的 run 才取消，每个分支的最新 run 永不杀，创建不足 10 分钟不动，默认 dry-run」。首轮线上执行取消 4 条（含 main 的 `48464735698`、本分支的 `48451789432`），队列由 40 条降到 37 条。C（lane-2 扩容/独立 lane）仍 OPEN。

## K36 清扫器与业务池共用工位，导致「要清扫的队列把清扫器自己也排住」 —— RESOLVED（2026-12-11 登记并修复）

- **现象（2026-12-11 实测）**：`gh api .../actions/runs?status=queued` 共 86 条（CI 55 / Secret Scan 15 / Glossary Gate 13 / Sweep 1），`in_progress` 只有 3 条；main 分支最近 100 条 CI run **没有一条有 conclusion**，全部 `queued`（`48651334184` / `48647960468` / `48643706996` 依次排队）。
- **根因**：`sweep-stale-runs.yml` 的 `runs-on` 写的是 `[self-hosted, linux, x64, topems-ci]`，而它要处理的正是这批把该池占满的 run。K31 方向 B 上线后自身也变成 `queued`，清扫从未真正执行；K32 又把 main 的 push 改成「按 sha 分组成组、push 不取消」，于每条合并各留一条 38~55 job 的全量 run，队列单调增长（35 条 main run 单是 job 槽位需求就 ≈ 1700 个）。
- **判定法**：清点 `status=queued` 的 workflow 里有几条是 `Sweep Stale Runs` 自己；只要有，方向 B 处于死锁态，与「脚本口径对不对」无关。
- **处置**：`sweep-stale-runs.yml` 改 `runs-on: ubuntu-latest`（公开仓库托管 runner 免费、单 job 秒级），checkout 改 sparse-checkout 只取 `scripts/ci/sweep-stale-runs.py`。清扫与业务池解耦后，每 15 分钟可把「同分支被更新 sha 取代」的旧 queued run 清掉（每分支最新一条永不杀）。
- **边界**：不做 `main` 并发组回退（K32 的代价由清扫吸收，而不是恢复「按 ref 分组 + pending 不自启动」的旧死锁）；不动 `lane-2` 容量（K31 方向 C 仍 OPEN）。

## K37 清扫器 workflow 级 concurrency 组把自己挡成 `pending` —— RESOLVED（2026-12-11 登记，随 #1360 修复）

- **现象**：`sweep-stale-runs.yml` 在 K36 改托管 runner 后仍跑不起来——手工 dispatch 的 run `48656934996` 长时间停在 `pending`，而同组里那条 `48651039174` 是 `queued`（cancel 已提交，但 queued run 的状态要几分钟才落）。
- **根因**：workflow 级 `concurrency: {group: sweep-stale-runs, cancel-in-progress: false}`。GitHub 语义是同一 group 最多 1 个 running + 1 个 pending，`cancel-in-progress: false` 只决定 running 那条是否被杀，拦不住新 run 被压成 pending；于是清扫器又被自己挡了一次。
- **处置**：删掉 `concurrency` 块（#1360，`f60ed3f9`）。依据是 `scripts/ci/sweep-stale-runs.py` 幂等：同一批 run 重复提交 cancel 只会拿到 409/404（K36 已容错），多轮重叠无副作用，宁可重叠也不要排队。
- **遗留**：并发组缺陷已修，但 `on.schedule` 自 2026-12-10T21:24 起未再产出任何 run，见 K40。

## K38 GitHub 加速镜像 `ghfast.top` 下线，全部 self-hosted checkout 走它导致整池停摆 —— RESOLVED（2026-12-11 登记，随 #1365 修复）

- **现象**：Secret Scan 的 `Gitleaks Scan` 在 #1358 上变红，日志 `fatal: unable to access 'https://ghfast.top/https://github.com/paulwy/TOPEMS/': Failed to connect to ghfast.top port 443 after 133322 ms`。三处独立探测（Mac mini / WS10 / WS04）ghfast.top 全部 `000` + 12s 超时。
- **影响面**：所有 workflow 的全局 `GIT_CONFIG_KEY_0` 都把 `https://github.com/` 改写成 `https://ghfast.top/https://github.com/`，于是每个 self-hosted job 的 `actions/checkout` 都要重试 3 次 ×133 秒才失败（约 7 分钟）。#1357 / #1358 的检查项全部停在空结论，曾被误判为「排队」。
- **处置**：改写目标换成 `ghproxy.net`（实测 Mac 3.87s / WS10 2.96s / WS04 2.70s，均 200）。备选实测：`github.com` 直连 WS10 1.06s 但 WS04 超时；`gh-proxy.com` 对 WS04 返 429。换镜像只需全局替换该主机名。
- **边界**：不改 checkout 结构、不加多镜像重试链（把链路改复杂是新的故障源）。
- **状态**：RESOLVED（`e9e8e9f9`）。

## K39 托管 runner 在本仓 checkout 系统性截断 / 超时，把聚合 job 打红 —— RESOLVED（2026-12-11 登记，随 #1367 / #1370 / 本 PR）

- **现象（run `48691448470`，`6e7f88a9`）**：`Detect Changes`（当时在托管）01:36:02→01:45:27，**checkout 花 9 分 25 秒**；`ci-fast`（托管）三次重试全部失败，日志为 `error: 2233 / 6154 / 2538 bytes of body are still expected`、`fetch-pack: unexpected disconnect while reading sideband packet`、`fatal: early EOF`、`fetch-pack: invalid index-pack output`。该 run 其它作业全 success/skipped，结论 `failure` 只由 `ci-fast` 带来。
- **不是偶发**：`48692591000`（`fab728b2`）`Detect Changes` 失败、`ci-fast` 连带失败；`48693008307`（`fcd6fd7d`）`Quality Gate` 的 `Checkout（for SQLx cache freshness check）` 两次同类 `early EOF`。托管 checkout 在本仓（仓大 + 到 github.com 链路不稳）是系统性不可靠，不是单条 run 的噪声。
- **判定法**：红在 `actions/checkout` 步骤、日志含 `early EOF` / `bytes of body are still expected`，且同一 run 其它 job 正常 → 本条。别和 K31（真排队，job 停在 queued 未开跑）、K25（job 全终态而 run 不收敛）混为一谈。
- **处置**：`Detect Changes` 回通用池（#1367，`fcd6fd7d`）；`ci-fast` 回通用池 + `timeout-minutes` 15（#1370，`b1d44b57`）；`quality-gate` 回通用池 + `timeout-minutes: 20`（本 PR）。自托管 repo 常驻、增量 fetch 秒级，且队列积压已由 K36 / K37 压下（复核时 `in_progress=1 / queued=1`）。
- **`ci-converge` 保持 hosted**：它没有任何 `actions/checkout`（只有一段写 `$GITHUB_STEP_SUMMARY` 的 echo），不暴露本缺陷；而它的职责是「无论如何都要拿到终态」，托管永远有槽。把它挪进饱和的自托管池反而会重新犯 K25 的错。
- **边界**：不动 lane 划分、不改 required 语义、不恢复 main 并发组。
- **状态**：RESOLVED；`on.schedule` 未触发（K40）不影响本条结论（本条只涉及 checkout 与 `runs-on`）。

## K40 清扫器 `on.schedule` 未产出任何 run —— RESOLVED（2026-12-11 观测 → 本 PR 兜底）

- **现象**：`gh run list --workflow "sweep-stale-runs.yml"` 全量只有 3 条：`2026-12-10T21:24:49Z schedule/cancelled`、`2026-12-10T21:56:28Z workflow_dispatch/success`、`2026-12-11T00:00:41Z workflow_dispatch/success`。`#1360`（去掉并发组）00:20 合入后到 02:43Z 复核，仍然没有任何 `schedule` run，此时队列只有 `queued=4 / in_progress=6`，不是高负载丢事件的状态。
- **影响**：K36 / K37 的「每 15 分钟自动清扫」实际没落地，队列一旦再涨只能靠手工 dispatch，K31 方向 B 的保护是空的。
- **排除项（已查证）**：workflow 注册与启用没问题 —— `GET /repos/paulwy/TOPEMS/actions/workflows?per_page=100` 返回 35 条，`Sweep Stale Runs` = id `447971774`、`state=active`、路径正确。（默认 `per_page=30` 会截断列表，本轮第一次就这么误判成「workflow 不存在」，查注册状态必须带 `?per_page=100`。）
- **处置（本 PR）**：`on` 增 `workflow_run: {workflows: ["CI"], types: [completed], branches: [main]}` 兜底，保留 `schedule` 与 `workflow_dispatch`。选 CI 是因为 main 每次合并都会起一条全新全量 run，就是「旧 queued run 被更新 sha 取代」的源头；脚本幂等（重复 cancel 只拿 409/404），多扫无副作用。`workflow_run` 触发时 `github.ref=refs/heads/main`、`github.sha` 为该 head commit，checkout 默认即 main 上该提交。
- **仍存不确定性**：GitHub 侧为何不投递 `*/15` 的 schedule 事件，本仓无从改；兜底后即使 cron 永不恢复，清扫仍随每轮 main CI 收敛自动执行。
- **边界**：不改清扫口径（`MIN_AGE_MIN`、最新 run 永不杀）、不加 workflow 级 `concurrency`（K37）。

## K39 最贵作业放在最易重复消费的位置：Coverage 每 PR 跑 83 分钟，PR 又被取消策略反复砍半 —— RESOLVED（2026-12-11 登记并修复）

- **现象（2026-12-11 实测）**：队列 42 条 run / 149 个作业，17 个自托管槽全忙；`ci-fast` 与 `Quality Gate` 各有 15 条在队尾排队（它们是每条 run 的收敛锚点，必然最后执行）。ws09 WSL 里 8 个 runner 的日志显示作业在持续执行（非幽灵 busy），但 `Rust Coverage` 单次 03:58→05:21 = **83 分钟**，`DB integration tests` 24 分钟。
- **根因**：两点叠加 —— ① `rust-coverage` 的 `if` 含 `pull_request`，即每条 Rust PR 都跑一次 83 分钟的全量插桩；② `concurrency.cancel-in-progress: true`（仅 pull_request），同分支新 push 会把已跑 10~20 分钟重活的 run 取消，槽位白烧后同分支再从零重跑，形成「越跑越退」。
- **判定法**：在 ws09 的 WSL 里 `journalctl -u actions.runner.paulwy-TOPEMS.<runner>` 看 `Running job` / `completed with result` 时间戳，即可把「幽灵 busy」与「真长作业」区分开；再用 `runs/{id}/jobs?filter=latest&per_page=100` 按 `started_at/completed_at` 算单作业时长。
- **处置**：`rust-coverage` 的 `if` 去掉 `pull_request`（只在夜间 schedule 与手动 dispatch 跑）；`concurrency.cancel-in-progress` 改为 `false`（PR 也不再取消在跑的 run），过期排队交给 `scripts/ci/sweep-stale-runs.py`（只清 queued/pending，不碰 in_progress）。
- **边界**：不削弱 PR 的正确性门禁（cargo-check / Rust Tests / db-tests / 迁移演练仍在 PR 上）；不恢复 K35 的自动取消；覆盖率回归口径改为「夜间 + 手动」。

## K41 清扫器的两处盲区：只杀「被取代」、且触发依赖被判满的 main CI —— RESOLVED（2026-12-11 登记并修复）

- **现象（2026-12-11 15:40Z 实测）**：`actions/runs?status=queued` = **97** 条，`in_progress` 只有 5 条，21 个自托管 runner 全 busy。按 `head_branch` 拆开：`main` 占 19 条（同 19 个历史 sha，每个 workflow 各留一条）、12 个已合并/关闭分支各占 3 条、其余是 open PR 的旧 sha。
- **盲区一（口径）**：脚本只杀「同 workflow + 同分支上已有更晚创建 run」的旧 run。可 PR 一旦合并/关闭，分支上那几条 queued run（CI / Glossary Gate / Secret Scan 各一条）既没有同 sha 的新 run、也不会再有更新 run 出现，于是**永远**留在队头。实测 97 条里这类占 **60 条**，是占比最大的一块。
- **盲区二（触发自锁）**：`on.workflow_run.branches: [main]` 意味着「等 main 的 CI 收敛再清扫」。但池被判满时 main 的 CI 自己也在排队（那 19 条就是它），于是清扫器恰好在最需要它的时候**永不触发**；`on.schedule` 从 2026-10 起就没有投递（K40），两条自动入口同时失效。
- **处置**：① 脚本加规则 B —— 分支**没有 open PR** 且不属 `main`/`release/**`/`hotfix/**`/`revert-*` 时，其 queued/pending 一律取消（仍受 `MIN_AGE_MIN=10` 保护，避免和刚触发的派发抢）；② workflow 去掉 `branches: [main]` 限定（任意 CI 收敛都能带起清扫），并新增 `pull_request: [opened, synchronize, reopened, ready_for_review]` —— 新 push 正是队列增长的时刻，不依赖任何 CI 收敛；③ checkout 固定 `ref: main` 且 fork PR 直接跳过：本 job 持 `actions: write`，绝不能按触发 sha 检出外部提交的脚本来跑。
- **实测效果**：手工按新口径执行一轮，97 → 58（取消 79 条，0 失败；其中 later 一轮 69→58 再清 45 条），`in_progress` 从 5 升到 14，main 的 CI 与 PR 的 `Secret Scan` / `Glossary Gate` 才开始真正起跑。
- **边界**：规则 B 只作用于 queued/pending，不碰 in_progress（与 K39「不取消在跑的重活」一致）；受保护分支名单写死在脚本顶部，加白需改代码走评审，不做运行时开关。


## K43 清扫器只认「同分支更新 sha」，已关闭/合并 PR 的排队 run 永远清不掉 —— RESOLVED（2026-12-11 登记，随 #1433）

- **现象（2026-12-11 08:1xZ 实测）**：在册开放 PR 8 个（0 draft），但 `queued/pending` 的 `CI/pull_request` run 有 39 条；全仓 queued/pending 107 条，旧口径 dry-run 只能清 19 条。21 台 runner `busy=21 / idle=0`，最近 40 条 PR CI run 没有一条有 conclusion。
- **根因**：旧脚本唯一判据是「同 workflow + 同 head_branch 已有更晚创建且 sha 不同的 run」，外加「每分支最新 run 永不杀」。已关 PR 留下的 run 恰恰是各自分支的最新 run（分支随 PR 关闭被删，不会再有更新 sha 的兄弟），被这条保护钉死在队列里，占队头、占并发组。
- **关键事实**：排队 `CI` PR run 51 条中 **41 条 `pull_requests` 为空** —— PR 关闭后头分支被删，GitHub 就不再挂关联 PR。这两批得分两条路判：空关联那批只能靠「分支上还有没有 open PR」，挂了 PR 的那批直接读 PR 状态。
- **处置（与 K41 规则 B 的分工）**：K41 的规则 B 按「分支是否还有 open PR」兜住空的 41 条；本条补另一批 —— run 自己挂着 PR、而该 PR 已 `closed`/`merged`。新判据只对 `pull_request` 生效、仍受 `MIN_AGE_MIN`、默认 dry-run：
  - **规则 C**：`pull_requests` 里的 PR 逐个直查 `pulls/{n}` 的 `state`/`merged_at`，**全部 closed/merged 才取消**；API 出错记 `unknown`，一律不动。比按分支反查准：能区分「已合并」与「已关闭」，也不会因为分支上还有别的 open PR 而放过。
  - 两条规则不重复判定：规则 C 只看 run 自己挂的 PR，规则 B 只看分支聚合后的 open PR 集合。
- **验证**：8 个开放 PR 的头分支逐个 `pulls?state=open&head=` 均返回 1 条，不判死；抽样被判死的 `t571-mes-matbom-items` / `ops/ci-queue-collapse` / `t570-mobile-commit-write` 均返回 0 条。原型实现（按分支反查）`--apply` 一轮提交取消 43 条，全仓 queued 107 → 60（`Glossary Gate` 16→5、`Secret Scan` 17→5）；收敛到规则 C 后行为等价。另加 `--selftest`，9 条 fixtures 反证规则 C（合并/关闭/仍 open/读不到 unknown）、规则 B（无 open PR / 受保护分支）、空 `head_branch`、`MIN_AGE_MIN` 太新、被更新 run 取代。
- **边界**：不动「过时 sha」判据与「最新 run」保护；不清 in_progress；不替人判断「这条 PR 该不该跑」——只按「PR 已关」这一客观事实清。

## K44 PR 事件的 `refs/pull/<n>/merge` 在局域网镜像里不存在，fetch-depth: 0 的门禁必然 checkout 失败 —— RESOLVED（2026-12-11 登记并修复）

- **现象**：`error-silent-gate`（Gate TS）与 `gate-selftest`（Gate ST）在 PR 上连续红，日志是 `fatal: remote error: upload-pack: not our ref <sha>`，紧接着回退代理又 `Proxy CONNECT aborted`。
- **根因**：`pull_request` 事件下 `actions/checkout` 默认检出 GitHub 现场生成的 **`refs/pull/<n>/merge`**（head 与 base 的合成提交）。这个对象只存在于 GitHub 侧，局域网镜像不可能有；`fetch-depth: 0` 又是按 sha 直接取，于是先撞 `not our ref`，再回退到外网代理 —— 实测外网 ~16KB/s，108MB 的 depth-1 clone 都拉不完，回退等于必然失败。
- **判定法**：看失败日志里那个 sha 是不是 `refs/pull/*/merge`（`gh api repos/.../pulls/<n> --jq .merge_commit_sha` 对得上即可）。对上就说明不是镜像坏了，而是「镜子里根本不该有这个对象」。
- **处置**：这两个 job 的 checkout 固定 `ref: ${{ github.event.pull_request.head.sha || github.ref }}` —— 检出真实分支上的 head 提交（镜像里一定有）。语义上从「测 merged 结果」变成「测本分支」，与它们本身 `--changed-only` 的口径一致（它们只关心本分支改了哪些文件）。
- **代价**：不再验证「与 main 合并后是否还能过」。这一条本来就由 `ci-fast` 之外的 `cargo check`/`cargo test`（用 merge 校验）承担；本条的取舍是「宁可少测一次合成状态，也不要让两条 gates 每次 PR 必红」。
- **边界**：同批改了 3 处 —— `error-silent-gate`、`gate-selftest` 与 `secret-scan` 的 gitleaks（后者另加一步 `git fetch --depth=1 origin <base.sha>`，否则 `base..head` 范围取不到）。其余 checkout 保持默认 ref（depth-1 取 merge ref 时靠宿主 shim 回退），本轮不动。
- **镜像侧配合**：镜像仓开了 `uploadpack.allowReachableSHA1InWant` / `allowTipSHA1InWant`，这样 `git fetch origin <sha>` 能按裸 sha 取到「可达但不在任何 ref 上」的提交（实测 main 裸 sha：12.9s）。

## K45 GitHub 不可达被当成「往 workflow 里塞镜像」的问题，前后换了三个镜像域 —— RESOLVED（2026-12-11 登记并修复）

- **现象**：`GIT_CONFIG_COUNT / KEY_0 / VALUE_0` 这套 `url.<mirror>.insteadOf` 在 9 个 workflow + 1 个 job 级 env 里反复出现，镜像域从 `ghfast.top` 换到 `ghproxy.net`。每个 job 的 checkout 都先被重写到镜像，再撞镜像不可达或极慢：ghfast 全节点 TCP 不通（133s 超时）、ghproxy 单次 refs 27s、clone 更慢。
- **根因（两次都判错方向）**：把「外网到 GitHub 慢/不通」当成仓库侧问题，用共享 workflow 里的 env 去修。可 workflow 是全仓共享的，一处镜像写进去＝所有宿主的所有 job 共用同一个单点；镜像域一换，上次的修法（按域名剥离）当场失效，只能再改一次 shim。
- **正确口径**：网络属**宿主环境**。三台宿主（WS04 / WS09 / WS10）的 `/usr/bin/git` 已是 shim：按形态剥掉任何「把 github 重写成镜像」的 `insteadOf`，改写到局域网只读镜像 `git://192.168.110.61/TOPEMS.git`，镜像缺 ref 时自动回退 CONNECT 代理。仓内只保留 canonical `https://github.com/`。
- **处置**：① 清掉 9 个 workflow 里的注入（`self-hosted-gate-preflight` 的 job 级 env 随 #1440 删文件一并消失，另 `ci.yml` 只剩两行历史注释，本次一并收敛）；② 新增 `scripts/ci/check-no-git-mirror-env.py`，判据收敛到一句可判死的形态——**workflow/action 里出现任何 `GIT_CONFIG_*` 注入（`COUNT` / `KEY_n` / `VALUE_n` / `PARAMETERS` / `GLOBAL` / `SYSTEM`）即红**，不认域名、不认大小写、不认带引号的键名、不留下 `VALUE` 单删导致的半残 `COUNT`（git 2.56 下 `unable to parse command-line config`，exit 128）；另拦 `url.<非 github host>.insteadOf` 形态，`--selftest` 9 例反证；挂进 `gate-static-lite` 硬门禁与 lefthook pre-commit（`--changed-only`）。
- **实测**：同口径下线前后 —— 宿主 `ls-remote` 27s/9.5s → **57–115ms**；depth-1 clone 108MB 12s（≈9MB/s），改前 672KB 要 43s（≈16KB/s）。
- **边界**：`setup-rust` 的 protoc 与 `secret-scan` 的 gitleaks 二进制仍走镜像下载（属宿主 apt/出口受限的独立问题，与 git 传输无关，本次不动）。

## K46 自托管 runner 的 `_work-*/_actions` 缓存损坏，`Set up job` 全域 "Access to the path ... is denied" —— MITIGATED（2026-12-11 登记）

- **现象（2026-12-11 17:50–19:00 CST）**：所有 PR 的 `Glossary Gate` / `Secret Scan` / `CI` 在 `Set up job` 阶段就红，报 `One or more errors occurred. (Access to the path '/opt/gh/runner-2/_work-2/_actions/pnpm/action-setup/<sha>/...' is denied.)`，同一条报错里成批夹着 `._dist`、`._.gitattributes`、`._vendor` 这类 AppleDouble 残留名；ws09 上的三个 runner（`/opt/gh/runner-2`、`/opt/gh/runner-3`、`/home/tykj/actions-runner-9`）同症。
- **排查（排除项）**：`_actions` 下无一个非 `tykj` 属主的文件、无 immutable、磁盘 344G 用 20%、inode 用 9%、内存 47G 用 5G；runner 进程确以 `tykj` 运行（`systemctl show -p WorkingDirectory` 与目录一一对应）。失败后该 `_actions` 早已被清空——损坏发生在解压 action 缓存那一刻，属进程内状态，不是磁盘权限，也不是整轮 `cancelled`。
- **处置**：对上述三个 runner 执行 `systemctl stop <unit>` → `rm -rf <work>/_actions` → `systemctl start <unit>`。清缓存后重跑原失败 run：`Glossary Gate` 从 `completed/failure` 变 `completed/success`（attempt 2）；同一个 `Gitleaks Scan` job 的 `Set up job` 也从 failure 变 success。
- **判定法**：红在 `Set up job`、日志成批出现 `Access to the path .../_actions/... is denied` 且文件名带 `._` 前缀 → 本条，清该 runner 的 `_actions`。**别与 K44 混判**：K44 是 `refs/pull/<n>/merge` 在局域网镜像里不存在导致 checkout 失败；K45 是「GitHub 不可达被当成镜像问题」的误诊。三条现象都是「一行代码没跑就红」，但修法完全不同。
- **未定论**：`._*` 条目从哪来（action 仓库自带的 macOS 元数据，还是上一轮容器里以 root 写入后残留）没有定论。再犯时先查该 runner 上一轮 job 是否用容器/root 写过 `_actions`，把结论补进本节；在此之前按上面三步处理，不把它当代码问题记「不合入」。

## K48 main 分级门禁的四类存量红，与权限对账脚本的 schema 归属漂移 —— OPEN（2026-12-11 登记，按批次收口）

- **现象（2026-12-11 本机复跑值，数字以复跑为准）**，按处置口径分三类：
  - **环境型（需真库，不进 required）**：`ledger-ddl-drift`、`perm-3way-db`（本轮实测 `fe_missing_in_authority=8`）。
  - **契约缺口（必须修，登记不等于免责）**：`contract-gate` 的 hrm `GET /api/hrm/employees/stats` 未挂载 1 条；`web-contract-smoke` 63 FAIL 全为 `route_missing`（communication 61 / lims 1 / core 1）；`api-gate` p6.red=16；`[Gate RLS-SNAP]` 快照缺 `erp.consolidation_account_mapping`——迁移 `20261210120000_erp_consolidation_account_mapping.sql` 已在 main，`database/rls_policy_expected.json`（926 张表）里查无该表。
  - **口径型**：无新增。`scripts/ci/spec-floor.json`（4258 paths / 5785 ops）与各词表/白名单基线不动。
- **根因（逐条，不是「CI 坏了」）**：
  - `[Gate RLS-SNAP]`：`scripts/ci/gen-rls-policy-snapshot.mjs` 头部明确「快照只随迁移一起更新、不得为让门禁变绿直接刷新」。该表迁移合入时未同批跑演练库重生，属**合入纪律缺口**（迁移与快照未同批），不是脚本判错。
  - `perm-3way-db` 的 8 条：`node scripts/ci/gen-permissions.mjs --check` 实测 `1636 = 1636`，即 FE 声明与「迁移顺序模拟」完全一致——这 8 条由迁移里的动态拼接生成，不在 `database/migrations/*.sql` 的字面量中，单靠 `grep` 比字面量会误判成「无种子」。本机 `topems*` 各库 `iam.core_permissions` 计数均为 **0**（空壳库），`public.core_permissions` 对 `topems_owner` 报 `permission denied`，`python3 scripts/audit_permission_consistency.py --verify-db` 直接落 `db_state=error`。**结论：这 8 条是「本机库为空壳」造成的假缺口（与 8.98 同名库陷阱同源），不得据此删 FE 声明、也不得补迁移。**
  - 权限对账脚本自身：`load_db_codes()` / `load_menu_permissions()` 硬编码 `public.core_permissions` / `public.core_menus`，而 core 表已归位 `iam`（`000_create_schemas.sql` 建 iam、`20260831190600_core_business_schema_migrate.sql` 归位）。本机同时存在 `iam.core_permissions`（空）与 `public.core_permissions`（无权读），脚本静默取 public 等于把影子表当权威。
- **排期（每批一个 PR、只动一个域，按成本升序）**：
  1. **RLS 快照**：用迁移演练库重生——`MIGRATION_DRILL_WRITE_POLICY_SNAPSHOT=1 bash scripts/dev/run-migration-drill.sh anchor`，`git diff database/rls_policy_expected.json` 必须只含该表 4 条 policy（select/insert/update/delete）+ ENABLE/FORCE 标志。验收：`check-rls-policy-snapshot.mjs` 在演练库绿且 diff 与迁移逐条对应。
  2. **hrm `employees/stats` 挂载**：随 #1469 收口一并做（#1452 已于 2026-12-11T12:49Z 关闭未合并、head `e7426e91` 即 #1469 的旧提交；员工页重复块以已合并 #1144 的 Decimal 版 + #1469 收口为准）。
  3. **communication 61 条 `route_missing`**：逐条判「补后端路由」或「删前端调用」，按 communication 域单批。
  4. **`api-gate` p6.red=16**：按 `scripts/ci/check-api-audit.cjs` 输出分「缺 utoipa 注解」（本批补注解）与「缺权限码」（并入权限码批次，不混做）。
  5. **权限对账脚本 schema**：先在真库各查一次 `select count(*) from iam.core_permissions` / `public.core_permissions`，确认权威归属后改成「探测两 schema，存在两份且行数不同即 fail loud」，禁止静默选一。
- **边界**：不动 `spec-floor.json`、`database/rls_policy_expected.json` 的手工条目、`scripts/ci/fe-permission-codes-allow.json` 及任何 allowlist；不为了让门禁变绿改判据。本轮只登记与排期，不代改基线、不 push 他人分支。

## K49 Gate ST 在 PR 上恒红：`rust-affected --selftest` 依赖 `cargo metadata`，而该 job 没有 Rust 工具链 —— RESOLVED（2026-12-11 登记并修复）

- **现象（2026-12-11 14:36Z，run `48802735490` / job `150044831492`）**：`Gate ST · 门禁自证` 在「受影响 crate 收窄」两项判 `— workspace`：`✗ 单包改动收窄到受影响 crate — workspace`、`✗ 无共同祖先仍能收窄（两点差分） — workspace`；同一轮其余 4 项通过，末尾 `GATE_SELFTEST_FAIL（1 项）`。
- **判定（不是代码回归）**：本机同一条命令 `node scripts/ci/rust-affected.mjs --selftest` 是 `PASS 6/6`。差别在环境 —— `gate-selftest` job 只装 node / pnpm（`ci.yml:3270` 起），**没有 Rust 工具链**；`rust-affected.mjs` 的归属判定走 `cargo metadata`，失败就 `emit(null)` 回落 `workspace`，于是「该收窄」的两项在 CI 上恒红。
- **影响面**：`ci-fast` 的 needs 含 `gate-selftest`（`ci.yml:3730`）。Gate ST 红 → `ci-fast` 红 → main 的 required check 拿不到绿 → **所有 PR 都合不进去**（纯文档 PR 另有一条：`paths-ignore` 导致 `ci-fast` 根本不出现，见下文 K43 关联记录）。main 的 push 上该 job 被 `if: !(push && ref_type == branch)` 排除，所以 main 的 CI 仍是绿的，问题只在 PR 侧暴露。
- **处置**：`scripts/ci/rust-affected.mjs` 增加自证专用接缝 `TOPEMS_AFFECTED_MANIFEST` —— 指向一份 cargo metadata 形状的 fixture（其中的 `__CWD__` 会替换成临时仓路径），自证改走 fixture，不再依赖本机 Rust。生产路径不设该变量，行为完全不变。**fixture 必须给足包数**：脚本末尾有 `affected*2 >= total → 回落 workspace` 的全量保护，只放一个包时自证会永远测成「回落」而测不出真行为（本轮踩过一次）。
- **验证**：① 有 cargo 环境 `SELFTEST_OK 6/6`；② `env -i PATH=/usr/bin:/bin`（复现 Gate ST 无 cargo）同样 `SELFTEST_OK 6/6`；③ 真实路径 `--base 2bae81502^ --head 2bae81502 --list` 输出 `topems-crm,topems-gis,topems-lims,topems-mes,topems-mobile,topems-server`，与改动前逐字一致。
- **边界**：只加自证接缝，不改收窄算法、不动 `GLOBAL_RE` 与「宁可全量」的回落方向；不为了让门禁变绿放宽任何判据。

## K50 runner 2.338.2 的 `_actions` 缓存键与完成标记 —— RESOLVED（2026-12-11 登记并修复）

- **现象**：`Gate ST` / `Gate L` / `Migration Up-Down-Up` / `Security Scan` / `ci-fast` 在 `Set up job` 阶段就红，日志只有 `Failed to download archive 'https://codeload.github.com/<repo>/tar.gz/<sha>' after 3 attempts.`，每次 100s 超时；action 包其实已预置在 `_work-N/_actions/` 下，runner 仍坚持下载。
- **根因一（键形态）**：缓存键是 `uses:` 里的**字面量 ref**，不是解析后的 sha——`actions/checkout@v5` 落在 `_actions/actions/checkout/v5/`，同级 `v5.completed`。而 sha 钉住的 action 才用 sha 作键。两种形态并存，只按一种落盘必有一半不命中。
- **根因二（标记内容）**：`<key>.completed` 里存的是**时间戳字符串**（实测原样为 `12/11/2026 13:07:38-`，结尾带 `-`）。写任意占位内容（如 `instant`）runner 解析失败，等同「未缓存」，照旧下载——这是「文件明明在、日志还在下载」的真正原因。
- **处置**：按 `uses:` 字面量解析（只扫 `workflows/*.yml` 会漏 `.github/actions/setup-rust/action.yml` 里的 `Swatinem/rust-cache@v2`，而它正是 `Gate L`/`Migration` 的真凶），每个 action 同时落 `<ref>/` 与 `<sha>/` 双键，并用 `date "+%m/%d/%Y %H:%M:%S"` + `-` 写标记；遍历 `find /opt/gh /home -maxdepth 6 -name "_work-*"` 逐 work 目录铺（新 runner 的 `_actions` 尚未创建，只找既有 `_actions` 会漏），属主按该 `_work` 目录 owner（WS04/WS09 为 `tykj`，WS10 后 4 个 runner 为 `root`），`._*` 必须删（macOS `tar` 的 AppleDouble 会触发 K46 的 `Access denied`）。
- **实测**：标记修正后 `Gate ST` 在 `topems-win-02` 由 `failure` 转 `success`（6 项 `--selftest` 首次真正执行），`#1468` 的 `ci-fast` 随之 `pass`。
- **与 K46 的关系**：K46 记的是「`._*` 残留导致 `Access to the path ... is denied`」，本条记的是「键形态与 `<key>.completed` 内容不匹配导致 `Failed to download archive`」——都表现为 `Set up job` 阶段红，但一个是有权限报错、一个是无报错只有下载超时，判据不同、修法不同。
- **边界**：`github/codeql-action@v3` 体量大（数十 MB）暂不预置，只服务 code scanning，不在 PR 必过链路；runner 会按当轮 job 的 `uses:` 清理 `_actions`，所以这套预置需要在每轮 job 前重铺，脚本 `distact4.sh` 可重复执行。

## K51 required check 与 workflow 级 `paths-ignore` 互斥：纯文档 PR 永远拿不到 `ci-fast` —— RESOLVED（2026-12-12 登记并修复）

- **现象**：`#1468` 收缩成纯文档改动（`docs/ci/lan-mirror.md` + `known-gate-defects.md`，`+86/−0`）后，推送新 head 却**没有任何 CI run 被创建**，`gh pr checks` 里 `ci-fast` 不存在，PR 状态停在 `BLOCKED`（`reviewDecision=APPROVED`、`mergeable=MERGEABLE`）。
- **根因**：`ci.yml` 的 `pull_request` 触发器带 `paths-ignore: ['**.md','docs/**',...]`。命中的 PR **整条 workflow 不运行**；而 `ci-fast` 是 `main` 分支保护的 required check（`gh api repos/.../branches/main/protection` 实测 `req=["ci-fast"]`），required check 不产生 ≠ 通过，GitHub 一律按未满足处理。于是「省 runner 资源」的过滤把「能合并」这件事本身卡死。
- **判定法**：PR 改动只落在 `**.md`/`docs/**`，`gh run list --branch <branch>` 里看不到同 head 的 `CI` run，且 `gh pr checks` 无 `ci-fast` 条目 → 本条。区别于 K39（托管 runner checkout 超时）与 K50（action 下载超时）：那两条 run 是存在的、job 也是存在的。
- **处置**：删掉 `pull_request` 下的 `paths-ignore`，**只保留 push 到 main 的**（那里没有 required check）。省算力改由 job 级判据承担——重活本来就全部 gate 在 `changes`（`dorny/paths-filter`）的 `rust`/`frontend`/`ci`/`migration` 输出上，文档 PR 下它们自动 skip，`ci-fast`（`if: always()` + 需要这些 job）仍会被创建并给出 `success`。
- **边界**：不改 `changes` 的过滤规则、不缩小任何 job 的判据；纯文档 PR 的代价是多出 `changes` + 几个秒级聚合 job 的调度。

## K52 prod 侧 `github.com` 不可达导致镜像刷新恒 rc=128 —— MITIGATED（2026-12-12 登记）

- **现象**：`/Users/xingzhai/mirror/refresh.log` 自 14:43Z 起每轮 3 次 attempt 全 `fetch-pack: unexpected disconnect / early EOF / index-pack failed`，镜像 `refs/heads/main` 停在旧值；`objects/pack` 累计 37 个 `tmp_pack_*`（420MB）。
- **根因（分层，不是同一个问题）**：prod 到 `github.com` 的 smart HTTP 不可达（`info/refs` 25s 超时、http=000），而**同机同时刻** `codeload.github.com` 仍有 20KB/s。因此这不是「全站断网」，而是 prod 出口对 `github.com` 这一跳被单点掐断/限流；把它当成「镜像坏了」会去重装镜像，方向错。
- **判定法**：`curl -m 25 -o /dev/null -w '%{http_code}' 'https://github.com/<repo>.git/info/refs?service=git-upload-pack'` 得 `000`，而 `codeload` 或 `api.github.com` 正常 → 本条。与 K45（`--depth` 自毁）、K44（`refs/pull/*/merge` 不存在）区分：那两条是「镜像内容/refspec 不对」，本条是「镜像拿不到新内容」。
- **处置**：镜像同步改由开发机 `push`（开发机到 github.com 的 smart HTTP 可用），大改用 `git bundle` + `scp` 兜底；`tmp_pack_*` 直接删，不用 `gc --prune=now`。读服务（`git daemon :9418`）不受影响。
- **边界**：不修 prod 的出口链路（不在本仓库可控范围）；`refresh.sh` 的 60s 循环留着，等链路自愈后会自动恢复，这期间它的 rc=128 属**预期噪音**，不得记成「镜像损坏」而触发重建。

## K53 本地门禁库落后于迁移链，且「空数据前向重建」会被 RLS-SNAP 误判 —— MITIGATED（2026-12-12 登记）

- **现象**：`node scripts/ci/check-rls-policy-snapshot.mjs` 打 `topems_gate` 报 35 项不一致，其中 21 张表「期望存在、实测缺失」，包括 `erp.consolidation_account_mapping`。看起来像「快照过期」，实际是库落后。
- **根因一（库落后）**：`topems_gate` 的 `_sqlx_migrations` 只有 1073 行，而磁盘上是 1153 个迁移文件——落后约 80 条，缺的表全是这段时间新建的。门禁用库不跟迁移链走，快照就一定对不上。
- **根因二（属主错位，这才是推不动迁移的原因）**：`topems_gate` 与开发库 `topems` 的全部对象属主都是 OS 角色 `air`，而门禁/迁移分别用 `topems_app`（只读）和 `topems_owner`（无 DDL 权）。表现为 `sqlx migrate info --database-url "$MIGRATE_URL"` 直接 `permission denied for table _sqlx_migrations`，`sqlx migrate run` 同样动不了。
- **处置（属主）**：以 `air`（本机 superuser）逐条 `ALTER ... OWNER TO topems_owner`。三个坑必须避开：
  1. 不要用 `DO $$ ... $$` 包成一个大事务——序列与表之间存在 internal/auto dependency，`ALTER SEQUENCE` 会报 `Sequence ... is linked to table ...`，整个块回滚，表现出来是「改了 0 张表」；
  2. 生成语句逐条 `psql -f`（自动提交）才对，且 `relkind='S'` 里带 `deptype IN ('e','a','i')` 的序列跳过（跟着表走）；
  3. **schema 属主也要改**，否则迁移到一半会 `permission denied for schema bi`——只改表属主不够。
- **处置（内容）**：从 anchor `20261117235500` 恢复 `prod_schema` + 账本 + 数据到门禁库，再 `apply-forward.sh --dsn <owner DSN 指向该库> --anchor <账本 max> --drill-gate-guc-auto` 前向补齐（本次 427 条、0 失败，账本 1158）。`--anchor` 必须等于账本 max，否则脚本以「锚点偏离水位」拒绝（第一次用旧 anchor 重跑就被这条挡下）。
- **现象 B（重建后仍红 6 项）**：5 个 `erp.*_public_read`（`customers/materials/purchase_orders/sales_orders/suppliers`）期望存在、实测缺失，外加 `public.search_entity_projections_v2 :: tenant_isolation_...` 期望无、实测多出。
- **根因三（条件删除，不是快照过期）**：`20261201000000_rls_catalog_write_guard_and_null_backfill.sql` 对这 5 条策略是**条件 DROP**——先 `SELECT count(*) ... WHERE tenant_id IS NULL OR tenant_id = 零UUID`，**为 0 才删，非 0 就 `RAISE NOTICE` 保留**。门禁库是空数据 + 前向补齐，命中「为 0」→ 5 条全删；`drill:anchor` 的恢复顺序下判定走「保留」→ 同一份快照 `992/992 PASS`。
- **判定法**：同一份 `rls_policy_expected.json` 在 `drill:anchor` 的演练库上 `表 924 / 策略 992 → PASS`，而在「空数据前向重建」的门禁库上是 `924 / 988 → FAILED 6`，且差额正好是这 5 条 + 1 条 → 本条。不要据此执行 `MIGRATION_DRILL_WRITE_POLICY_SNAPSHOT=1` 刷新快照：那会把「数据条件」固化成期望，下次有公共行时又反过来红。
- **边界**：RLS 快照一律以 `drill:anchor` 为准，`topems_gate` 只当只读漂移目标；`20261004000001`（MIG-001 乱序 skeleton）在演进库上保持 pending 不补投——重放会与已建的 `public.qa_lab_tasks` 冲突，这是 `drill:zero` 档存在的理由。
## K54 `permission-matrix-guard` 的 R3 棘轮与 39 条 admin-only 注释缺失 —— RESOLVED（2026-12-12 登记并修复，#1508）

- **现象**：`#1496` 把 PR 的前端测试切到托管 `ubuntu-latest` 后，`Frontend Tests` 第一次真跑，`apps/web/src/__tests__/permission-matrix-guard.test.ts` 直接红在 `R3`：main 的棘轮写 `8`，`node scripts/ci/perm-matrix-toolkit.cjs ci-report --fail-on-warn` 实测 `R3=39`。此前这条守卫在 PR 上从未执行（matrix 名未解析，5 个分片一律 SKIPPED），棘轮 8 是更早手工记录的历史值。
- **判定**：39 条全部是 `utoipa::path` 已声明 `security(... = ["admin:..."])`、函数体缺显式 `// gate: admin-only` 注解的 WARN 级命中，不是越权或权限缺失（R1/R2 均为 0）。
- **处置**：**不抬基线**，改为补齐注解——在 39 个 handler 的 `#[utoipa::path]` 上一行加 `// gate: admin-only`：
  - `svc/portal/src/modules/graphql_admin_ops.rs` 31 条；
  - `svc/finance/src/modules/cqrs_routes.rs` 2 + `forecast_v53.rs` 1；
  - `svc/server/src/modules/subscription_module.rs` 2；
  - `svc/portal/src/modules/announcements.rs` 1 + `monitoring.rs` 1；
  - `svc/unified-core/src/middleware/versioning.rs` 1。
  补完后 `ci-report --fail-on-warn` 返回 `R3=0`，守卫棘轮保持 `R3=8` 不变，后续只许降不许升。
- **验证**：`node scripts/ci/perm-matrix-toolkit.cjs ci-report --fail-on-warn` rc=0、`R1..R7` 全为 0；`apps/web` 下 `./node_modules/.bin/vitest run src/__tests__/permission-matrix-guard.test.ts` 通过。
- **边界**：不动 `perm-matrix-toolkit.cjs` 的判据，不放宽 R1/R2/R4/R5/R6。

## K55 PR 的 `Gate · DB integration tests` 在 Initialize shared test schema 就挂：`schema "plugin_finance" does not exist` —— RESOLVED（2026-12-12 登记并修复，#1508）

- **现象**：PR 的 db-tests 每次都在 `Initialize shared test schema (baseline + forward + grants)` 失败（job 150486541490 / run 48926470710），日志 `ERROR: schema "plugin_finance" does not exist ... CREATE TABLE plugin_finance.accounting_subjects`。
- **根因**：CI 按「`bootstrap_schemas.sql` 是 schema 唯一创建入口」把基线 dump 的 `CREATE SCHEMA` 行全部过滤掉，schema 全靠 bootstrap 预置；而 bootstrap 的 `plugin_*` 序列从 `plugin_erp` 直接跳到 `plugin_gis`，漏了 `plugin_finance`（生产基线 `prod_schema_20261117235500.sql.gz` 有它的建 schema 与 106 处引用）。集合比对：`dump - bootstrap = {plugin_finance}`，其余 57 个都在。与具体 PR 改动无关，任何 PR 都会红；main 上 db-tests 走 `skipped` 所以不外露。
- **处置**：schema 缺失本身由 **#1530**（`9f8da36a`，2026-12-12 04:13）修掉——`database/scripts/bootstrap_schemas.sql` 在 `plugin_erp` 之后补幂等 `CREATE SCHEMA IF NOT EXISTS plugin_finance AUTHORIZATION topems_owner;`；**本 PR（#1508）不碰 bootstrap**，贡献是同一条链路上的前置自检。
- **防复发**：`scripts/db/check-baseline-schema-drift.py`（前言比对 dump 的 schema 集合与 bootstrap 的预置集合，缺项即失败并打印），已接在 db-tests 的 Initialize 步骤开头。只查「dump 有 bootstrap 无」，bootstrap 多建的预留 schema（public/archive/file/im/monitor 等）允许。
- **边界**：不动基线 dump（生产快照）、不改过滤口径、不把 `CREATE SCHEMA` 放回迁移（`apply-pending.sh` 会拒）。

## K56 PR 事件「全押托管」后 20 并发被吃满：重型 job 回到自建 lane —— RESOLVED（2026-12-12 登记并修复，#1508）

- **现象**：K38 把 PR 事件整体押到托管 `ubuntu-latest` 后，一条 PR run 要物化 37~49 个 job，全部抢同一份 20 并发托管额度；仓内同时有 16 条 queued run 时，实测一条 run 停在 10 completed / 27 queued 超过 8 分钟零推进，`db-tests`、`frontend-coverage` 这类 20~30 分钟的活把队列压成小时级。
- **判定**：`gh run view <id> --json jobs` 里 queued 计数持续上涨、completed 不动，且长 job 全部卡在「排队」而不是「跑挂」→ 本条。与 K38（checkout 取 `refs/pull/N/merge` 报 `upload-pack: not our ref`）区分：K38 的 job 一起步就红，本条是排不上队。
- **处置**：PR 事件重新分层——`heavy`（`rust-*`/`cargo-*`/`mes-online-check`）、`io`（`db-tests`/`frontend-*`/`migration`/`e2e`，另加 `openapi`/`runtime-sql-contract`/`seed-quality`/`core-menu-tenant`/`gate-selftest`）的 `runs-on` 改回静态自建数组；托管只保留 `changes`、`lane-1`/`lane-2` 的分钟级静态门禁、`tail`（`quality-gate`/`ci-fast`）与 `ci-converge`——即「监控池子的 job 不能依赖池子可用」（K39/K43）。
- **回退单个 job**：把 `runs-on` 换回 `${{ github.event_name == 'pull_request' && 'ubuntu-latest' || fromJSON('["self-hosted","linux","x64","topems-ci","<lane>"]') }}`。
- **边界**：不放宽任何 job 的判据、不改 `changes` 的过滤规则；稳定性依赖自建 lane 到 `codeload.github.com` 的连通性（下载 action 超时见 K50，2026-12-12 15:16Z 在 ws10 三条 lane 上再现）。

## K57 K43 收口后的两处缺口：同 sha 重复 run 永远不清、规则 C 会杀掉「分支已有新 open PR」的 run —— RESOLVED（2026-12-11 登记，随本 PR）

- **现象（2026-12-11 14:56Z 清扫器日志实测）**：`ci/k47-hermetic-rust-affected` 上 `e655514d99` 的两条 queued run（`#48781296697` / `#48802841148`）每轮都进「未动」，理由是「同分支没有更新的 run」——它们确实是同 sha 的重复触发，旧口径要求「head sha 不同」才判取代，于是永远放过，两条一直占槽。
- **判据**：规则 A 原本写成 `s["created_at"] > run["created_at"] and s["head_sha"] != run["head_sha"]`。同一个 sha 才有资格谈「重复」：结果必然相同，只有最新那条会有人看。
- **处置一**：规则 A 去掉 sha 不同的要求，改为「同 workflow + 同分支 + 更晚创建」即取代；同 sha 时理由写「同分支同 sha 的重复 run（保留最新那条）」，与「已被 <sha> 取代」区分。每个分支最新 run 仍不因「过时」被杀（保护只对「更晚」成立，最新那条没有更晚的兄弟）。
- **处置二（评审提过的边界）**：规则 C 原判定不看分支是否还有 open PR —— 同名分支关旧 PR 再开新 PR 时，旧 run 关联的 PR 已 closed，会被判死，而新 PR 可能复用同一 sha、正需要这条 run 的结论。现在 `branch in open_heads` 时不走规则 C，交给规则 B（规则 B 不杀有 open PR 的分支）。
- **副作用与边界**：规则 C 因此只在「分支确无 open PR」的受保护分支（main / release/* / hotfix/* / revert-*）上生效——那正是规则 B 唯一放过的面，两条判据不重叠、也不互相打架。受保护分支的 PR run 仍按 PR 状态清，长期分支的排队 run 仍不按「无 PR」清。
- **验证**：`--selftest` 11/11（新增「同 sha 重复 → 杀」「PR 已关但分支仍有 open PR → 不杀」两条；规则 C 的样本改到 `release/x`，因为它只在受保护分支上还有独立作用）。真实 dry-run：`open PR 分支 9 个`，queued/pending 8 条 → 计划取消 2 条（`t586-finance-export-ratchet` 旧 sha 取代 1 条、`ci/k47-hermetic-rust-affected` 同 sha 重复 1 条），未动清单里没有任何 open PR 分支。

## K58 预置口径只活在宿主上：`checkout@v5` 与 `Swatinem/rust-cache` 没有入仓覆盖 —— RESOLVED（2026-12-12 登记）

- **现象**：`#1535` / `#1553` 的 `db-tests`、`Migration Up-Down-Up`、`Rust Smoke`、`Rust Lint` 在 `Set up job` / `Run actions/checkout@v5` 就红，日志只有 `The request was canceled due to the configured HttpClient.Timeout of 100 seconds elapsing` 与 `Failed to download archive 'https://codeload.github.com/<action>/tar.gz/<sha>' after 3 attempts`；`runner_name=topems-ws09-01`，是本仓自建池。
- **根因（两层）**：
  1. K50 修好的预置脚本 `distact4.sh` 只在宿主上，**没有入仓**。谁改了 workflow、谁新增了 `uses:`，都不会自动覆盖到新 action。
  2. 采集面漏了一类：只扫 `.github/workflows/*.yml` 会漏掉复合动作里嵌的 `uses:`。`Swatinem/rust-cache@v2` 写在 `.github/actions/setup-rust/action.yml` 里（`enable-cache` 分支），于是宿主那批「26 个 action」里没有它；同期 `actions/checkout@v5` 也是新键（宿主只有 `v4`）。
- **判定法**：红在 `Set up job` 或 checkout 步骤本身（不是脚本步骤），报错含 `codeload.github.com` + `after 3 attempts`；在宿主上 `ls ~/actions-runner/_work/_actions/actions/checkout/` 只有旧 ref → 本条。与 K39（托管 runner checkout `early EOF`）、K46（`._*` 导致 `Access denied`）区分。
- **处置**：新增 `ops/runner/preseed-actions.sh`，按 K50 的口径（字面量 ref 键 + `<key>.completed` 时间戳标记 + `_work-*` 逐个铺）实现，并把采集面扩到 `.github/actions/**/action.yml`；`--check` 供巡检判定缺口、`--apply --bundle` 支持完全离线铺。口径与维护约定写进 `docs/ci/runner-policy.md` §5.5。
- **边界**：脚本只负责「把包铺到位」，不改任何 workflow 的 `uses:`；`github/codeql-action@v3` 体量大且不在 PR 必过链路，仍不预置。宿主上旧 `distact4.sh` 建议删除，避免两份实现各铺一半。
## K59 合并侧的硬门只写在脚本里：`enforce_admins=false` + 非绿态默认回落本地门禁 —— RESOLVED（2026-12-12 登记）

- **现象**：`#1535`（03:50 合入，`连接治理门禁` 03:42 已红）与 `#1553`（09:27 合入，`ci-fast` 还停在 attempt 2 被合并动作取消）都在 required check 未绿时进了 main，随后 main 连红两轮。`scripts/pr-merge.sh` 的判据本身没问题（`--selftest` 9 条全过、`incomplete` 已单列）。
- **根因两层**：
  1. **保护侧**：`gh api repos/paulwy/TOPEMS/branches/main/protection` 实测 `enforce_admins.enabled=false`。admin 身份（`paulwy`）可以直接 `gh pr merge --admin` 跳过红 check，脚本里的任何判据都拦不住「不走脚本的人」。
  2. **脚本侧**：`pending` / `cancelled` / `empty` 三种未判定态**默认**就改跑本地等价门禁，并且只要本地绿就合并。这与 `git-workflow.md` 写的「同一 head 连续两轮（间隔 ≥60 分钟）才允许替代」不一致——实际是「一看到 pending 就替代」，等于没有等待门槛。
- **判定法**：`gh pr view <n> --json mergedAt,headRefOid` 与失败 run 的 `created_at` 对比，合入时间早于 required check 的结论时间 → 带红合入；再读保护确认 `enforce_admins` 值，即可区分「脚本判错」与「脚本被绕过」。
- **处置**：脚本非绿态改为默认拒绝，本地替代只有显式 `--allow-local-gates` 且满 60 分钟才放行，并在 PR 自动留证据评论；`--admin` 改为「临时关 `enforce_admins` → 合并 → trap 恢复」+ 台账；新增 `scripts/ci/check-merge-protection.mjs` 把保护设置做成可核对的判据（7 条夹具自证），改 `pr-merge.sh` 时由 `preflight` 顺手跑。
- **边界**：保护设置本身不是代码，改动仍需在 GitHub 上执行；脚本自检读不到保护时退出码 2 记 SKIP，SKIP 不等于绿。
- **补记（同日实测）**：`enforce_admins` 子资源没有 PATCH —— 开启是 `POST .../protection/enforce_admins`、关闭是 `DELETE ...`，用 PATCH 一律 404，而 `--admin` 路径会把 404 当成「关不掉」直接拒绝放行。`enforce_admins=true` 已于 2026-12-13 生效，`node scripts/ci/check-merge-protection.mjs` 6 条全绿。

## K60 聚合门禁把 `cancelled` 判红：与 `pr-merge.sh` 的六分类互相矛盾 — OPEN（2026-12-13 登记，同日修复）

- **现象**：`#1558`（09:11）与 `#1562`（09:16）的整轮被取消后，`ci-fast` 打出 `FAIL：轻量门禁有红 -> frontend-gate=cancelled`，`Quality Gate` 同样把 `cancelled` 当红。两个 PR 的 `ci-state` 因此长期停在 `red`，重跑又把整轮再取消一次——2026-12-12 下午 #1558 单条 run 反复 `cancelled` 3 次、`#1562` 的 head `f3ad7f55` 累积出 100 条 check-run，其中 12 条 `cancelled`。
- **根因**：`.github/workflows/ci.yml` 的两处聚合判据都写成 `result in ('failure','cancelled')`。而 `scripts/pr-merge.sh` 头部明确写着 `cancelled` 是**未判定、不是红**（runner 掉线/重启/被并发组掐掉整轮时 GitHub 会这样记）。同一批结论，合并闸门判「未判定」，required check 判「红」，于是分支保护以 BLOCKED 挡住合并，而重跑只会把整轮再取消一次。
- **判定法**：`gh run view <run> --json jobs` 里看 `ci-fast` / `Quality Gate` 的失败步骤输出——若 `FAIL` 行只由 `=cancelled` 组成、没有 `=failure`，即为本条；真红一定伴随至少一个 `=failure`。
- **处置**：两处聚合改为 `failure → 红`；`cancelled` 过半（`count*2 >= total`）→ 红（整轮报废，不能代表跑过）；少量 `cancelled` → WARN 后放行，并在 step summary 写明「未判定，合并闸门仍由 `pr-merge.sh` 的 `cancelled` 语义把关」。`ci-fast` 的 `needs` 读到 0 条时直接红（判据根缺失）。
- **边界**：本改动只改「怎么读结论」，不改「结论怎么产生」。`cancelled` 放行的前提是 `main` / nightly 会重跑这批轻量门禁；若某条门禁长期只能靠 PR 触发，它被取消时仍应人工重跑，不要当成绿。

## K62 一台宿主多人共用一个 pnpm store：并发安装把 store 索引写坏 —— RESOLVED（2026-12-13 登记）

- **现象**：`#1590` 的 run `49017274089` 里 `Frontend Gate` 在 `pnpm install --frozen-lockfile` 阶段失败：`ERR_PNPM_READ_FROM_STORE Unexpected end of JSON input`（reused 1768 / downloaded 0，装到 1807 个包时读 store 索引出错）。同 run 里 Rust Lint / Rust Smoke / Gate L / Security Scan 同时红，全部落在 `topems-ws10-0*`。
- **根因**：ws10 一台宿主机挂了 8 个 runner 实例（`topems-ws10-01…08`），同一用户、默认 store（`~/.local/share/pnpm/store/v3`）被多条 job 并发读写；`pnpm/action-setup` 的 `dest: ~/setup-pnpm-${{ runner.name }}` 只隔离了 pnpm 二进制，没隔离 store。
- **判定法**：失败串搜 `ERR_PNPM_READ_FROM_STORE`；再用 `gh api .../runs/<id>/jobs` 的 `runner_name` 看是否集中在同一宿主的多实例上，即可区分「代码问题」与「宿主 store 竞争」。
- **处置**：`ci.yml` 里 9 个 `pnpm install` 步骤各加一层 `env: npm_config_store_dir: ${{ runner.temp }}/../.pnpm-store`。`runner.temp` = 该实例的 `_work-N/_temp`，`..` 即 `_work-N`：同实例跨 job 复用（缓存仍热），实例之间互不可见，不再互相写坏。
- **踩坑**：第一版把它放在工作流级 `env:` 上，GitHub 直接判 workflow 无效（run 起来 0 个 job、名字显示成 `.github/workflows/ci.yml`）——`runner` 上下文在工作流级 env 不可用，`actionlint` 会报 `context "runner" is not allowed here`。必须落到 job/step 级。
- **缓存也要一起指**：`actions/setup-node` 的 `cache: 'pnpm'` 是靠 `pnpm store path` 算缓存目录的，install 换到自定义 store 而 setup-node 不换，缓存就永远不命中——7 个带 `cache: 'pnpm'` 的 setup-node 步骤同样加了这份 env。注意这 7 处带 `if: runner.environment == 'github-hosted'`：**hosted 上缓存命中；自托管上这份 env 只为 install 用，不吃缓存**，别把「7 处都加了」读成「自托管也吃缓存」。
- **前提**：每个 runner 实例各自有独立的 `_work*`（`_work-10`、`_work-11`…）。隔离粒度就是 `_work` 这一层——同实例跨 job 共用 store（缓存仍热），不同实例互不可见。若将来改成「一台宿主多个实例共享一个 `_work`」，这条会退化成同宿主共享，隔离失效。
- **边界（其他 workflow 未改）**：`e2e.yml` 3 处、`e2e-web.yml`、`ai-tests.yml`、`storybook-docs.yml` 的 `pnpm install` 仍是默认 store，其 `runs-on` 全是 `ubuntu-latest`（每次新 VM，不存在同宿主并发），故不受本条影响；只有自托管 runner 宿主上的 install 才需要这份 env。
- **Windows 拼法**：路径按 `runner.os` 分叉，Windows 走 `format('{0}\..\.pnpm-store', runner.temp)`（`D:\a\_temp\..\.pnpm-store`），其余走 `format('{0}/../.pnpm-store', ...)`，避免 `D:\a\_temp/../` 混合分隔符。
- **缓存清理**：store 落在 `_work-N/.pnpm-store`（workspace 根，不在 repo 目录里），checkout 的 clean 不会碰它；但清理整个 `_work-*`（换 runner 版本或手工腾空间）会把缓存一起清掉，属可接受代价。
- **落地实证（ws10）**：run `49070396591` 的 `Frontend Gate` 落在 `topems-ws10-10` 并通过，日志里 `npm_config_store_dir: /opt/gh/runner-10/_work-10/_temp/../.pnpm-store`、装 1812 个包、`ERR_PNPM_READ_FROM_STORE` 出现 **0** 次——同一台宿主上原先进程间互写坏 store 的失败形态消失。
- **验证**：`npm_config_store_dir=/tmp/x pnpm store path` → `/tmp/x/v3`（pnpm 9 认该环境变量）；`actionlint .github/workflows/ci.yml` 与 main 版本同样只剩 290 条既有 SC2086，无新增；YAML 解析后断言「9 个 install 步骤 + 7 个 setup-node 步骤全部带该 env」。

## K64 `status-dead-columns` 在本机恒红：prod 镜像落后迁移链，列判定随库状态来回翻 —— RESOLVED（2026-12-12 登记，同日 prod 追平后收口；收口后本机仍会因快照再次落后而红，但那已是 `rc=2` 环境闸，不再是假漂移）

- **现象**：pre-push 的 `status-dead-columns` 在本机长期报
  `[dead-columns] FAIL 1 列判定漂移：lims.qa_lab_instruments.status: landed → code_ready_param`。
  同一天把脚本临时指向门禁库 `topems_gate` 复跑，红的又换成
  `plugin_finance.accounting_subjects.status: code_ready_param → archived`。两次都判「代码侧信号变了」，但代码没动过。
- **判据来源**：`scripts/gen-status-dead-column-report.py` 当时固定 `psql -d topems_prod`（`DSN` 常量，后由 `STATUS_DEAD_COLUMNS_DSN` 覆盖），
  `landed` 口径是「该列有 `%_sc` 且 `convalidated` 的 CHECK 约束」，判据本身要看**活库**，所以结论随所连库的状态变化。
- **实测（2026-12-12 本机）**：
  - `topems_prod._sqlx_migrations` 最新为 `20261207190000`，仓库里比它新的迁移有 **64 条**；
  - 基线记 `lims.qa_lab_instruments.status = landed` 是对的：`20261208380000_lims_instrument_status_codes.sql` 才给该列加
    `ck_qa_lab_instruments_status_sc`（`normal/calibrated/calibrating/maintenance/disabled`），prod 镜像没追到这条，查不到约束就降级成 `code_ready_param`；
  - 反方向：`20261212051240_drop_plugin_finance_accounting_subjects.sql` 把 `plugin_finance.accounting_subjects` 整表删了，
    `topems_gate`（已到 `20261212051240`）判 `archived`，基线仍写 `code_ready_param`——prod 一追平，这条会**真的**漂移。
  - **2026-12-13 复核**：本机 `topems_prod` 已追到 `20261212123018`（1162 条成功），上述「落后 64 条」是 12-12 当天的现场值；追平后 `--check` 只剩 `plugin_finance.accounting_subjects.status: code_ready_param → archived` 一条，`lims` 那条随约束就位自行消失。
  - **同日再复核（收口后的常态）**：当天仓库 head 又推进到 `20261213041458`，本机快照重新落后，`--check` 不再报漂移，而是 `rc=2 环境未达标`（脚本先比账本 vs 仓库 head，落后就不出判定）。这不是回归：判据从「静默算出假漂移」变成「明确拒绝判定」，pre-push 上见到 `rc=2` 应按环境型红处理——补库，或 `STATUS_DEAD_COLUMNS_DSN` 指到已到 head 的库，不要动基线。
- **处置**：**不要**用本机 `--write` 收口。以本机 prod 现状重生成会把 `landed` 错降成 `code_ready_param`，等于拿错基线换绿。
  正确顺序是 prod 追平迁移链后再跑一次：

  ```bash
  python3 scripts/gen-status-dead-column-report.py --write
  python3 scripts/gen-status-dead-column-report.py --check   # 预期 PASS 0 漂移
  ```

  预期只动这两处：`lims.qa_lab_instruments.status` 保持 `landed`、`plugin_finance.accounting_subjects.status` 变 `archived`。（**2026-12-12 已完成**：基线翻转由 #1564/#1585 落地，此处保留作为判据说明，勿再照着重跑 `--write`。）
- **收口跟踪**：镜像追平后的基线翻转**已在 main 落地**——#1564 把该列翻成 `archived`（并给脚本加了「目标库落后迁移链即 rc=2、`STATUS_DEAD_COLUMNS_DSN` 可换库」的根治），#1569 关闭后由 #1585 接管「改名归档 / 直接删除」的区分；本 PR 只登记判据缺陷本身，不带证据文件。K64 登记合入后，issue #1571 即可关闭（关闭动作不依赖本 PR 携带 JSON/MD 改动）。
- **根治（已随 #1564 落地）**：脚本现在先比「目标库账本 vs 仓库迁移 head」，落后就 `rc=2` 拒绝出判定，并提示用 `STATUS_DEAD_COLUMNS_DSN` 指向已到 head 的库；诊断旧库必须显式 `STATUS_DEAD_COLUMNS_ALLOW_STALE=1`。本条描述的「随所连库状态来回翻」从此不会再静默发生。
- **边界**：不改脚本的 DSN 指向、不改基线、不把 `--check` 放宽成「缺约束就跳过」——那会把「prod 是否真落地」测不出来；库落后时应当补库或换到已到 head 的库，而不是放宽判据。

## K67 有 run、0 个 job、永久 `pending`：整轮从未被调度，`ci-fast` 永远不会产出 — OPEN（2026-12-13 登记）

- **现象**：`#1615` 的 CI run `49060478834` 于 `2026-12-13T03:14:21Z` 创建，`updated_at` 停在 `03:14:22Z`，`status=pending`、`conclusion=null`、`/jobs` 返回 **0 条**，两小时不动；`#1563` 的 run `49038497329` 自 `23:09:48Z` 起 `in_progress`，同样迟迟没有 job 落地。两条 PR 的 `pr-merge.sh --ci-state` 恒为 `state=incomplete missing=ci-fast`——因为整轮压根没被调度，`ci-fast` 不会产生，分支保护永远 BLOCKED。
- **已排除**：不是 fork（`head_repository` 就是 `paulwy/TOPEMS`）；不是容量（同刻仓库全局 `queued=3`、`pending=3`，`main` 的 run `49062819559` 同时段正常跑完）；不是并发组残留（对 `#1615` 先 `gh run cancel` 再 rerun，旧 run 已 `cancelled`，组已释放）；不是 PR 本身坏了（`close`→`reopen` 生成新 run `49066792058`，仍是 0 job `pending`）。
- **判定法**：`gh api repos/<owner>/<repo>/actions/runs/<id> --jq '{status,conclusion}'` 与 `.../runs/<id>/jobs` 并用——`status=pending`、`conclusion=null`、jobs 数为 0，且持续时间超过 10 分钟，即本条。对照：正常排队态是 `queued` 且**已经带 job 条目**（job 处于 `queued`）。0 job 说明 workflow 解析/调度这一层没过去，与 runner 无关。
- **处置**：按 `cancel → rerun → close/reopen` 三级依次试；三级都无效只能等 GitHub 侧自愈（本次两轮均未自愈），并让作者推一个新 commit 触发第 4 条路径。**不得**把它当绿，也不得用 `--admin` 绕过——`pr-merge.sh` 已把它归 `incomplete`，语义正确，问题在调度不在判据。
- **后续（同日 05:16 后自行恢复）**：`#1615` 经 close→reopen 生成的 run 最终产出 job，`ci-fast` / `Quality Gate` 转 success，该 PR 于 `2026-12-13T07:32:15Z` 合入——说明这一类属于调度侧临时故障，不是 PR 或判据问题；但恢复时机不可控（本轮从 03:14 卡到 05:16），四步处置照旧。
- **边界**：本条目只登记现象与排查路径，没有自动化兜底。若后续再出现第三条同类轮次，应考虑在 PR 守望里加一条「`pending` 且 0 job 超 10 分钟即告警」的探测，而不是继续人工盯。

## K65 ws10 宿主侧不可信：git 代理 `192.168.110.61:8898` 不可达 + 编译产物写坏，落该宿主的 job 全变假红 — OPEN（2026-12-13 登记）

- **现象（两种指纹，同一个宿主）**：
  - `#1621` 的 `Gate ST`（`topems-ws10-12`）与 `OpenAPI Contract Gate`（`topems-ws10-08`）：`fatal: unable to access 'https://github.com/paulwy/TOPEMS/': Failed to connect to 192.168.110.61 port 8898`，紧跟 `fatal: remote error: upload-pack: not our ref <sha>`，git 退出 128，死在 checkout。
  - `#1615` 的 `Rust Smoke`（`topems-ws10-11`）：编到 `topems-portal` 时 `error: failed to build archive at .../libtopems_portal-*.rlib: failed to map object file: memory map must have a non-zero length`，cargo 退出 101——产物被写成 0 字节，属宿主磁盘/文件系统问题，不是编译错误。
- **根因**：一类是出口代理单点。`.github/workflows/ci.yml`（约 159–165 行）写明「2026-12-11 起镜像/代理归宿主环境，各宿主已配 CONNECT 代理」，即 git 的 `https://github.com/` 由宿主 `192.168.110.61:8898` 承担；该端口现不可达（机器 22 端口通、8898 不通），checkout 直接死。另一类是宿主磁盘写坏，表现为 rlib 长度 0。
- **判定法**：日志出现 `Failed to connect to 192.168.110.61 port 8898` / `upload-pack: not our ref`，或 `failed to map object file: memory map must have a non-zero length`，即本条；对照同 PR 在 `ws09-*` / `topems-win-*` 上的同名 job 是否通过——通过即为宿主问题，不算 PR 的红。
- **处置**：代理侧在 `192.168.110.61` 上把 8898 拉回来（或临时给该宿主 runner 去掉代理直连）；磁盘侧清理 `_work-*` 下的 `target/` 并检查剩余空间与文件系统。恢复前不要把这两类红记到 PR 作者头上，也不要重跑到绿为止——重跑只会再撞同一个宿主。
- **边界**：代理与磁盘都是单点，没有 fallback。是否给宿主加「代理不可达则直连」的兜底、以及给 ws10 的 `_work-*` 加磁盘水位门禁，需要单独评估（直连在这些宿主上历史不稳定，见 159–165 行注释）。

## K68 WS04 扁平 `_work-N` 逃过权限守卫：`_actions` 混入 root 属主 → 写 `.completed` 报 EACCES，job 10–12 秒速挂 — 已修复（2026-12-13，`#1645`）

- **现象**：`topems-win-01` 在 `2026-12-13T10:51–10:55Z` 连续接 7 个 job，每个 11–12 秒 `completed with result: Failed`（`Rust Lint`、`Cargo Test`、`Rust Smoke`、`Gate L`、`HRM setup API smoke`、`Frontend Gate`），任何 step 都没跑起来。job log 只有 13 行，末段是 .NET 栈：`Access to the path '/home/tykj/_work-1/_actions/pnpm/action-setup/.../<hash>.completed' is denied`（同类条目还有 `actions/deploy-pages`）。对照：`Service startup`、`GITHUB_TOKEN Permissions` 都正常打印，说明死在 action 归档物化阶段。
- **根因**：WS04 的 workFolder 两种布局混用——`win-1/2/6/7/10/11` 是扁平绝对路径 `/home/tykj/_work-N`（与 `actions-runner-N` 平级），`win-3/4/5` 是相对路径 `_work-N`（落在各自 runner 目录内）。`ops/runner/tool-perm-guard.sh` 原先只扫 `<runner目录>/_work-*/_tool|_actions`，扁平布局整条漏扫；一旦有 root 会话（手工排查、`sudo` 跑过脚本）在 `/home/tykj/_work-N/_actions` 留下 root 属主条目，tykj 身份的 runner 再去写 `.completed` 标记就被拒。修法见 `#1645`（`f5a358ba2`，`tool-perm-guard.sh` +13 行，把扁平布局一并纳入扫描）。
- **已排除（不必重查）**：`_actions` 下 `find ! -user tykj` 在两个采样时刻都是 0（脏条目已被清掉，这也是「现场看着全对」的原因）；无 ACL（`getfacl` 空）；`lsattr` 无 `+i`；磁盘 `/dev/sdd` 1007G 用 18%；`/home` 为 `rw`；systemd unit 无 `ProtectHome` / `ReadOnlyPaths`，`User=tykj`；`sudo -u tykj touch` 目标路径可写。这些「全部正常」恰恰说明问题在极少数 root 残条目，而不是整体权限模型。
- **判定法**：job 在 10–15 秒内、任何 step 之前失败，且 job log 出现 `Access to the path '.../_actions/.../*.completed' is denied` → 在宿主上 `find /home/tykj/_work-N/_actions ! -user tykj | head`，命中即本条。**不要**在 journald 里找这个异常：`journalctl -u actions.runner... | grep -c 'Access to the path'` 对 9 个 unit 全为 0，异常只写进 GitHub 的 job log。据此判红会把空跑 12 秒的 job 记到 PR 作者头上。
- **处置**（按实例、空闲时做，避免把在跑 job 记成 cancelled 而触发 K60 的「过半取消→红」）：
  1. `ps -eo cmd | grep 'actions-runner-N/bin/Runner.Worker' | grep -v grep` 为空才动手；
  2. `sudo rm -rf /home/tykj/_work-N/_actions`；
  3. `sudo systemctl restart actions.runner.paulwy-TOPEMS.topems-win-N.service`；
  4. `systemctl is-active` 确认 `active`，journal 看到 `Listening for Jobs` 即恢复。
- **额外加固（因果未证，仅作同宿主隔离）**：9 个 runner 原本共用 `ACTIONS_RUNNER_ACTION_ARCHIVE_CACHE=/home/tykj/action-archive`，本次改成一实例一目录 `/home/tykj/action-archive-N`。这与 `#1597` 的 pnpm store 按实例隔离属同一类风险（同宿主多实例写同一可写缓存）。回滚方式：把各 `.env` 改回单行共享路径并重启对应服务。
- **实测（2026-12-13 11:30–11:47Z）**：`win-10` 处置后连续两个 job `Quality Gate`、`Detect Changes` 均 `Succeeded`（此前 6 小时 7 次 `Failed`）；`win-11` 处置后接到的 `ci-fast` 39 秒失败，属同轮调度尾巴，暂无第二个样本可判断是否已干净。`win-01` 处置时仍有一个自 11:10Z 起的长 job 在跑，未打断，其缓存清理待该 job 结束。
- **边界**：本条只覆盖「扁平 `_work-N` 漏扫」这一条路径。根治靠 `tool-perm-guard.sh` 每次落在宿主的 guard 都跑一遍；root 手工操作仍可能再造脏条目，所以判定法要留着当兜底。
## K66 合并硬门可以被「拆保护 → 合 → 装回」绕过，而且没人记账 —— 检测已建立（2026-12-13 登记）

- **现象**：`#1590` 在 `ci-fast` 为红（ws10 宿主侧写坏，见 K65；该红由 #1597 修）时被合进 main：`topmap163` 20:23:48Z 批准、`paulwy` 20:24:04Z 合并，而台账 `docs/audit/2026-12/2026-12-09-merge-bypass-ledger.md` 当时并不存在。
- **根因**：`enforce_admins=true` 只约束「走 GitHub 合并按钮 / 走 `pr-merge.sh`」的人。持 admin token 的进程可以直接 `DELETE .../protection/enforce_admins` → `gh pr merge` → `POST ...` 装回，三步做完不留任何痕迹；`pr-merge.sh` 的台账只在它自己被调用时才写。
- **处置**：新增 `scripts/ci/check-merge-bypass-ledger.mjs`（25 条离线自证），按**合入时刻**取当时最近一次 `ci-fast`，分成 green / recorded / unrecorded / early / absent / unknown 六类；非绿或未出结论**且台账无记录**即判红——留痕即放行，`early`（合入时还在跑 / 合完才起跑）在有表格行时归 `recorded` 而不是判红，否则「补了台账照样红」，历史那批「合入时未出结论」的案例永远补不绿。挂 `ci.yml` 的 main push（job `merge-bypass-ledger`，并入 `ci-fast` 与 `ci-converge` 的 needs）。**效果是「硬合之后 main 的那次 push 立刻红，并一直红到补台账的提交合进 main」**——不是只红一次，也不是 flaky。
- **窗口 = 滚动的近 48 小时，且有生效下限**：`SINCE_HOURS=48` 每次运行现算，起点取 `max(now-48h, SINCE_FLOOR)`，`SINCE_FLOOR=2026-12-15T00:00:00Z`（本 PR 合入后的次日零点，UTC）；`--since` 只用于手动补账/审计。**不能用写死的固定基线**（初版 `2026-12-13T03:00:00Z`）：合入速率实测 ~75 条/天，固定基线让窗口无限拉长，约 3 天顶到 `--limit` 就 `exit 2`，此后每次 main push 都红；加了下限后窗口宽度恒定 ≤ 48 小时，过了生效时刻 48 小时即纯滚动。**也不追认生效前的历史**：实测同一窗口内已有 11 条「合入时 non-green」+ 21 条「合入时 required 未出结论」，追溯等于让 main 在启用瞬间常红。列表按 `updated` 倒序扫、扫到 `updated < since` 即停（`updated >= merged_at` 恒成立），**不是**先取 N 条再按时间过滤——那样窗口外/内的旧合入会互相挤，实测 20 条约等于 9.5 小时，够藏下一次带红合入。`--limit` 只是安全上限（默认 300，撞上限 `exit 2`），不参与筛选；48 小时 ≈ 150 个合入，离上限有一倍余量。
- **check-runs 必须翻页取全**：本仓 head 的 check-run 实测已破 100 条，只取第一页时 `ci-fast` 一旦落在尾部就会被读成「该 sha 没有 ci-fast」→ `absent` → 默认 WARN 放行，正好放过要抓的场景。现在按 `total_count` 翻页，取不全的 sha 判 `unknown`（红），并在文案里区分「取数缺陷」与「留痕缺陷」。
- **判据顺序最容易错**：check-run 的 `conclusion` 是**当前**值，不是合入那一刻的值。必须先用 `completedAt <= mergedAt` 确认「合入前已出结论」，再判 success=green；只按 conclusion 判会把「合入时还在跑、合完才变绿」记成 green——那恰好是本台账要抓的东西。`unknown`（读不到 mergedAt / check-runs 截断）同样判红，不能按「基线前」静默放掉。比较时间用 `Date.parse`，不用字符串序。
- **台账匹配只认表格行的第 2 列**（`^\s*\|[^|]*\|\s*#N`）：只认「行首是 `|` 且 `#N` 落在第 2 格」，否则「现象」段或别行「原因」里写一句「依赖 #1590 的修复」就会替 `#1590` 留痕。台账不存在时脚本单独提示（`ENOENT` 与空文件区分），FAIL 文案不再指向一个 404 文件——本 PR 已提交标题 + 表头的空台账。
- **基线盘点（`--since 2026-01-01`，全窗口扫）**：`#1576`/`#1581`/`#1595`/`#1606` 是「合入时 ci-fast=failure」，`#1583`/`#1573`/`#1584`/`#1585`/`#1591` 是「合入时尚未出结论」，`#1590` 是「head sha 上根本没有 ci-fast」，`#1582`/`#1586` 正常绿。这些没有一条进了台账——「带红合并」在这个仓是常态而不是意外。基线之前的只统计不判红：不追认，也不假装没发生。
- **absent 的边界**：`absent` 只 WARN，因为纯文档 PR（K51：`paths-ignore` 让整条 workflow 不触发）本来就不会有 `ci-fast`。代价是「真该有却完全没跑」的也只会告警；要收紧就加 `--strict-absent`，暂不默认开。
- **基线数字为什么是 67/23**：`scripts/ci/gate-selftest-coverage-baseline.json` 在 main 上本身就落后两条——`--write-baseline` 在 `origin/main` 上算出 `ci_total=66`、`mutation=23`（多出 #1573 的 `check-cargo-pkg-names.py`），而提交里存的是 64/22；`--check` 是只降不增的棘轮所以一直没红。本 PR 在真实值上再加自己这一条：`ci_total` 66→67、`mutation` 23 不变、`total` 70 不动（新增脚本只在 `run-gate-selftests.sh` 注册，进 `ci_total` 不进 lefthook 口径的 `total`）。所以这份 diff 里那 +3/+1 有一部分是在收 #1573 的漂移，不是本 PR 自己涨的。
- **边界**：脚本读 PR/check-run 需要 `checks: read` + `pull-requests: read`；读不到时退出码 2 记 SKIP，SKIP 不等于绿。它只做事后判定，拦不住合并动作本身——要拦得靠 `enforce_admins` + 不给自动化 admin token。挂进 `ci-fast`/`ci-converge` 的 `needs` 后，main push 的 required 链路多了一个「GitHub API + 网络」依赖：拿不到 token 或 API 5xx 会让 main 红，这是有意的（宁可红也别静默放行），10 分钟超时兜底。
- **job 跑在托管 runner 上，但 checkout 压薄**：自托管共享出口 IP 只有 60 次/小时 API 配额，本 job 每次 20+ 次调用放自托管更糟；托管侧在本仓偶发 9 分 25 秒 checkout（K39/K43），所以 `fetch-depth: 1` + `sparse-checkout`（`scripts/ci`、`docs/audit`），只拉脚本与台账。

## K72 `Rust Tests` 在 PR 上必然超时成假红（60 分钟线卡在第 11 步）— 已调（2026-12-13 登记）

- **现象**：`#1598` 的 `ci.yml` run `49121459428`（head `bbc6f5bae`）里 `Rust Tests` 连续两次被判失败，但失败点都是同一个 `completed/cancelled` 的步骤，不是编译错误也不是测试失败：
  - a1：`started_at=16:58:16Z`、`completed_at=17:58:42Z`，第 11 步 `Verify sqlx offline cache consistency` 记 `cancelled`，其后 12~18 步全部 `skipped`（下一步 `Quick check` 没开始）。
  - a2：`18:25Z` 起跑，`19:20Z` 同样的第 11 步 `cancelled`。
- **根因（不是 flaky）**：`rust-test` 的 `if` 只允许 `pull_request` / `schedule` / `workflow_dispatch`，**main push 上这个 job 是 `skipped`**（实测 main 的 `49138607465`/`49134288147`/`49132525285` 三条都是 `skipped`）。也就是说它只在 PR 上跑，sccache 里几乎没有它要的那批产物；而第 11 步本质是 `cargo sqlx prepare --check`，要整仓编译一遍。实测两次都在第 59~60 分钟被 `timeout-minutes: 60` 掐在最后一段，GitHub 把正在跑的步骤记成 `cancelled`、job 记成 `failure`。
- **判定法**：job `failure` 但失败步骤是 `Verify sqlx offline cache consistency` 且结论 `cancelled`、`started_at` 到 `completed_at` 恰好 ≈60 分钟 → 本条。对照：真编译失败会有 `error[E…]` / `error: could not compile`，真测试失败会落在 `Run unit tests with nextest` 或 `Run integration tests with nextest`。
- **处置**：`timeout-minutes` 60 → 120（本条目随 `ci.yml` 一起改）。它不是 required check（required 只有 `ci-fast`），但它的假红会污染 `reviewDecision`、`pr-merge.sh --ci-state` 的 `state`（`failure` → 红）与 run 终态，等于把「基础设施慢」记到 PR 作者头上。
- **边界**：调时限只是止血。真正的修法是让 PR 侧不再重编整仓（把 `sqlx prepare --check` 挪到有缓存维护的 lane，或改成只校验 diff 涉及的 crate），这条留着待评估；另外 sccache 已顶到 32G 上限、`Cache errors=4`，缓存驱逐也会放大耗时（见 K65 的宿主侧问题）。

## K71 `Frontend Coverage` 恒有 1~2 条 30s 超时，红项每次不同 —— RESOLVED（2026-12-14 登记）

- **现象**：`Frontend Coverage` 随机红，失败用例每次不同（`BIComparisonPage`、`MesAnalyticsNoFakeData`、`im DashboardPage`、`extended-pages-data` smoke 的 HRM 绩效列表…），报错统一为 `Error: Test timed out in 30000ms`。同一个 commit 上重跑往往转绿，`Frontend Tests (shard-N)` 分片 job 却常常是绿的。
- **根因**：CI 的 self-hosted 宿主是多 lane 共租——同一台机器上并跑 12 条 runner（`topems-ws10-01..12`）加 `lane-*`、`io` 池作业，负载常年几十。`testTimeout: 30000` 是本地单跑的手感值；在共租宿主上一个本来几秒的 jsdom 用例会被 CPU 争抢拉到几十秒，于是被判超时。分片 job 因为每片只跑 1/5 的用例、单进程压力小，反而不容易触发。
- **为什么不能靠 rerun**：红项随机、`Quality Gate` 是透传，rerun 会让队列看起来一直有红；且 rerun 打在 in-flight run 上会把正在跑的 job 掐掉（表现为 `route-graph … died with <Signals.SIGTERM: 15>`），把别的门禁也一起弄红。
- **修法**：`apps/web/vitest.config.ts` 的超时按环境分档——CI 下 `testTimeout`/`hookTimeout` 放宽到 60s，本地仍 30s。不掩盖断言失败，只给被抢占的机器留余量；本地回路不受影响。
- **边界**：这不是性能修复。真正的根治是别把 12 条重 lane 和前端 job 挤在同一台宿主的同一批 CPU 上（lane 亲和/并发上限），本条只保证共租现状下门禁不再随机红。
## K72 同一 PR 的新 push 被上一条 run 冻结到小时级：`concurrency` 一律不取消的反面代价 — 已修复（2026-12-19，`#1937`）

- **现象**：同分支再推一个 commit，新 run 长时间停在 `pending`，`/jobs` 里 job 全是 `queued`，池子里却有大量空闲 lane。最坏一次：`#1933` 旧 head `c9ab5e8c8` 的 `Rust Tests` 在 `topems-ws09-02` 上跑了 **50 分钟**，这期间该分支新 head 的 run 一直 `pending`；`gh run cancel` 与 `POST /runs/{id}/force-cancel` 都退不掉那条 run，最后只能 `systemctl restart` 该 lane 单元，它才转 `cancelled`，新 run 立刻起跑。
- **根因**：`ci.yml` 的 `concurrency` 在 K39 里被设成 `cancel-in-progress: false`（理由是「不砍已经跑了 10~20 分钟的重活」），组内只允许 1 running + 1 pending，新 run 会把**排队中**的那条顶掉，但**在跑的那条必须自己结束**。一旦在跑的是长活（`Rust Tests` / `db-tests` / `Migration Up-Down-Up`），同分支的反馈延迟就退化成「长活的剩余时长」，实测到小时级。`sweep-stale-runs.py` 只清 `queued/pending`，对这一层无效。
- **判定法**：`gh api repos/<o>/<r>/actions/runs/<id> --jq '{status,conclusion,run_attempt}'` 显示 `pending`/`in_progress` 且 `updated_at` 长期不动；同组内另有一条 run 处于 `in_progress`，其 job 落在某条 lane 上且 `started_at` 已久。**不要**先怀疑容量或 GitHub 调度（K67）：K67 是「0 job 的 pending」，本条是「job 齐、只是被组挡住」。
- **修法**：`cancel-in-progress: ${{ github.event_name == 'pull_request' }}`。组名本来就带 `-${{ github.event_name }}`，PR 组（`pr-{head.repo.full_name}-{head.ref}`）与 push 组（`github.ref`）永不互相取消，因此只对 PR 生效。
- **为什么现在敢砍**：`#1933` 已给 44 个 job 全部补上 `timeout-minutes`，被砍的损失从「无限」变成「最长 75 分钟」；而 PR 上旧 run 的结论本来就没人要（作者已推新 commit）。
- **边界**：① push 到 main 的 run 仍然不取消（发布门禁要留档），过期排队继续交给 `scripts/ci/sweep-stale-runs.py`；② 取消会中断长活，被中断的 job 留下的测试库/lane 残留由宿主侧 `topems-ci-clean`、`topems-clean-runner-work` 两条 cron 收；③ 聚合门禁（K60）对 `cancelled` 的判定不变，旧 commit 上 cancelled 会变多，属预期噪声；④ fork PR 暂无样本（本仓 PR 均来自本仓分支）。
- **回退**：把该行改回 `false` 即可，无其它耦合。
