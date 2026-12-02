# 种子数据治理：四项遗留决策的解决方案

- 状态：**方案（部分已落地，见 §1.5 核对表）**
- 日期：2026-12-01
- 上游依据：[`seed-data-audit-2026-12-01.md`](./seed-data-audit-2026-12-01.md) 附录 F.5
- 拍板口径：一步到位、通用、规范——不做“先打补丁再返工”，每项都给出唯一终态 + 可回滚路径
- 代码基线：`main` @ `a603e4836`（本地已快进到上次抓取的 `origin/main`）

---

## 0. 范围与前置事实（已按当前代码核对）

本文覆盖审计遗留的 4 个需决策项：

| 编号 | 决策项 | 涉及层 |
|---|---|---|
| D1 | `core_dict_types.code` 唯一键模型 | schema + 种子 + Rust + API 语义 |
| D2 | Rust `seed_dict_data` 的去留 | Rust（master-data / unified-core） |
| D3 | 标准部门 `company_id` 归属 | 种子（+ 可选数据回填） |
| D4 | `hrm.initialization_status` 双播种口径 | 迁移（历史）+ 应用层 + 对账 |

**前置事实（核对时间 2026-12-01，HEAD `a603e4836`）**

1. `database/seeds/` 8 个文件已是审计整改后的版本（相对 HEAD 为未提交修改）：角色写 `public.core_roles`、字典用 `gen_random_uuid()`、demo 种子带生产守卫；种子 README、`scripts/ci/check-seed-quality.mjs`、`seed-quality-baseline.json`、`scripts/checks/seed-reconcile.sql` 均为**工作区新增（未跟踪）**，需随本批一起提交。
2. 上游提交 `732e56c8d` 把 3 条待应用的演示迁移改号到 `20261202*`（`…000032` 送货预约、`…000035` 供应商配额、`…000049` 演示库存），另 3 条仍为 `2026120104/05/06`（合同执行、采购入库、入库单），共 6 条演示迁移。清退迁移 `20261202000100_scm_purge_demo_seed_data.sql` 目前在**工作区（未跟踪、未执行）**，含生产库守卫 + 精确指纹删除。本文 D1/D2 不涉及这批演示数据。
3. `svc/unified-core/src/main.rs:311-312` 中 `seed_dict_data` 的调用**仍被注释**——启动期播种当前不执行；函数与 379 项定义仍在（`svc/master-data/src/modules/dict/seed.rs:31`）。
4. `hrm.companies` 无 `is_default` 列，仅有 `code`（`NOT NULL`）、`tenant_id`、`organization_id`（`20261120235900_hrm_schema_canonical.sql:77-102`）。
5. `hrm.initialization_status` 的 `(tenant_id, step_name)` 唯一约束已由 `20260810000003_v69_unify_organization_id.sql:142-161`（Part G，约束名 `idx_init_status_tenant_step_unique`）重建；旧迁移 `20261020000025` 第 21 行仍写“无唯一索引，无法用 ON CONFLICT”，**属注释口径过时**，按 `organization_id` 判重不会产生重复行。
6. 字典 RLS 策略为“系统通道 or `tenant_id` 精确相等”（`20261107000008_dict_tenant_isolation_strict.sql:43-52`），**nil 租户写入的字典对普通租户不可见**——这是 Rust 播种“写了但查不到”的根因。
7. 本次 `git fetch` 因 TLS 握手失败（`schannel` / `openssl` 均报错）未能刷新远端引用；已用上次抓取的 `origin/main` 做 `--ff-only` 快进（含 `732e56c8d` 演示迁移改号），`HEAD…origin/main` 计数为 `0/0`。上线前需在可联网环境再抓一次，确认没有更新的提交。
8. 工作区除种子治理外，还存在 `scripts/lib/common.sh`、`scripts/lib/db.sh`、`scripts/topems.sh` 的改动，与本方案无关，未纳入本文范围。

---

## 1. 决策总览

