# ERP 死表 DROP 与 3 组 status 值集 · 施工单（2026-12-07）

给 xingzhai：本单是 air 侧能做的全部取证与定稿，迁移文件仍由你生成。两件事互不阻塞，可拆两个迁移，也可并一条。

口径前提：迁移只由 xingzhai 生成、air 只应用；生产只读；`iam` 禁动区。

## 一、`erp.core_erp_materials` DROP（证据齐全，可直接生成）

### 证据（2026-12-07，生产库只读 + 全仓代码扫描）

| 项 | 实测 |
| --- | --- |
| 存在性 | `to_regclass('erp.core_erp_materials')` 存在（dev 与 prod 都在） |
| 行数 | prod 0 行；dev 0 行 |
| 列 | 仅 2 列：`id uuid not null default gen_random_uuid()`、`deleted_at timestamptz` |
| 入向外键 | 0（`pg_constraint` 里无任何表以它为被引用端） |
| 视图/物化视图依赖 | 0 |
| `pg_proc` 引用 | 0 |
| 运行时代码引用 | 1 处，且是注释：`svc/erp/src/modules/search.rs`（块 D 注释已改指权威表 `erp.materials`） |
| 权威表 | `erp.materials`（`material.rs`、`inventory.rs`、`searchable_projection.rs`、`search.rs`，MES 成本、search 服务、portal GraphQL 都在读它，prod 5 行） |
| 来历 | `database/migrations/20260725000000_business_base_tables.sql:3072` 只建了 `id`，此后再无列扩展 |
| RLS | 表上仅一条 `erp_allow_all_core_erp_materials`（ALL `USING(true)`），随表删除，无其它对象依赖 |

### 迁移文件

建议版本号 `20261207200000`（账本与磁盘 max 均为 `20261207190000`；生成时若又被推进，以账本 max+1 为准）：

> **2026-12-08 改号（已执行）**：账本 max 推进到 `20261208060000` 后，原 `20261207200000` 成 R2 版本插队（`< 账本 max`，apply-forward 正常模式永不扫描），插队巡检 05:15:43 报 RED。现以 `20261208070000` 为准，文件与 checksums 已同步改名、SQL 内容一字未改，并已按窗口应用落账（账本 1099 行 / max `20261208070000`）。下文所有 `20261207200000` 引用请按 `20261208070000` 理解。

`database/migrations/20261208070000_drop_erp_core_erp_materials.sql`

```sql
-- erp 空壳表下线（ERP-CORE-ERP-MATERIALS-DROP）
-- 背景：erp.core_erp_materials 是 20260725000000 批量建表时的骨架表，只建了 id，后续从未扩列；
--       权威物料表是 erp.materials，代码侧只剩一处注释（已改指 erp.materials）。
-- 实测（2026-12-07，生产只读）：0 行、仅 id+deleted_at 两列、无入向外键、无视图依赖、无 pg_proc 引用；
--       本地 dev 同为 0 行。删除会连带删掉 RLS 策略 erp_allow_all_core_erp_materials。
-- 幂等：IF EXISTS，可重复执行。

-- destructive-gate: allow
-- destructive-kind: DROP TABLE
-- destructive-reason: 删除 erp 骨架空壳表 core_erp_materials（生产与本地均 0 行、仅 id+deleted_at、无入向外键、代码零引用，权威表为 erp.materials）
-- destructive-owner: erp
-- destructive-ticket: ERP-CORE-ERP-MATERIALS-DROP
-- destructive-expires: 2027-05-31
-- destructive-rows-at-review: 0
-- destructive-backup: 0 行无数据可备；DDL 可回滚，见下方回滚段
DROP TABLE IF EXISTS erp.core_erp_materials;
```

标记键名与 `20261207190000_drop_legacy_erp_repair_tables.sql` 完全一致（`check-destructive-sql.mjs` 按这 8 个键判）。**不要**在 reason/注释里写「生产不存在」——生产是存在且 0 行，写错会在审阅时被当成事实前提。

### 同一个 PR 必须连带更新的派生件（否则 main 立刻红）

1. `database/migration_manifest.yaml`：新增该版本条目，`effect` 与 `destructive_scan` 人工补齐（`regen-assets --write manifest` 只补登记骨架，这两字段要人填）。
2. `database/checksums.txt`：`bash scripts/ci/regen-assets.sh --write checksums`。
3. **`database/rls_policy_expected.json`**：`core_erp_materials` 及其策略在里面（快照第 2633 / 2638 行），表删掉后快照就过期，`migration-drill-anchor` 会红。按 §8.95 的教训，**先补 manifest 登记、再重放生成快照**：
   ```bash
   MIGRATION_DRILL_WRITE_POLICY_SNAPSHOT=1 bash scripts/dev/run-migration-drill.sh anchor
   ```
   期望变化：表数 −1、策略数 −1（现快照 911 表 / 977 策略 → 910 / 976，以跑完的实际数为准）。
4. 收尾自查：`bash scripts/ci/regen-derived.sh`、`node scripts/ci/check-destructive-sql.mjs`、`python3 scripts/ci/check-migration-immutability.py`、`python3 scripts/ci/check-migration-order.py`。

### 验收（apply 后，dev 与 prod 各跑一次）

```sql
select to_regclass('erp.core_erp_materials') is null as dropped;   -- 期望 t
select version, success from _sqlx_migrations where version = 20261207200000;  -- 期望 success=t
select count(*) from pg_policy where polrelid::regclass::text = 'erp.core_erp_materials'; -- 期望 0（表没了，策略一并消失）
```

### 回滚

