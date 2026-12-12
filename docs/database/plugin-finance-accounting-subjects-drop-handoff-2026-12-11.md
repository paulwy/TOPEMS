# `plugin_finance.accounting_subjects` 整表下线 + `finance.accounting_subjects.status` 值集（2026-12-11）

给 xingzhai。两件事可以并一个 PR，也可以拆两个迁移；第一件是纯结构下线，第二件只差业务一句确认。

口径前提：迁移只由 xingzhai 生成、air 只应用；生产只读；`iam` 禁动区。

> **仓库侧状态（2026-12-12，两件事都已拆成独立 PR）**：
> - 第一部分（整表 + 空 schema 下线）迁移 `20261212051240_drop_plugin_finance_accounting_subjects.sql` 及下文 8 处同改，已评审合入 main（PR #1522，merge `ab9c8acc1`）。合并后才落地的两处评审修复（manifest 数字 `926/992→926/995`、`rls-app-exemption.sql` 删 10 条死策略）走 **PR #1530**。本地 dev 已应用并验收（`to_regclass` 为 NULL、`pg_namespace` 无 `plugin_finance`）。
> - 第二部分（`status` 值集）已按"一步到位"授权落成独立迁移 `20261212055622_finance_accounting_subjects_status_check.sql`（值集 `active|disabled`，块内幂等），走 **PR #1532**；先前挂在 #1522 分支上的 #1526 因 base 删除已关闭，内容由 #1532 取代。
> - 两条迁移在生产上**都还没 apply**，按本文件走 apply-forward 窗口；apply 后回填台账 `installed_on` 与 sha384。
> - **`bootstrap_schemas.sql` 里的 `plugin_finance` 创建行暂时保留**（原先"同批删掉"的做法已回退）：CI 建库路径会剥掉基线 dump 的 `CREATE SCHEMA` 行，锚点 `20261117235500` 的基线仍含 `plugin_finance.accounting_subjects`，提前删行会让「baseline + forward」在灌快照时直接报 `schema "plugin_finance" does not exist`（main 的 `Gate · DB integration tests` 就是这样红的；本地 drill 恢复快照不剥 `CREATE SCHEMA`，看不出来）。删行时点是本迁移生产 apply、锚点快照前移过它之后，门禁 `bootstrap-schema-coverage` 会给出可删信号。

---

## 一、`plugin_finance.accounting_subjects`：影子副本，整表 DROP

### 为什么是「整表」而不是「给这列定值集」

20 列死列清单里点的是 `plugin_finance.accounting_subjects.status`，指错了对象。这张表是 `finance.accounting_subjects` 的历史影子副本：

| 项 | 实测（2026-12-11） |
| --- | --- |
| 存在性 | dev、prod 都在 |
| 行数 | dev 0 / prod 0 |
| 列 | 14 列，与 `finance.accounting_subjects` 同构（`id / organization_id / code / name / category / level / parent_code / description / is_cash_flow / status / created_at / updated_at / deleted_at / tenant_id`） |
| 运行时写入/读取 | **0**：`svc/finance/src/modules/accounting_subjects.rs:143` 的 `const TABLE = "finance.accounting_subjects"`，全仓 `plugin_finance.` 只出现在注释和 `lib/shared-boundary` 的示例字符串里 |
| 入向外键 | 0 |
| 视图 / 物化视图依赖 | 0 |
| `pg_proc` 引用 | 0 |
| RLS 策略 | 1 条 `rls_tenant_isolation`（fail-open + 系统通道表达式），随表删除 |
| 表 owner | `air`（dev 与 prod 都是），**不是** `topems_owner` |

`plugin_finance` schema 现在只剩这一张表；另外 6 张（`difference_adjustments` 等）在 11-30 那轮已归档。`20261202000023` 的头注释明确写过它为什么留着：

> 唯一有内容的 `plugin_finance` 与 `finance.accounting_subjects` 同构、0 行，但 `lib/shared-boundary/tests/basic.rs` 仍拿它做跨 schema 边界测试，本迁移不碰它（删它要先改测试，另开）。

现在就是「另开」这一步。

### 前置：本地属主漂移

本地迁移角色是 `topems_owner`，而表 owner 是 `air`，直接 DROP 会报 `must be owner of table`（和 `20261207190000` 处理 repair 两表时同一个坑）。生产由 xingzhai 以 superuser 执行，不受影响。

本地 apply 前先由 air 执行一次（不入迁移）：

```sql
ALTER TABLE plugin_finance.accounting_subjects OWNER TO topems_owner;
```

### 迁移文件

版本号用 `bash scripts/migration/new.sh drop-plugin-finance-accounting-subjects` 分配，不要手排（磁盘 max 已是 `20261210170000`）。

