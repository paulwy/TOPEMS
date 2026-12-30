# 数据层硬化 —— 生产窗口执行方案

- 窗口版本：`20261221205000` ~ `20261221205004`（5 笔；原定 12-19 开窗未开，12-21 因低于生产账本水位被判插队而改号，SQL 内容未改）
- 执行结果：已于 2026-12-22 执行完毕，见 `docs/ops/data-layer-hardening-window-2026-12-22.md`；本文保留为方案原件
- 方案制定：2026-12-19
- 执行人：paulwy（生产入口只允许人工在窗口内执行）
- 前置审计：`docs/database/data-layer-audit-2026-12-15.md`
- 执行包与逐条决定：`database/hardening/2026-12-15/README.md`

## 1. 本窗口做什么

| 版本 | 内容 | 事务 | 破坏性判定 |
|------|------|------|-----------|
| `205000`<br>(原 124107) | 668 个 `updated_at` 触发器、26 条 `NOT VALID` 约束 VALIDATE、111 个金额列 `double precision → numeric(18,4)`、164 个 `tenant_id` 默认值清零、26 张审计表租户策略、2 个生成列卸载重建 | 单事务 | 类型变更走守卫式（每列先查 `information_schema`）；2 条生成列 `DROP COLUMN` 带豁免标记，需 `--allow-destructive=20261221205000` |
| `205001`<br>(原 124108) | 503 个 `CREATE INDEX CONCURRENTLY`（tenant_id 首列、审计复合）、172 个重复索引 `DROP INDEX CONCURRENTLY`、16 个冗余唯一键删除 | **非事务**（文件头 `-- no-transaction`） | 无破坏性语句（gate 判定 OK） |
| `205002`<br>(原 124109) | SCM 演示数据清退（固定 UUID + `*-DEMO-*` 指纹，9 条 DELETE） | 单事务 | 文件内 `is_prod := TRUE`，无条件执行 |
| `205003`<br>(原 124110) | `public.fn_seed_tenant_dicts(uuid)` 字典供给函数 | 单事务 | 无 |
| `205004`<br>(原 124111) | 7 条状态 CHECK 由 `string_to_array` 改 `ARRAY[...]` 字面量，`DROP CONSTRAINT IF EXISTS` + 重建 + VALIDATE | 单事务 | 守卫式（`IF EXISTS`，gate 判定 OK） |

不属本窗口：`20261004000001`、`20261213041458`、`20261213114426` 三笔 finance 迁移仍 pending，按各自原有计划走。

## 2. 时间安排

**窗口：2026-12-19（周六）23:00 – 2026-12-20 00:30（CST）**，预留 90 分钟。

选这一槽的理由：124108 的并发建索引在真实数据量下是唯一不确定项；周六深夜业务写入最低，`CREATE INDEX CONCURRENTLY` 失败只会留下 `INVALID` 索引、不锁写。若当晚窗口未开，顺延到 **12-20（周日）00:30** 同一槽位，不要挪到工作日白天。

时间盒：开窗前 10 分钟做备份与基线，执行段按实测预估 ≤15 分钟（含锁等待），验证 15 分钟，超 60 分钟未过验证点就直接按第 6 节回滚，不硬扛。

## 3. 开窗前置（T-30min）

```bash
cd /Users/air/TOPEMS
export PROD_CHANGE_TICKET=TOPEMS-DATA-20261219   # 窗口票据号，写进变更单
# 1) 全库备份（必须落在独立磁盘，不写 /tmp）
ssh <prod> "pg_dump -Fc -d topems -f /backup/topems_pre_hardening_$(date +%Y%m%d%H%M).dump"
# 2) 基线指标（结果贴进变更单）
psql "$PROD_URL" -f scripts/ci/sql/hardening-baseline.sql
# 3) 演示数据命中行数（124109 的 DELETE 实际会删多少行）
psql "$PROD_URL" -c "select count(*) from scm.purchase_orders where deleted_at is null and (po_no like 'PO-INB-T57-%' or po_no='PO-DEMO-T60')"
```

命中行数预期为 0（生产从未灌演示数据）。**若不为 0，停下**：说明生产混入了演示合同，需人工确认后再决定是否放行 124109，不可直接执行。

备份与基线都留档后，再进入执行段。

## 4. 执行段

```bash
bash scripts/migration/apply-forward.sh --prod --db topems_prod \
  --allow-destructive=20261221205000 \
  --only=20261221205000,20261221205001,20261221205002,20261221205003,20261221205004
```

要点：

- `--only` 只豁免「定向迁移命名」这一层，破坏性守卫照常执行。`205004` 已全守卫式（rc=0）；`205000` 除 111 条类型变更（守卫式）外，还有 2 条 `erp.fixed_assets` 生成列 `DROP COLUMN`（`net_value` / `monthly_depreciation`，卸下后同段按原表达式重建），因此必须带 `--allow-destructive=20261221205000` 与 `PROD_CHANGE_TICKET`；脚本会先跑 `--approve-ticket` 预演并生成计划 JSON，预演通过才执行。实测 12-22 窗口的 `--allow-destructive` 只接受单版本，故批次要拆两段（见 12-22 执行记录）。
- `205001` 文件头有 `-- no-transaction`，脚本对该文件跳过 `--single-transaction`，整文件执行成功后再单独补 `_sqlx_migrations` 行；这一段失败不会回滚已建索引，脚本会立即中止，需人工核对 `pg_index.indisvalid` 后重跑。
- 失败即 fail-fast，后续版本不再执行（2026-11-09 事故后的既定行为）。失败后先看 `${TMP_ROOT}/topems_forward_last.log` 末尾 5 行。