0 行表，无数据可恢复；重建结构即可（与删除前形状一致）：

```sql
CREATE TABLE IF NOT EXISTS erp.core_erp_materials (
  id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
  deleted_at timestamptz
);
-- RLS 策略同步恢复：CREATE POLICY erp_allow_all_core_erp_materials ON erp.core_erp_materials FOR ALL USING (true);
```

## 二、3 组 `status` 值集 → status-check 迁移（阻塞在业务，不在迁移生成）

20 列死列裁决的结论是「0 列可删」，真正要动的只有下面 3 列 + 3 列补实现/补展示（后者不动 schema）。这 3 列都是**写入口参数化、前端无下拉、值集推不出完整集合**：

| 列 | 表行数 | 写点（含行号） | 已知字面量 | 缺什么 |
| --- | --- | --- | --- | --- |
| `lims.qa_lims_analytes.status` | 0 | `analyte.rs:321` `COALESCE($9,'active')`（insert 默认）、`analyte.rs:391` `COALESCE($8,status)`（update 参数） | `'active'` | 全量集合 |
| `lims.qa_lab_instruments.status` | 0 | `instrument.rs:412` `status = COALESCE($5,status)` | 无 | 全量集合 |
| `plugin_finance.accounting_subjects.status` | 0 | `accounting_subjects.rs:424` `status = $7`（UPDATE 参数） | 无 | 全量集合 |

注：早前报告把 `qa_lims_analytes.status` 记成「写点全字面量、值集可直接推」是错的——insert 只给默认值 `'active'`，update 走参数，前端 `AnalytePage.tsx` 只以 `Tag` 展示（`:215` 判 `'active'` 上色）、表单是文本框。已按实测改档并入「业务给集合」。

拿到值集后迁移形态（0 行表，可直接挂约束，无需 NOT VALID 渐进）：

```sql
-- 幂等：约束已存在则跳过；值集替换为业务给的全集
DO $$
BEGIN
  IF NOT EXISTS (
    SELECT 1 FROM pg_constraint
    WHERE conname = 'ck_qa_lims_analytes_status_values'
      AND conrelid = 'lims.qa_lims_analytes'::regclass
  ) THEN
    ALTER TABLE lims.qa_lims_analytes
      ADD CONSTRAINT ck_qa_lims_analytes_status_values
      CHECK (status IS NULL OR status IN ('active' /*, ... 业务全集 */));
  END IF;
END $$;
```

三张表各一条，命名沿用 `ck_<table>_<column>_values`。若业务最终确认这三列本就不该存在（或整表归档），那把结论回传，改为「删列/归档」的另一条迁移，不要留半截。

## 三、判据复跑（清单里若还有别的表，先跑这个再定）

外发的「六张」清单没进仓库，无法逐名对账。若你手上有那份名单，逐表跑下面两条即可判定；若名单已丢，就按现库全扫——当前 56 张 erp 表里只有 `core_erp_materials` 全项为 0。

DB 侧四项（任一非零即淘汰）：

```sql
WITH cols AS (
  SELECT table_name, count(*) ncol
  FROM information_schema.columns WHERE table_schema = 'erp' GROUP BY 1
)
SELECT c.relname                                  AS tbl,
       (SELECT ncol FROM cols WHERE table_name = c.relname) AS ncol,
       (SELECT count(*) FROM pg_constraint k
         WHERE k.confrelid = c.oid AND k.contype = 'f')      AS inbound_fk,
       (SELECT count(*) FROM pg_depend d
          JOIN pg_rewrite r ON r.oid = d.objid
          JOIN pg_class v   ON v.oid = r.ev_class
         WHERE d.refobjid = c.oid AND v.relkind IN ('v','m')) AS view_dep,
       (SELECT count(*) FROM pg_proc p
         WHERE p.prosrc ~ ('erp\.' || c.relname || '\M'))     AS proc_ref
FROM pg_class c JOIN pg_namespace n ON n.oid = c.relnamespace
WHERE n.nspname = 'erp' AND c.relkind = 'r'
ORDER BY inbound_fk, view_dep, ncol, tbl;
```

行数（`reltuples` 在生产大量是 `-1` = 从未 analyze，不能当行数用，必须真 count）：

```sql
select string_agg(format('select %L as t, count(*) from erp.%I', c.relname, c.relname), ' union all ')
from pg_class c join pg_namespace n on n.oid = c.relnamespace
where n.nspname = 'erp' and c.relkind = 'r';
-- 把输出当 SQL 再执行一次
```

代码侧第五项：

```bash
for t in <候选表名...>; do
  echo -n "$t: "; grep -rIl --include=*.rs --include=*.ts --include=*.tsx --include=*.sql \
    -e "$t" svc lib apps packages | wc -l
done
```

五项全 0 才进 DROP 候选；只要有一处读写引用，就先改代码再谈删表。

## 四、生产窗口注意（本轮 apply 不是空跑）

- 生产 `_sqlx_migrations` 当前 1066 条、max `20261205020000`；磁盘上比它新的迁移 26 条，本轮窗口要推 26 条（含 `20261207190000`）。
- `20261207190000_drop_legacy_erp_repair_tables` 的注释写着「生产从未存在、生产幂等 no-op」——**实测不成立**：prod 的 `erp.repair_steps` / `erp.repair_workflows` 都在（owner `air`，手工建的 B7 表，各 0 行，注释「主数据质量修复工作流（B7 落表…）」）。这条迁移在生产会真删两张空表：数据零风险，但确属结构变更 (D 级)，执行前心里有数。
- 该迁移已进本地账本，按不可变原则不再改注释；口径更正已记在 §8.96。