```sql
-- plugin_finance.accounting_subjects 影子副本下线（PLUGIN-FINANCE-ACCOUNTING-SUBJECTS-DROP）
-- 背景：该表是 finance.accounting_subjects 的历史影子副本（14 列同构），运行时 TABLE 常量指向
--       finance.accounting_subjects；plugin_finance.* 在代码里只剩注释与 shared-boundary 示例字符串。
-- 实测（2026-12-11）：dev / prod 均 0 行，无入向外键、无视图依赖、无 pg_proc 引用；
--       表上仅一条 rls_tenant_isolation 策略，随表删除。plugin_finance schema 删后为空。
-- 同 PR 已改：lib/shared-boundary 的示例改用活表，scripts/db/rls-app-grants.sql 移除 plugin_finance 段。
-- 幂等：IF EXISTS，可重复执行。

-- destructive-gate: allow
-- destructive-kind: DROP TABLE
-- destructive-reason: 删除 finance.accounting_subjects 的影子副本 plugin_finance.accounting_subjects（两库 0 行、14 列同构、无入向外键/视图/函数依赖，运行时零引用）
-- destructive-owner: finance
-- destructive-ticket: PLUGIN-FINANCE-ACCOUNTING-SUBJECTS-DROP
-- destructive-expires: 2027-05-31
-- destructive-rows-at-review: 0
-- destructive-backup: 0 行无数据可备；DDL 见施工单回滚段

DROP TABLE IF EXISTS plugin_finance.accounting_subjects;

-- schema 删后为空，一并下线（不带 CASCADE：万一还有对象会报错而不是被连带删掉）
DROP SCHEMA IF EXISTS plugin_finance;
```

`DROP SCHEMA` 是可选一步：19 个空 `plugin_*` schema 在 `20261202000023` 里已经这么处理过，留着空 schema 只会让下一轮「插件 schema 残留」再报一次。若你倾向保守，只删表、保留空 schema 也可以，但要在 PR 里写明理由。

### 同一个 PR 必须改的代码（不改就会红或留误导）

1. `lib/shared-boundary/src/lib.rs:19` 与 `lib/shared-boundary/tests/basic.rs:39,44`：示例 SQL 从 `plugin_finance.accounting_subjects` 换成仍在用的跨 schema 表（例如 `plugin_finance.reconciliation_snapshots` 已不存在，改用 `unified_core.documents` 或 `public.users` 这类现存的），断言字符串同步改。这是 `20261202000023` 留它的唯一原因。
2. `scripts/db/rls-app-grants.sql:6-14`：整段 `plugin_finance.*`（7 张表）删掉。**这个脚本现在就是坏的**——除 `accounting_subjects` 外那 6 张早已不存在，单条 `GRANT` 里只要有一个 relation 缺失就整体报错。它只在容器重建时手工用，没人跑到，所以一直没暴露；借这次一并修干净。
3. `database/migration_manifest.yaml`：新增条目，`effect` / `destructive_scan` 人工填。
4. `database/checksums.txt`：`bash scripts/ci/regen-assets.sh --write checksums`。
5. `database/rls_policy_expected.json`：现 926 表 / 992 策略，删表后期望 **925 / 991**。顺序仍然是「先登记 manifest、再重放生成」：
   ```bash
   MIGRATION_DRILL_WRITE_POLICY_SNAPSHOT=1 bash scripts/dev/run-migration-drill.sh anchor
   ```
6. 状态派生资产（这列在 catalog 和 registry 里都有条目，不重生会在 `status-catalog` / `status-enum` 被拦）：
   ```bash
   node scripts/ci/dump-status-checks.mjs
   node scripts/gen-status-registry.mjs --write
   ```
7. `database/table_archive_register.yaml`：`plugin_finance.accounting_subjects` 那条现在写的是 `side: prod` / `dev_presence: absent` / `status: archived` / `prod_action: none`。而 dev 库（`topems`）实测这张表**在**、0 行——登记件的「仅 prod 存在」口径与该表现状已经不一致。本轮既然物理 DROP，把这条一起对齐：`dev_presence` 按实测改成存在（或在下线后改成「已下线」），`prod_action` 指向本次票据，别留一条与实况相反的登记。
8. `database/scripts/bootstrap_schemas.sql:49`：仍在 `CREATE SCHEMA IF NOT EXISTS plugin_finance AUTHORIZATION topems_owner`。schema 一并删的话，新建环境 provisioning 会先建出这个空 schema、再被这条迁移删掉，等于每建一次库就多一次「建了又删」；同 PR 去掉这一行，或在 PR 里写明保留它的理由。

### 验收（dev 与 prod 各跑一次）

```sql
select to_regclass('plugin_finance.accounting_subjects') is null as table_dropped;  -- 期望 t
select count(*) from pg_namespace where nspname = 'plugin_finance';                 -- 期望 0（若一并删 schema）
select count(*) from pg_policy where polrelid::regclass::text like 'plugin_finance.%'; -- 期望 0
```

### 回滚（0 行表，重建结构即可）