| 决策 | 结论（终态） | 实施状态 | 可回滚 |
|---|---|---|---|
| D1 | `core_dict_types` 唯一键 = **`(tenant_id, code)`**；全局 code 唯一取消 | schema 迁移 + 回滚脚本已就位（未提交、未执行）；**种子已改键**；Rust 写入点待改（见 §2.4） | 是（drop 索引 + 恢复约束，需无跨租户同码） |
| D2 | **单一来源 = SQL 种子**；Rust 播种改为“委派执行种子文件”，定义表仅留 legacy 测试用途 | 未实施（仅有文档注释） | 是（函数体可回退，不改数据） |
| D3 | 单公司租户**自动归属**；多公司租户保持 `NULL` + `NOTICE`，**禁止猜测** | 未实施 | 是（仅改 `company_id`） |
| D4 | **应用层 `ensure_init_status_rows` 是唯一写入口**；迁移仅作历史；加只读断言 | 未实施（决策已定，仅需补对账断言） | 无需回滚 |

### 1.5 代码核对结论（相对上一版文档的差异）

| 项 | 上一版文档的假设 | 核对后的实际代码 | 处置 |
|---|---|---|---|
| 种子文件 | 仍在 HEAD 旧版本（`iam.roles`、固定 `4444…`） | 已是整改版：`default_roles.sql` 写 `core_roles`；`default_dict_data.sql` 用 `ON CONFLICT (tenant_id, code)` + 默认租户 | 文档 §0 更正；D1 的“种子改键”从待办改为已完成 |
| D1 迁移 | 仅有草案 | `20261202000072_core_dict_types_tenant_scoped_unique.sql` + rollback 均在**工作区**（未提交、未执行） | 保留编号；补“Rust 写入点仍用 `ON CONFLICT (code)`”这一冲突项 |
| 演示迁移 | `20261201020000` 演示库存 + 无 purge | 上游 `732e56c8d` 把 3 条改号为 `20261202*`（另有 3 条仍是 `2026120104/05/06`）；purge 迁移在工作区未跟踪 | 本文不重复该议题，仅验收引用编号 |
| 字典种子幂等键 | `ON CONFLICT (code)` | 已改为 `(tenant_id, code)`（`default_dict_data.sql:37`） | 若先执行 D1 迁移再跑种子则一致；顺序见 §6 |
| Rust 播种 | 函数在 `seed.rs:21`，`ON CONFLICT (code)` | 函数在 `seed.rs:31`，写入点 `seed.rs:62` 仍是 `ON CONFLICT (code)` | **D1 必须先修此处**，否则手动 `seed_dict_replay` 在迁移后会报“无匹配唯一约束” |
| legacy 测试 | `legacy.rs:96-106` | 现为 `legacy.rs:97`（破坏性 SQL 断言）、`:85`（legacy 不进标准种子） | 行号更正；测试逻辑不变 |
| 初始化进度 | 迁移 28-50 行、应用 169-193 行 | 迁移 `:28`、应用 `setup.rs:169` 起，与文档一致 | 不变 |
| 演示清退是否已落地 | 计划新增 | 已写好 `20261202000100`（含 prod guard），但在**工作区未跟踪**，未提交/未执行 | 验收项指向该迁移，落地需随本批一起提交 |

---

## 2. D1：字典类型唯一键改为「租户内唯一」

### 2.1 现状与问题

- DDL：`core_dict_types.code VARCHAR(100) NOT NULL UNIQUE`（`database/migrations/004_dict.sql:3`）——**全局唯一**。
- 后果一：租户 B 想自建 `gender`（不同枚举项）会被租户 A 的系统字典挡住，多租户“自定义字典”在产品上不可实现。
- 后果二：系统字典只能有一套，租户隔离只剩“可见性”，没有“可定义性”。
- 后果三：`svc/master-data/src/modules/dict/handlers.rs:349-353` 创建字典类型不带 `ON CONFLICT`，跨租户撞键直接 500。
- 已有键：`core_dict_items` 的 `UNIQUE(dict_type_id, code)` 不受影响（父 ID 已天然分租户）。

