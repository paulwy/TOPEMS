# 20261202001200 `bi.reports.status` CHECK 约束收紧方案（2026-12-02）

> 性质：只读勘查结论 + 交 scm/迁移归属批次落地的改造清单。**本轮未改迁移、未改账本、未在 prod 执行任何 DDL。**
> 关联：`docs/audit/2026-11/遗留问题总清单-2026-11-30.md` §8.2.1 `migration-state-db` 挂账行（020 checksum 漂移）。

## 零、结论先说

- **阻断现象**：pre-push `migration-state-db` 报 `checksum_drift=1`，指向已应用迁移 `20261202000020_status_check_batch_e.sql`；连库效应探针 3/3 可追溯到 commit `e2663f248`。
- **根因**：020 初版按 pg-enum `bi.report_status` 宽集 **6 值**（draft/published/archived/pending/scheduled/cancelled）在 prod 落地；后续 scm 权限契约批次 `72bd6759e` 把**磁盘文件**收紧为 **3 值**（draft/published/archived），prod 库内约束未跟进。于是出现两层漂移：
  1. **结构漂移**：prod CHECK 仍是 6 值，磁盘/代码期望 3 值；
  2. **账本摘要漂移**：`_sqlx_migrations.checksum` 是旧 6 值版本落库时算的 SHA-384，与当前磁盘文件摘要不符。
- **处置分层**（两步独立，均需生产窗口，本轮只出草稿）：
  - **A. 结构收口**：另出一条新迁移 `20261202001200`，把 prod `ck_reports_status_sc` 收紧到 3 值。**不改已应用的 020 文件字节**。
  - **B. 账本重锚**：用 `scripts/migration/rebaseline-ledger.sh` 把 020 台账摘要重算到当前磁盘文件（不重放 DDL），消除 checksum_drift 报错。
- **数据风险**：prod `bi.reports` 当前 **0 行**，收窄无存量违规数据；风险点在"未来合法新值被闸门挡住"，已在第四节前置核实。

## 一、坐实事实（prod `topems_prod` + 代码/前端勘查，2026-12-02）

| 项 | 勘查结果 |
|---|---|
| 表 / 行数 | `bi.reports`，**0 行** |
| `status` 列类型 | `text`（**非**枚举类型；`information_schema.columns` udt_name = `text`） |
| prod 现有约束 | `ck_reports_status_sc`：`status = ANY (ARRAY['draft','published','archived','pending','scheduled','cancelled'])`（**6 值**） |
| 磁盘 020 文件约束 | `CHECK (status IN ('draft','published','archived'))`（**3 值**） |
| PG 枚举 `bi.report_status` | 6 标签：draft/published/archived/pending/scheduled/cancelled（`20261027170000_bi_report_status_enum.sql` 创建，未收窄）；列实为 text，枚举仅在 `$3::bi.report_status::text` cast 时使用 |
| 后端写入路径 | `svc/analytics/src/modules/report/report.rs`：两处 INSERT 均绑 `'draft'`；UPDATE 透传前端入参（`status = COALESCE($3::bi.report_status::text, status)`），后端无自身枚举校验 |
| 前端状态入口 | `apps/web/src/components/bi/ReportBuilderPage.tsx`：状态下拉仅 `draft / published / archived`（类型断言 `'draft' | 'published' | 'archived'`，chip 配置同三值）；**无 pending/scheduled/cancelled 入口** |
| 另两列（同 020 批次） | `finance.finance_v55_reconciliation_results.match_status`（unmatched/matched/diff/manual）、`public.approvals.status`（pending/approved/rejected/cancelled）：prod 约束与磁盘**一致**，不漂移，本次不动 |
| 账本摘要 | 020 账本 checksum（hex）`bee38e18…514`；磁盘实算 SHA-384 与 `checksums.txt` 登记一致（SHA-256 `03a57bbc…dcd0f`）；两者不符即 drift 判据 |
| 020 文件历史 | `e2663f248`（初版 6 值）→ `72bd6759e`（收紧 3 值）→ `008f8a1e6`（工作区对齐）；旧 blob 仍在 git 历史可追溯 |