```sql
CREATE SCHEMA IF NOT EXISTS plugin_finance;

CREATE TABLE IF NOT EXISTS plugin_finance.accounting_subjects (
  id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
  organization_id uuid NOT NULL DEFAULT gen_random_uuid(),
  code varchar(50) NOT NULL,
  name varchar(200) NOT NULL,
  category varchar(100),
  level integer NOT NULL DEFAULT 1,
  parent_code varchar(50),
  description text,
  is_cash_flow boolean NOT NULL DEFAULT false,
  status varchar(20) NOT NULL DEFAULT 'active',
  created_at timestamptz NOT NULL DEFAULT now(),
  updated_at timestamptz NOT NULL DEFAULT now(),
  deleted_at timestamptz,
  tenant_id uuid
);
CREATE INDEX IF NOT EXISTS idx_accounting_subjects_code   ON plugin_finance.accounting_subjects (code);
CREATE INDEX IF NOT EXISTS idx_accounting_subjects_tenant ON plugin_finance.accounting_subjects (tenant_id);
CREATE INDEX IF NOT EXISTS idx_accounting_subjects_org    ON plugin_finance.accounting_subjects (organization_id);
CREATE INDEX IF NOT EXISTS idx_accounting_subjects_parent ON plugin_finance.accounting_subjects (parent_code);

ALTER TABLE plugin_finance.accounting_subjects ENABLE ROW LEVEL SECURITY;
CREATE POLICY rls_tenant_isolation ON plugin_finance.accounting_subjects FOR ALL
  USING ((COALESCE(current_setting('app.rls_system', true), 'off') = 'on')
         OR (tenant_id = (NULLIF(current_setting('app.tenant_id', true), ''))::uuid))
  WITH CHECK ((COALESCE(current_setting('app.rls_system', true), 'off') = 'on')
         OR (tenant_id = (NULLIF(current_setting('app.tenant_id', true), ''))::uuid));
```

---

## 二、`finance.accounting_subjects.status`：值集可推，不是「等业务从零拟」

这是 20 列里最后一列没有约束的。原报告判 `code_ready_param`（写点是 `$7`），但值集不是推不出，而是**唯一写入口本身就是枚举**：

| 信号 | 实测 |
| --- | --- |
| 前端表单 | `apps/web/src/schemas/finance/accountingSubject.ts:102` `type: 'select'` + 静态 `options`：`active` / `disabled`，`defaultValue: 'active'` |
| 前端列表徽章 | 同文件 `statusBadge.colorMap/labelMap` 只认 `active` / `disabled` |
| 前端筛选 | 同文件 `filters` 的 status 只有 `all` / `active` / `disabled` |
| 后端创建 | `svc/finance/src/modules/accounting_subjects.rs:305` `req.status.unwrap_or_else(\|\| "active")` |
| 后端更新 | `:413` `req.status.unwrap_or(existing.status)`，`:417` `status = $7` 透传 |
| DDL | `status varchar(20) NOT NULL DEFAULT 'active'`（`20260826000000_restore_legacy_accounting_subjects.sql:25`） |
| 历史借用集 | `20261202000007` 挂过 21 值、`20261202000009` 已撤回——撤回是对的，那是从别的列借来的 |

候选集：`{'active', 'disabled'}`。表 0 行，可直接挂约束：

```sql
-- finance.accounting_subjects.status 值集（唯一写入口是前端静态 select 两值）
DO $$
BEGIN
  IF NOT EXISTS (
    SELECT 1 FROM pg_constraint
    WHERE conname = 'ck_accounting_subjects_status_values'
      AND conrelid = 'finance.accounting_subjects'::regclass
  ) THEN
    ALTER TABLE finance.accounting_subjects
      ADD CONSTRAINT ck_accounting_subjects_status_values
      CHECK (status IN ('active', 'disabled'));
  END IF;
END $$;
```

0 行表 `ADD CONSTRAINT` 会直接 VALIDATE，不需要 `NOT VALID` 两步。

**唯一需要业务点头的一句**：除前端表单外，有没有导入脚本 / 历史数据会写第三个值（如 `inactive`）。`svc/finance/src/modules/accounting_subjects.rs` 单测里出现过 `"inactive"`，但那是 JSON 反序列化用例、不落库，不构成证据。业务回「没有」，这条就可以生成；回「有」，把全集给我重写一行 `CHECK`。

---

## 三、判据复跑

结构侧沿用 §8.96 的五项判据（运行时零引用 / 0 行 / 无入向外键 / 无视图依赖 / 无 `pg_proc` 引用）。`plugin_finance.accounting_subjects` 五项全 0，只是此前被「测试拿它当示例」这一条挡着，不是数据或依赖挡着。

`status-dead-columns` 这条门禁固定读 `topems_prod`。2026-12-11 晚在跑的 prod 上复测：`20261208380000` 已应用、`lims.qa_lab_instruments` 的 `ck_qa_lab_instruments_status_sc` 为 `convalidated = t`，`python3 scripts/gen-status-dead-column-report.py --check` → `PASS 20 列判定未漂移`。早期记的「按 prod 口径必红」是连到了另一台实例得出的，与本施工单无关，也不需要为它等窗口或改基线。