### 2.2 决策

**唯一键收敛为 `UNIQUE (tenant_id, code)`**，`code` 降级为“租户内唯一 + 全局可检索”。

- 系统字典（6 类/24 项）写入**默认租户 `…0001`**，不再写 nil 租户；
- 各租户可创建同 code 的自建字典，互不阻塞；
- 可见性仍由 RLS 决定（`tenant_id` 精确相等或系统通道），**不放开跨租户读**。

### 2.3 迁移方案（已在工作区：`20261202000072_core_dict_types_tenant_scoped_unique.sql`）

```sql
BEGIN;

-- 1) 找到并删除 code 单列唯一约束（内联 UNIQUE 的默认名 core_dict_types_code_key）
DO $$
DECLARE v_conname TEXT;
BEGIN
    SELECT con.conname INTO v_conname
      FROM pg_constraint con
      JOIN pg_class rel     ON rel.oid = con.conrelid
      JOIN pg_namespace nsp ON nsp.oid = rel.relnamespace
     WHERE nsp.nspname = 'public' AND rel.relname = 'core_dict_types' AND con.contype = 'u'
       AND (SELECT array_agg(att.attname ORDER BY att.attname)
              FROM unnest(con.conkey) AS k(attnum)
              JOIN pg_attribute att ON att.attrelid = con.conrelid AND att.attnum = k.attnum
           ) = ARRAY['code']::name[]
     LIMIT 1;
    IF v_conname IS NOT NULL THEN
        EXECUTE format('ALTER TABLE public.core_dict_types DROP CONSTRAINT %I', v_conname);
    END IF;
END $$;

-- 2) 租户内唯一（幂等）
CREATE UNIQUE INDEX IF NOT EXISTS ux_core_dict_types_tenant_code
    ON public.core_dict_types (tenant_id, code);

-- 3) 保留 code 普通索引，供审计/跨租户检索
CREATE INDEX IF NOT EXISTS idx_core_dict_types_code
    ON public.core_dict_types (code);

-- 4) 断言：新索引存在、旧单列唯一约束不存在（DO 块 RAISE EXCEPTION）

COMMIT;
```

回滚：`database/rollback/20261202000072_core_dict_types_tenant_scoped_unique.rollback.sql`
（`DROP INDEX ux_core_dict_types_tenant_code` → `ADD CONSTRAINT core_dict_types_code_key UNIQUE (code)`；若已有跨租户同 code，回滚会失败，需先人工清理）。

### 2.4 必须同步的改动（含当前状态）

| 位置 | 现状 | 目标 | 状态 |
|---|---|---|---|
| `database/seeds/default_dict_data.sql:37` | `ON CONFLICT (tenant_id, code)`，租户 `…0001` | 与迁移一致 | **已完成** |
| `svc/master-data/src/modules/dict/seed.rs:62` | `ON CONFLICT (code)`，写 nil 租户 | 随 D2 委派 SQL 种子 | **未改（阻塞项）** |
| `svc/master-data/examples/seed_dict_replay.rs` | 调用同一函数 | 随 D2 自动对齐 | 未改 |
| API 语义 | 创建同名 code 全局冲突 | 同租户内冲突；跨租户允许 | 无需改代码（唯一索引决定），需回归 |
| 前端提示 | “编码已存在” | 语义变为“本租户内已存在” | 文案可选调整 |

### 2.5 数据影响

不改任何行。历史数据在旧约束下 `code` 全局唯一，新唯一索引必然可建；唯一风险是**同一租户内已有重复 code**（旧约束已阻止，故不存在）。

### 2.6 验收

1. 迁移可重复执行（第二次为 no-op，NOTICE 提示已存在）；
2. 租户 A、B 各建 `code='gender'` 均成功；A 再建同 code 失败；
3. 系统字典种子重放不产生重复；`seed-reconcile.sql` 的“字典类型/条目计数”仍 PASS；
4. 回滚脚本在无跨租户同码环境下可恢复全局唯一。