## 二、为什么是新迁移，而不是回改 020

- 020 已在 prod 应用成功（`success=t`，`installed_on 2026-11-30 23:00:26`）。迁移纪律：**已应用迁移不得回改字节**——回改会让重建库路径与生产账本脱节，且 sqlx 摘要比对直接阻断。
- 正确路径是前向补丁：新版本号（> 账本 max）的新迁移描述"从旧态到新态"的差异，apply-forward 只在 prod 重放这一条；重建库则按顺序跑完 020（旧 6 值语义）再被 01200 收紧到 3 值，终态一致。

## 三、处置方案

### A. 新迁移收紧 prod 约束（DDL，生产窗口执行）

版本号 `20261202001200`（段空闲，> 当前磁盘最大 `20261202001100`），文件名草稿：
`database/migrations/20261202001200_bi_reports_status_tighten.sql`

要点：
- 约束名沿用既有 `ck_reports_status_sc`（DROP IF EXISTS + ADD，幂等可重入）。
- 收窄前先断言无 3 值外存量行，有则 `RAISE EXCEPTION` 整块回滚，不半途加约束。
- 沿用 020 的 `NOT VALID` → `VALIDATE` 两段式；0 行表 VALIDATE 立即完成。
- **不加顶层 `BEGIN;/COMMIT;`**：外层 apply-forward 已是 `--single-transaction`，内层事务块会提前结束外层事务（见台账 `migration-txn-blocks` 既有违规教训）；用 `DO $$ … END $$` 块承载。
- 允许 `status IS NULL`（与 0900 修正批次口径一致；021 已把列默认值设为 `draft`，历史行可能为 NULL）。
- `bi.reports` 强制 RLS（`relrowsecurity=t, relforcerowsecurity=t`）：断言 SELECT 前先 `set_config('app.rls_system','on',true)` 开系统通道（仿 0900），避免行策略遮蔽被隔离的存量违规行。

SQL 草稿（附录五.1 为全文）：

```sql
DO $$
BEGIN
  PERFORM set_config('app.rls_system', 'on', true);
  IF to_regclass('bi.reports') IS NULL THEN
    RAISE NOTICE 'skip bi.reports: 表不存在'; RETURN;
  END IF;
  IF NOT EXISTS (SELECT 1 FROM information_schema.columns
                 WHERE table_schema='bi' AND table_name='reports' AND column_name='status') THEN
    RAISE NOTICE 'skip bi.reports.status: 列不存在'; RETURN;
  END IF;
  IF EXISTS (SELECT 1 FROM bi.reports
             WHERE status IS NOT NULL AND status NOT IN ('draft','published','archived')) THEN
    RAISE EXCEPTION 'bi.reports 存在 3 值外状态行，先确认映射再收窄';
  END IF;
  ALTER TABLE bi.reports DROP CONSTRAINT IF EXISTS ck_reports_status_sc;
  ALTER TABLE bi.reports
    ADD CONSTRAINT ck_reports_status_sc
    CHECK (status IS NULL OR status IN ('draft','published','archived')) NOT VALID;
  ALTER TABLE bi.reports VALIDATE CONSTRAINT ck_reports_status_sc;
END $$;
```

### B. 账本摘要重锚（不重放 DDL）

结构收口后，020 账本摘要仍是旧版 SHA-384，`migration-state-db` 仍会报 drift。用既有脚本重锚（脚本读 `DATABASE_URL`，非 `TOPEMS_AUDIT_DSN`；020 的 `description` 为自由文本 `status check batch e`，脚本按版本号定位磁盘文件并重锚）：

```bash
export DATABASE_URL="postgres://xingzhai@/topems_prod?host=/tmp"
# 1) 干跑核对将重锚哪些版本（默认不落库）
bash scripts/migration/rebaseline-ledger.sh --source database/migrations
# 2) 窗口内确认后执行（只 UPDATE 020 等摘要不一致行的 checksum，不 DDL、不重放）
bash scripts/migration/rebaseline-ledger.sh --source database/migrations --apply
```

- 脚本按台账 `description`（文件名）精确定位，重算 SHA-384；已一致的版本不产生语句。
- 重锚前确认：020 磁盘文件内容即期望终态（3 值），避免把错误版本摘要固化进账本。