## 5. 验证段（窗口内必须全绿）

```bash
psql "$PROD_URL" -f scripts/ci/sql/hardening-baseline.sql
```

| 指标 | 期望 |
|------|------|
| `updated_at_triggers` | ≥ 660（生产表数与 dev 同量级，dev 为 678） |
| `not_valid_constraints` | 0 |
| `tenant_id_defaults` | 0 |
| `invalid_indexes` | 0（并发索引全部有效） |
| `duplicate_index_groups` | **`20261226111605` 应用后为 0**（两步合成，缺一步都会读非 0）：① 2026-12-26 口径修正——`archive` 已排除，同列但**谓词不同**/**opclass·collation 不同**/**ASC-DESC 次序不同**的索引不计入，无效索引不在此指标（由 `invalid_indexes` 单列），故 `20261221205007` 带入的那 1 组降为误报；② `ai.ai_settings` 主键与同列冗余 UNIQUE 这最后 1 组真重复由 `20261226111605` 删除。**只改口径没跑该迁移的库会读到 1，属预期** |
| `float8_amount_cols` | 0 |
| `str_to_array_checks` | 0 |
| `dict_types_platform` / `dict_items_platform` | 77 / 397 |
| `dict_provisioning_fn` | 1 |
| `hardening_ledger_rows` | 5（版本号 `20261221205000`~`20261221205004`）；**0 只在批次没写进账本时才合法**——dev 是 psql 手工执行这段 SQL，`_sqlx_migrations` 无这 5 行，故 dev 读 0 属预期；生产已登记，读到 0 即失败 |
| `demo_po_rows` | 0 |

全部命中 → 在变更单记「通过」，跑一次 `bash scripts/ci/regen-derived.sh` 确认派生资产无漂移，收窗。

## 6. 回滚

| 版本 | 回滚方式 |
|------|---------|
| `205000`<br>(原 124107) | 无 down。DDL 与列类型变更不可逆：从 T-30 备份 `pg_restore` 到新库、切流，或按备份单表恢复金额列后再回切 |
| `205001`<br>(原 124108) | 可逆：删掉新建索引、按 `database/hardening/2026-12-15/README.md` 的 16 个唯一键清单重建（恢复全局唯一语义） |
| `205002`<br>(原 124109) | 数据级：从备份按 `scm.*` 9 张表的行恢复 |
| `205003`<br>(原 124110) | `DROP FUNCTION public.fn_seed_tenant_dicts(uuid)` |
| `205004`<br>(原 124111) | `DROP CONSTRAINT IF EXISTS` 后按旧 `ANY(string_to_array(...))` 定义重建（旧定义见审计报告附录） |

回滚触发线：验证段任一硬指标不达标且 15 分钟内无法定位，直接回滚，不在窗口里做实验。

## 7. 已完成的演练证据

在 `topems_pre`（`/tmp/topems_pre_hardening.dump` 还原，2026-12-19 12:53 快照）上按生产顺序重放 5 笔，单笔耗时均 < 1s：

- 124107 rc=0、124108 rc=0（非事务执行）、124109 rc=0、124110 rc=0、124111 rc=0
- 终态与 dev 库逐项一致：`updated_at` 触发器 678、`NOT VALID` 0、`tenant_id` 默认值 0、金额 float8 0、字典平台租户 77 类 / 397 项
- `check-destructive-sql.mjs --strict` 对 5 个文件全部 rc=0

演练库只有空表结构，**索引构建耗时不能代表生产**；生产执行段以 `lock_timeout` 与并发索引为准，不按演练的 1 秒估时。

## 8. 遗留项与责任归属

| 编号 | 事项 | 处置 |
|------|------|------|
| H-01 | `hrm.companies.uq_companies_tenant_id_id` 被 14 个外键当目标，124108 里保留未删 | 保持 KEEP。改 14 个 FK 指向 `(tenant_id, id)` 的收益不抵风险，登记为架构债，随 HR 模块下次重构处理 |
| H-02 | 8 个「只在库、磁盘已删」的幽灵版本（含 `20261103180000` 声称转 uuid 但未生效） | 已在 `migration-debt-register.md` 6.1 节登记为仅库内热修，不再补文件 |
| H-03 | 3 笔 finance 迁移 pending（`20261004000001` 等） | 不属本窗口，按 finance 自己的排期 |
| G-01 | `check-destructive-sql.mjs` 看不见 `DO $$` 块内的 DML（124109 的 9 条 DELETE 属此类） | 门禁缺口，已登记；缓解手段是开窗前的人工行数核对（第 3 节第 3 步） |
| G-02 | `apply-forward.sh` 原先对 `-- no-transaction` 型迁移无分支，124108 会被事务包裹拒绝 | 已修：识别文件头标记，非事务执行 + 事后补账本行 |