---

## 3. D2：Rust 启动期字典播种下线，改为委派 SQL 种子

### 3.1 现状（核对后）

- 调用点已注释（`svc/unified-core/src/main.rs:311-312`），当前启动不播种。
- 函数在 `svc/master-data/src/modules/dict/seed.rs:31`，379 项定义写在同文件；写入点 `:62` 仍 `ON CONFLICT (code)` 且写 nil 租户（D1 迁移后会直接失败）。
- 手动入口：`svc/master-data/examples/seed_dict_replay.rs:31`。
- 测试约束：`modules/dict/legacy.rs:97`（不得出现 `DELETE FROM public.core_dict*` / `TRUNCATE`）、`:85`（legacy 4 类不在标准种子定义中）。

### 3.2 决策

**单一来源 = `database/seeds/default_dict_data.sql`**；Rust 侧不再维护第二套字典内容。

采用**委派**而不是直接删除，理由：新库（只跑迁移、没跑种子）仍需要兜底；委派保证“兜底内容与部署种子逐字一致”。

### 3.3 方案

`seed.rs` 函数体替换为：

```rust
/// 执行 database/seeds/default_dict_data.sql（编译期内联，单一来源）
const DICT_SEED_SQL: &str = include_str!("../../../../../database/seeds/default_dict_data.sql");

pub async fn seed_dict_data(pool: &PgPool) -> Result<(), sqlx::Error> {
    // 种子文件自带 BEGIN/COMMIT、系统通道 GUC 与尾部断言；整段执行
    sqlx::raw_sql(DICT_SEED_SQL).execute(pool).await?;
    Ok(())
}
```

配套：

- 删除原 `if count > 0 { skip }` 短路（种子本身幂等，短路会让“系统字典为空但有 legacy 数据”的库永远不自愈）；
- `get_system_dict_definitions()` **保留**，仅供 `legacy.rs` 测试断言使用，加注释说明“不再参与播种”；
- 不删除 379 项定义（删除属于独立清理，风险大于收益，且会让 legacy 测试失去参照）。

### 3.4 方案对比（供复核）

| 方案 | 优点 | 缺点 | 结论 |
|---|---|---|---|
| A 委派 SQL（本文） | 单一来源、兜底与部署一致、改动小 | 编译期路径耦合（`include_str!` 路径需随目录调整） | **采纳** |
| B 直接删除函数与 379 项 | 代码最干净 | 新库无兜底；legacy 测试需重写；example 失效 | 不采纳 |
| C 维持现状（注释调用） | 零改动 | D1 迁移后 `ON CONFLICT (code)` 失效，手动/示例播种跑挂；两套口径长期并存 | 不采纳 |

### 3.5 前置校验（已核）

1. `.dockerignore` 未排除 `database/`（只排除 `.git/.gitignore/node_modules/target/dist/.env/tmp/logs/_archive`），Docker 构建可 `include_str!`；
2. 种子文件不含 psql 元命令（`\set`/`\echo`）——纯 SQL；
3. `sqlx` 为 0.9（`Cargo.toml:330`），`raw_sql` 可用。

### 3.6 验收

`cargo check -p topems-master-data` + `cargo test -p topems-master-data legacy` 通过；空库启动后字典 6 类/24 项齐全且租户为 `…0001`；重跑不产生重复。

---

## 4. D3：标准部门 `company_id` 归属规则

### 4.1 现状

- `hrm.departments.company_id` 可空；种子完全不写该列（当前 `database/seeds/standard_departments.sql` 无 `company_id`），新环境 23 个部门 `company_id IS NULL`。
- `hrm.companies` 无 `is_default` 标记，多公司租户下没有“默认公司”概念。

### 4.2 决策

**规则化归属，不做猜测：**

1. 目标租户下**恰好一家**有效公司 → 23 个部门全部归到该公司；
2. **零家或多于一家** → 保持 `NULL`，输出 `NOTICE` 说明原因，交由租户在界面指定归属；
3. 已有 `company_id` 的行**不覆盖**（尊重人工维护）。