### C. 落地后门禁复核

1. `python3 scripts/audit_migration_state.py --gate`（注入 `TOPEMS_AUDIT_DSN`）：`checksum_drift=0`、pending=0、版本号重复 0。
2. 连库复核约束定义：`pg_get_constraintdef('bi.reports'::regclass, 'ck_reports_status_sc')` 为 3 值。
3. `node scripts/ci/check-decode-contract.mjs scripts/ci/data/prod_cols.psv`：确认 bi.reports.status 解码类型无新 high。

## 四、前置核实与风险（批次拍板前必须确认）

1. **3 值口径已核前端**：`ReportBuilderPage` 状态下拉/类型/chip 均仅 draft/published/archived，无 pending/scheduled/cancelled 入口；后端 INSERT 写 draft。当前证据支持收紧到 3 值。
2. **枚举残留（不阻塞，列后续）**：PG 枚举 `bi.report_status` 仍含 6 标签。列实为 text，CHECK 才是写入闸门；枚举只在 UPDATE 的 `::bi.report_status::text` cast 处参与校验。若后续确认 pending/scheduled/cancelled 彻底废弃，可另起迁移 `ALTER TYPE ...` 收窄枚举标签（PostgreSQL 不支持直接删枚举值，通常需重建类型），**不在本批次范围**。
3. **若核实发现仍有路径写 6 值之一**：则不应收紧 prod，反向把磁盘 020 文件改回 6 值并重锚账本；需先排查定时调度/报表自动发布等非 UI 写入方（本次代码勘查仅覆盖 `svc/analytics` 与前端 bi 页面）。

### 4.1 非 UI 写入方穷尽复核（2026-12-03 补）

在初版勘查基础上，进一步穷尽定时调度、后台 worker、其他服务与迁移种子，结论：**现有代码与前端未发现写 `pending/scheduled/cancelled` 的非 UI 业务路径**。证据：

| 勘查面 | 结果 |
|---|---|
| `svc/analytics/.../report/report.rs` | 138/240 行两处 INSERT 均绑 `'draft'`；374/392 行 UPDATE `status = COALESCE($3::bi.report_status::text, status)`，后端**无白名单枚举校验**，status 透传前端入参 |
| 前端 `ReportBuilderPage.tsx` | chip 配置、类型断言、下拉 MenuItem 均仅 `draft / published / archived`，无 `pending/scheduled/cancelled` 入口 |
| `svc/analytics/.../report/scheduler.rs`（定时调度） | 只写 `analytics.report_execution_records.status` 与 `bi.report_schedules`，**不 UPDATE `bi.reports.status`** |
| 其他服务 `svc/pm`、`svc/lims` 等 report 模块 | 操作各自业务报表表（project_report 等），不引用 `bi.reports` |
| 迁移种子 `20261007140000` | 唯一非 3 值写值是测试 stub `'active'`（`ON CONFLICT DO NOTHING`，prod `bi.reports` 0 行），非业务路径 |
| 独立 cron / worker / 后台任务 | 全仓未发现直连写 `bi.reports` 的调度任务 |

- **结论**：现有证据支持把 prod `ck_reports_status_sc` 收紧到 3 值。残余不确定项仅剩"未来新增的自动化发布通道或外部直连 SQL"，由归属批次拍板时再确认；若届时发现 6 值写入路径，按本节第 3 条反转方案处理（磁盘 020 回 6 值并重锚账本）。
- 注意：UPDATE 的 `$3::bi.report_status::text` 仍会先经 PG 枚举 `bi.report_status` cast；枚举残留 6 标签（见第 2 条），收紧 CHECK 后闸门在 CHECK 层，枚举收窄另议。
4. **存量数据**：prod 0 行，无归一化需求；迁移内已加 3 值外断言兜底，万一窗口前表被写入违规值会整块回滚并报错，不会静默收窄。
5. **生产窗口**：A 步含 `ALTER TABLE`（DDL），须在变更窗口、`apply-forward --prod` 通道执行；B 步为账本 `UPDATE`，与 A 步同窗口先后完成。`applied` 条目须按 manifest 口径补 `ledger_evidence`（生产 apply-forward 成功记录：应用条数、账本行数/max/failed、复核结论）。