### 4.3 种子实现（部门 INSERT 之后追加一段回填）

```sql
-- 标准部门归属公司：仅当租户下恰好一家有效公司时自动归属；否则保持 NULL 并提示
WITH one_company AS (
    SELECT c.id
      FROM hrm.companies c
     WHERE c.tenant_id = '00000000-0000-0000-0000-000000000001'
       AND c.deleted_at IS NULL
       AND (SELECT count(*) FROM hrm.companies x
             WHERE x.tenant_id = c.tenant_id AND x.deleted_at IS NULL) = 1
     LIMIT 1
)
UPDATE hrm.departments d
   SET company_id = oc.id, updated_at = NOW()
  FROM one_company oc
 WHERE d.tenant_id = '00000000-0000-0000-0000-000000000001'
   AND d.deleted_at IS NULL
   AND d.company_id IS NULL
   AND d.id::text LIKE '11111111-1111-1111-1111-111111111%';

DO $$
DECLARE v_companies INT; v_null INT;
BEGIN
    SELECT count(*) INTO v_companies FROM hrm.companies
     WHERE tenant_id = '00000000-0000-0000-0000-000000000001' AND deleted_at IS NULL;
    SELECT count(*) INTO v_null FROM hrm.departments
     WHERE tenant_id = '00000000-0000-0000-0000-000000000001'
       AND id::text LIKE '11111111-1111-1111-1111-111111111%'
       AND deleted_at IS NULL AND company_id IS NULL;

    IF v_companies = 1 AND v_null > 0 THEN
        RAISE EXCEPTION '单公司租户仍有 % 个标准部门未归属公司', v_null;
    ELSIF v_companies <> 1 THEN
        RAISE NOTICE '租户下有效公司 % 家，标准部门 company_id 保持 NULL（需人工指定归属）', v_companies;
    END IF;
END $$;
```

### 4.4 与生产基线的关系

生产基线 `hrm.departments` 23 行、`hrm.companies` 23 行（数量相同是历史数据表象，不代表同一租户）。**实施前必须先在目标库执行只读核查**：

```sql
SELECT tenant_id, count(*) FROM hrm.companies WHERE deleted_at IS NULL GROUP BY 1;
SELECT company_id, count(*) FROM hrm.departments WHERE deleted_at IS NULL GROUP BY 1;
```

- 单公司 → 回填后 `company_id` 非空率 100%；
- 多公司 → 保持现状，不在生产做批量归属。

### 4.5 验收

单公司测试库：23 部门 `company_id` 全部等于该公司；多公司库：仍为 NULL 且日志有 NOTICE；重跑种子不覆盖人工设置。

---

## 5. D4：`initialization_status` 播种单一入口

### 5.1 现状（核对后）

| 来源 | 行为 | 判重键 |
|---|---|---|
| 迁移 `20261020000025_hrm_seed_default_org_init_status.sql:28` | 只给默认租户插 5 行 | `organization_id`（口径过时） |
| 应用 `svc/hrm/src/modules/setup.rs:169` `ensure_init_status_rows` | 读/写路径按需补种当前租户 5 行 | `(tenant_id, step_name)`（正确） |

关键事实：`(tenant_id, step_name)` 唯一约束已存在，旧迁移**不会**产生重复行；问题仅是“两处都在播、注释口径互相矛盾”（审计 P2-7）。

### 5.2 决策

**应用层 `ensure_init_status_rows` 是唯一写入口。**

- 新租户：由应用在首次读写时自愈（迁移无法预知租户）；
- 默认租户：迁移历史数据保留，**不再新增“再播一次”的迁移**；
- 不删除任何行、不改唯一约束、不改 `setup.rs` 逻辑。

### 5.3 为什么不选“再写一个迁移统一播种”

1. 迁移只能覆盖已知租户，新租户仍要靠应用自愈——会重新变成两个来源；
2. 追加迁移对已应用库无意义（数据已存在），只会增加 checksum 面；
3. `initialization_status` 是**运行时进度表**，语义上属于应用状态，不属于 schema 基线数据。

### 5.4 配套（只读断言，进对账脚本）

```sql
-- 默认租户必须正好 5 条进度行，且 step_name 在已知集合内
SELECT count(*) AS rows,
       count(*) FILTER (WHERE step_name NOT IN
           ('company_info','departments','positions','admin_user','completion')) AS unknown_steps
  FROM hrm.initialization_status
 WHERE tenant_id = '00000000-0000-0000-0000-000000000001';
```

判定：`rows = 5 AND unknown_steps = 0` 为 PASS。

### 5.5 验收

新租户首次进入向导后 5 行自动出现；重复调用不产生重复；默认租户行数与 step 集合符合断言。

---

## 6. 实施顺序与剩余工作

| 步骤 | 内容 | 文件 | 状态 | 风险 |
|---|---|---|---|---|
| 0 | 重放审计附录 F 整改（角色/字典/演示种子/部署脚本/门禁） | `database/seeds/*`、`scripts/*` | **已完成**（工作区） | 低 |
| 1 | D1 迁移 + 回滚（编号 `20261202000072`）+ 种子改键 | 迁移/回滚各 1；种子已改 | 迁移已就位，**待提交/待执行** | 低（只放宽约束） |
| 2 | D1 同步：`seed.rs:62` 写入点改键（随 D2 一起做） | `svc/master-data/.../seed.rs` | **未做** | 中（需 `cargo check`） |
| 3 | D2 委派改造 | `seed.rs`、`legacy.rs` 注释 | 未做 | 中（需 `cargo check`） |
| 4 | D3 部门归属回填 | `standard_departments.sql` | 未做 | 低（有 NOTICE 兜底） |
| 5 | D4 对账断言 + 文档口径 | `scripts/checks/seed-reconcile.sql`、README | 未做 | 无 |
| 6 | 全量验证 | 见 §7 | 未做 | 需测试库 |

**执行顺序约束**：D1 迁移必须先于“D2 委派 + 种子重放”执行；`seed.rs:62` 未改键前，禁止手动执行 `seed_dict_replay`（迁移后必然报 `no unique or exclusion constraint matching the ON CONFLICT specification`）。

合计约 1.5 人日（含测试库演练）。

---

## 7. 统一验收清单

**静态（本地可跑）**

- [ ] `node scripts/ci/check-seed-quality.mjs` → 0 error；
- [ ] 新增/改动 SQL 经 `pglast` 解析通过；
- [ ] `bash -n scripts/deploy-prod.sh`；`lefthook.yml`/`ci.yml` YAML 解析通过；
- [ ] `cargo check -p topems-master-data`；`cargo test -p topems-master-data legacy`；
- [ ] 字典相关 `ON CONFLICT (code)` 检索：仅剩 `svc/master-data/src/modules/dict/seed.rs:62`（系统字典类型 UPSERT）；`database/migrations/retired/20261107000031_supplier_category_dict_and_backfill.sql:106` 在 `retired/` 下不参与执行，不算遗留。其余 `ON CONFLICT (code)` 属于权限/资产分类/`pm.projects` 等自有唯一键，与本决策无关，不要误改。

**测试库（必须实测）**

- [ ] 空库：迁移到最新 → 5 个基线 seed → 断言全 PASS；
- [ ] D1：跨租户同 code 可建、同租户重复被拒；种子重放 no-op；
- [ ] D2：清空 `core_dict_types` 后启动 → 6 类/24 项自动补齐，租户 `…0001`；
- [ ] D3：单公司库 23/23 归属；多公司库保持 NULL + NOTICE；
- [ ] D4：新租户首次进入生成 5 行；`seed-reconcile.sql` 断言 PASS；
- [ ] 回滚：D1 回滚脚本在无跨租户同码时可恢复全局唯一；
- [ ] 演示清退：`20261202000100` 在测试库执行输出 NOTICE，非生产库按 guard 跳过。