## 五、附录

### 5.1 新迁移 SQL 草稿全文（未落库）

```sql
-- 收紧 bi.reports.status CHECK 到前端/代码权威 3 值（draft/published/archived）
-- 背景：20261202000020 初版按 pg-enum 宽集 6 值落地 prod；72bd6759e 将磁盘文件收紧
--       为 3 值，prod 约束未跟进，形成结构 + 账本摘要两层漂移。本表 prod 0 行。
-- 口径：前端 ReportBuilderPage 状态下拉仅 draft/published/archived；后端 INSERT 写 draft。
-- 幂等：DROP CONSTRAINT IF EXISTS + ADD；表/列缺失则 NOTICE 跳过。
-- 纪律：无顶层 BEGIN/COMMIT（外层 apply-forward 单事务）；DO $$ 块承载。

DO $$
BEGIN
  -- bi.reports 强制 RLS：断言 SELECT 需系统通道，否则策略会遮蔽被隔离的违规行
  PERFORM set_config('app.rls_system', 'on', true);

  IF to_regclass('bi.reports') IS NULL THEN
    RAISE NOTICE 'skip bi.reports: 表不存在';
    RETURN;
  END IF;

  IF NOT EXISTS (
    SELECT 1 FROM information_schema.columns
    WHERE table_schema = 'bi' AND table_name = 'reports' AND column_name = 'status'
  ) THEN
    RAISE NOTICE 'skip bi.reports.status: 列不存在';
    RETURN;
  END IF;

  -- 存量违规断言：3 值外的行先 RAISE，整块回滚，不半途收窄
  IF EXISTS (
    SELECT 1 FROM bi.reports
    WHERE status IS NOT NULL
      AND status NOT IN ('draft', 'published', 'archived')
  ) THEN
    RAISE EXCEPTION 'bi.reports 存在 3 值外状态行，先确认映射再收窄';
  END IF;

  ALTER TABLE bi.reports DROP CONSTRAINT IF EXISTS ck_reports_status_sc;
  ALTER TABLE bi.reports
    ADD CONSTRAINT ck_reports_status_sc
    CHECK (status IS NULL OR status IN ('draft', 'published', 'archived')) NOT VALID;
  ALTER TABLE bi.reports VALIDATE CONSTRAINT ck_reports_status_sc;
END $$;
```

### 5.2 manifest 条目草稿（`pending_forward_patches`，落地时补 `ledger_evidence`）

```yaml
  - version: "20261202001200"
    file: "database/migrations/20261202001200_bi_reports_status_tighten.sql"
    status: to_apply
    ledger_evidence: "待应用（生产窗口经 apply-forward 落地后回填：应用条数、账本行数/max/failed、约束复核结论）"
    effect: "收紧 bi.reports.status 约束 ck_reports_status_sc 到前端/代码权威 3 值 draft/published/archived，对齐 20261202000020 磁盘终态"
    destructive_scan: "含 DROP CONSTRAINT IF EXISTS + ADD CONSTRAINT / VALIDATE；无 DELETE/TRUNCATE/DROP TABLE；收窄前断言无 3 值外存量行"
    note: "2026-12-02 方案草稿：修 020 被 72bd6759e 回改造成的结构 + checksum 漂移。落地后另跑 rebaseline-ledger.sh 重锚 020 账本摘要。PG 枚举 bi.report_status 残留 6 标签另议，不在本条范围"
```

### 5.3 关联产物同步清单（落地批次执行）

- 新迁移 SQL 入 `database/migrations/`；`database/checksums.txt` 由 `scripts/migration/validate.sh` 重算（SHA-256），勿手改。
- `database/migration_manifest.yaml` 按 5.2 登记 `pending_forward_patches`。
- 020 行**不**在 manifest 改判；其账本 checksum 由 B 步重锚消除漂移。
- 若 `prod_cols.psv` 目录快照涉及本表列类型，落地后随常规快照刷新周期一并更新。