**生产灰度**

- [ ] `20261202000072` 在灰度库执行，`pg_indexes` 中出现 `ux_core_dict_types_tenant_code`；
- [ ] 应用侧字典创建/查询回归（含多租户新建 `gender`）；
- [ ] 观察 24h 无 `duplicate key value violates unique constraint`（旧约束名）告警。

---

## 8. 风险与不变项

**风险**

| 风险 | 缓解 |
|---|---|
| `seed.rs:62` 未改键即执行 D1 迁移，手动播种/示例会报唯一约束不匹配 | §6 顺序约束 + 验收清单最后一项静态检索 |
| 仍有代码按“字典 code 全局唯一”假设写 `ON CONFLICT (code)` | 已检索确认只剩 `dict/seed.rs:62`；D2 一并消除。注意 `retired/` 目录与权限/资产分类的 `ON CONFLICT (code)` 属其它表，勿误改 |
| `include_str!` 路径在重构目录时失效 | 编译期即报错，CI 必拦；文档记录路径约定 |
| 生产存在多公司租户，D3 回填不生效 | 设计上不猜测，NOTICE 明确；由租户在界面指定 |
| D1 回滚受“跨租户同码”限制 | 回滚脚本显式注释前置条件；灰度期先不放开跨租户建同名 code |

**不变项（本次明确不动）**

- 不放宽字典 RLS（仍为租户精确相等 + 系统通道）；
- 不删除 legacy 4 类字典（`department_type`/`education`/`marital_status`/`position_level`）；
- 不改 `hrm.initialization_status` 的唯一约束与历史行；
- 不改已应用的 `004_dict.sql`、`20261020000025`、`20261202000*` 等迁移（避免 checksum 失效）。

---

## 9. 附录：涉及文件与关键行号（核对后）

| 用途 | 位置 |
|---|---|
| 字典 DDL（code 全局 UNIQUE） | `database/migrations/004_dict.sql:1-27` |
| 字典 RLS 策略 | `database/migrations/20261107000008_dict_tenant_isolation_strict.sql:43-52` |
| 应用创建字典类型（无 ON CONFLICT） | `svc/master-data/src/modules/dict/handlers.rs:349-355` |
| Rust 字典播种函数 | `svc/master-data/src/modules/dict/seed.rs:31` |
| Rust 写入点（仍 `ON CONFLICT (code)`） | `svc/master-data/src/modules/dict/seed.rs:62` |
| 播种调用（已注释） | `svc/unified-core/src/main.rs:311-312` |
| legacy 测试约束 | `svc/master-data/src/modules/dict/legacy.rs:85,97` |
| 手动重放 example | `svc/master-data/examples/seed_dict_replay.rs:31` |
| 公司表结构 | `database/migrations/20261120235900_hrm_schema_canonical.sql:77-102` |
| 部门表结构 | `database/migrations/20261120235900_hrm_schema_canonical.sql:161-179`（`company_id` 在 177 行，可空） |
| 初始化进度唯一约束 | `database/migrations/20260810000003_v69_unify_organization_id.sql:142-161`（Part G，`idx_init_status_tenant_step_unique`） |
| 初始化进度旧播种迁移 | `database/migrations/20261020000025_hrm_seed_default_org_init_status.sql:28` |
| 应用层进度自愈 | `svc/hrm/src/modules/setup.rs:169` |
| D1 迁移 / 回滚 | `database/migrations/20261202000072_core_dict_types_tenant_scoped_unique.sql`、`database/rollback/20261202000072_core_dict_types_tenant_scoped_unique.rollback.sql` |
| 演示清退（工作区，未跟踪） | `database/migrations/20261202000100_scm_purge_demo_seed_data.sql` |
| 种子门禁 | `scripts/ci/check-seed-quality.mjs`、`scripts/ci/seed-quality-baseline.json` |
| 只读对账 | `scripts/checks/seed-reconcile.sql` |
| sqlx 版本（raw_sql 可用） | `Cargo.toml:330` |
