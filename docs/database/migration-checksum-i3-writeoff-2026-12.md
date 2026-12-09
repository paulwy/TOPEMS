# I3 checksum 漂移到期核销 Runbook（2026-12）

> 适用对象：`scripts/ci/migration-checksum-drift-allow.json` 中 2026-12-09 登记的 11 条 I3 漂移，`expires=2026-12-31`。
> 性质：**生产账本写操作的执行手册**。本文只做方案与只读核验；任何 `--apply` / `UPDATE _sqlx_migrations` 必须由 owner 在发布窗口执行，Agent 不代执行生产写。
> 最近一次只读核验：2026-12-09 早间，生产 `topems_prod` 账本 1147 行、`max=20261209200000`，仅 `SELECT`。窗口当天必须重新导出（此后 `20261209210000` 等迁移可能已应用），不要复用旧快照。

---

## 1. 结论（先拍板）

这 11 条都是**「生产按原始字节成功应用、之后文件被等价改写」**，不是漏执行、也不是对象结构缺失。逐组只读核验后，推荐：

> **在生产维护窗口，用受控重锚工具把这 11 条的 `_sqlx_migrations.checksum` 对齐到当前磁盘 SHA-384（先备份、审计留痕、单事务），随后删除 I3 登记、补 manifest 证据并合入核销 PR。**

不推荐回退磁盘字节：

- `20261208490000~530000` 的幂等化（去存量越界 `RAISE`、`ADD CONSTRAINT` 改 `DO` 块判存在）是全新空库 / CI 重放所必需；回退会让含历史中文或越界值的空库在首次执行时失败，而前向迁移救不了「首次执行」。
- 通知 5 条的 `FORCE RLS` 已由前向迁移 `20261209140000_notification_force_rls.sql`（#1034）在生产真正生效；回退旧文件只会重新制造「旧字节无 FORCE、依赖后续迁移补」的顺序耦合。
- `20261207160000` 是纯破坏性标记注释，回退会让 destructive SQL 门禁重新变红。

`apply-pending.sh` 按 version 跳过已应用迁移、`ON CONFLICT DO NOTHING`，**不会**回写 checksum；因此正常发布通道无法自动消除该漂移，必须显式重锚。

---

## 2. 机制与到期行为

- 门禁 `scripts/ci/check-migration-immutability.py`：
  - 已应用版本磁盘 SHA-384 ≠ 账本 → I1 blocking（exit 1）；
  - 在 drift-allow 登记且未过期 → I3 WARN（不阻断）；
  - `expires < 今天` → 判过期 FAIL（`expires == 今天` 仍算未过期）；
  - 当某版本已不再漂移、但 allow 里仍保留 entry → WARN「已不再漂移，建议核销」。
- 因此核销的**完成标准**是：账本 checksum 与磁盘一致 → 从 `entries` 删除该版本 → 离线/在线 immutability 对账不再出现该版本的 I1/I3。
- CI 无 DSN 时该门禁 SKIP；真正硬阻断发生在连接真实账本的审计、以及在目标库直接执行 `sqlx migrate run`（sqlx 启动即校验已应用 checksum，首个漂移版本即中止）。

---

## 3. 现状核验（2026-12-09 只读）

### 3.1 漂移范围

以核验时 `main` 快照（`152956aa7f`）磁盘文件对生产账本离线比对：磁盘有文件且生产已 success 的版本中，checksum 不一致的**恰好 11 条，全部已在 I3 名单**；无未登记 I1，也无长度非 96 的 I2 手工账混入。

> 该集合是 2026-12-09 早间快照。窗口前必须按 4.1 重新导出账本并在最新 `main` 上复跑，确认仍是这 11 条、没有新增漂移（例如后续合入的迁移被改写）。

| 版本 | 改写来源 | 差异性质 | 生产对象等价性核验 |
|---|---|---|---|
| 20261207160000 | #431 `d9f133b160` | 补 destructive 注释块，SQL 语义不变 | 纯注释；菜单 UPDATE 历史已确认幂等 no-op |
| 20261208080000 | #903 `48e11645fd` + 去顶层事务 | 剥 `BEGIN/COMMIT`；主表补 `FORCE RLS` | 6 张主表 + bulk_tasks 均 `relrowsecurity=t, relforcerowsecurity=t`；5 张子表本就未 ENABLE RLS（文件中亦无），非差异 |
| 20261208090000 | 同上 | 同上 | 同上（digests/scheduled） |
| 20261208100000 | 同上 | 同上 | 同上（webhooks） |
| 20261208110000 | 同上 | 同上 | 同上（providers） |
| 20261208130000 | 同上 | 同上 | 同上（bulk_tasks，生产实际存在） |
| 20261208490000 | #987 `eb748c32fb` | 去越界 RAISE、约束改 DO 块判存在 | `ck_supplier_contracts_contract_type_codes`、`ck_qa_ehs_environment_monitors_monitor_type_codes` 均存在、`NOT VALID`、码值与文件一致 |
| 20261208500000 | #987 | 同上 | `ck_rs_experiments_status_codes` 存在、`NOT VALID`、定义一致 |
| 20261208510000 | #987 | 同上 | `ck_supplier_products_category/status/currency_codes` 三条均存在、`NOT VALID`、定义一致 |
| 20261208520000 | #987 | 同上 | `ck_process_flows_unit_codes` 存在、`NOT VALID`、定义一致 |
| 20261208530000 | #987 | 同上 | `ck_pdm_bom_items_unit_codes`、`ck_pdm_production_batches_unit_codes` 均存在、`NOT VALID`、定义一致 |

> 约束均为 `NOT VALID` 是迁移设计（不校验存量行），与「生产已成功应用」不矛盾；本次未做 `VALIDATE CONSTRAINT`，也不需要为对齐 checksum 而做。

### 3.2 完整哈希

- 生产旧 SHA-384 与当前磁盘 SHA-384 的完整值，以窗口当天的 dry-run 输出与 `_migration_checksum_audit` 为准；2026-12-09 的前缀已记录在 #1027 的 `reason` 与 `database/migration_manifest.yaml` 各条 `ledger_evidence`。
- 对齐前必须重新导出账本（`installed_on` / checksum 可能因并行发布变化），不要复用本文或 #1027 的旧值直接写库。

---

## 4. 执行步骤（生产窗口）

### 4.1 窗口前（T-3 ~ T-1）

0. **先确认 `main` 的 manifest/checksums 门禁为绿**，否则核销 PR 会被 `manifest-drift` 拦下、无法合并。2026-12-09 晚发现 #1040 / #1042 合入的两条 BI 迁移未登记 manifest：
   - `20261209210000_bi_dashboard_chart_links.sql`：生产已 `success`（2026-12-09 10:02:23+08），需补 `applied` 证据并核对 checksum；若磁盘与生产不一致，另走 I3/重锚，**不并入本批 11 条**。
   - `20261209220000_bi_widget_drilldown_config.sql`：生产尚未应用（pending）。
   - 这是独立于本 I3 核销的台账补登，按仓库「迁移变更四步」（`validate.sh --check` → 人工补 manifest 语义字段 → `regen-assets.sh --write` → `regen-derived.sh` 复核）单独开 PR，不要混进核销 PR。

1. 重新只读导出生产账本（仅 `SELECT`，DSN 不传给任何 check/test 脚本）：

   ```bash
   PGOPTIONS='-c default_transaction_read_only=on' \
     psql -d topems_prod -At -c \
     "SELECT json_agg(json_build_object('version',version,'checksum',encode(checksum,'hex')) ORDER BY version)
      FROM _sqlx_migrations WHERE success" > /tmp/prod_ledger_$(date +%Y%m%d_%H%M).json
   ```

2. 在最新 `main` 的隔离 worktree 离线对账，确认漂移集合仍为这 11 条、无新增 I1：

   ```bash
   python3 scripts/ci/check-migration-immutability.py \
     --ledger-json /tmp/prod_ledger_<ts>.json
   ```

3. 备份账本这 11 行（或整表），落到 `~/backups/`：

   ```bash
   psql -d topems_prod -c \
     "COPY (SELECT version,description,success,checksum,installed_on,execution_time
            FROM public._sqlx_migrations
            WHERE version IN (20261207160000,20261208080000,20261208090000,20261208100000,
                              20261208110000,20261208130000,20261208490000,20261208500000,
                              20261208510000,20261208520000,20261208530000))
      TO '~/backups/sqlx-ledger-i3-11-<ts>.csv' CSV HEADER"
   ```

4. 复跑第 3 节的对象等价性只读查询（FORCE RLS、9 个 CHECK），确认窗口当天无变化；并补验此前未覆盖的两项：490–530 的列默认值（`pg_attrdef`，如 `monitor_type='air'`、`status` 默认）、通知 5 表的 RLS 策略定义（`pg_policies` 的 USING/WITH CHECK），确认 #903 未夹带策略语义变更。
5. 确认多环境：dev / 测试 / CI 库若也会直接跑 `sqlx migrate run`，分别做同样的 dry-run；dev 若已按新字节应用则天然一致，无需写。

### 4.2 窗口中（T0）

优先使用带审计与单事务的对齐脚本（默认 dry-run，`--apply` 才写）。`--only` 由 #1049 引入，把批次显式锁死在这 11 个版本：

```bash
ONLY="20261207160000,20261208080000,20261208090000,20261208100000,\
20261208110000,20261208130000,20261208490000,20261208500000,\
20261208510000,20261208520000,20261208530000"

# 1) 干跑：逐行核对 old -> new，确认 todo 恰好是 11 条；
#    白名单外若仍有漂移，脚本会在写库前 fail-closed 中止（rc=2）
python3 scripts/align_migration_checksums.py --dsn "dbname=topems_prod" --only "$ONLY"

# 2) 确认无误后执行（自动建 _migration_checksum_audit 留痕，整批单事务，失败回滚）
python3 scripts/align_migration_checksums.py --dsn "dbname=topems_prod" --only "$ONLY" --apply \
  --reason "2026-12-09 I3 核销：应用后等价改写（注释/去事务+FORCE RLS/约束幂等化），对象效应已只读核验一致；#1027/#1033/#1049"
```

备选（按台账 `description` 精确文件名匹配，适合存在同版本多文件或想排除自由文本引导行时）：

```bash
# 先 dry-run 打印将执行的 UPDATE，不写库
DATABASE_URL="dbname=topems_prod" bash scripts/migration/rebaseline-ledger.sh \
  --source database/migrations
# 核对输出仅含目标 11 条后，加 --apply（不要加 --purge-orphans，本次不清理孤儿行）
```

> 注意：`align_migration_checksums.py` 已支持 `--only`（#1049，逗号分隔/可重复传入），白名单外仍有漂移时会在任何写库前 fail-closed；若窗口使用的脚本版本尚未包含该参数，则先以全量 dry-run 输出确认恰好 11 条，出现额外版本（例如历史 I2 手工账、其他漂移）时**不要 `--apply`**。`rebaseline-ledger.sh` 仍为全量、无白名单，使用时必须人工按文件名筛选。

### 4.3 窗口后验证

```bash
# 1) 审计表应有 11 行，old/new 与 dry-run 一致
psql -d topems_prod -c \
  "SELECT version, aligned_by, aligned_at, left(reason,40)
   FROM _migration_checksum_audit WHERE aligned_at::date='<窗口日期>' ORDER BY version"

# 2) 账本完整性（单台账、success、checksum 非空）
psql -d topems_prod -f scripts/db/verify-sqlx-ledger-convergence.sql

# 3) 重新导出账本，离线 immutability 应：漂移 0、无这 11 条 I3 WARN
python3 scripts/ci/check-migration-immutability.py --ledger-json /tmp/prod_ledger_after.json

# 4) 可选：sqlx 侧校验（只比对已应用 checksum，不执行 pending）
sqlx migrate validate --database-url "dbname=topems_prod"
```

`apply-pending.sh` 发布通道不受影响；后续 pending 迁移仍按 version 跳过/执行。

### 4.4 仓库核销 PR（与窗口同批或紧随）

1. 从 `scripts/ci/migration-checksum-drift-allow.json` 删除这 11 个 `entries`（保留 `_comment`，可补一句「2026-12-xx 已生产重锚核销」）。
2. 在 `database/migration_manifest.yaml` 对应 11 条的 `ledger_evidence` 末尾追加：`2026-12-xx 生产窗口已将 checksum 重锚为当前磁盘 SHA-384（审计表 _migration_checksum_audit，备份 ~/backups/...），I3 核销。`
3. 若需要留档 old/new 映射，参照 `docs/database/ledger-checksum-map-20261125.json` 新增一份 2026-12 生产映射（可选）。
4. 本地门禁：

   ```bash
   python3 scripts/ci/check-manifest-yaml.py
   bash scripts/migration/gen-manifest.sh --check
   bash scripts/migration/validate.sh --check
   python3 scripts/ci/check-migration-immutability.py --ledger-json /tmp/prod_ledger_after.json
   ```

5. 提交、开 PR、CI 绿后由 owner 合并；合并后连真实账本的审计不再报这 11 条。

---

## 5. 兜底：到期前无法安排窗口

`expires=2026-12-31`。若 12-28 前仍无法执行生产写窗口：

- 必须在到期前**正式续期**：把对应 entry 的 `expires` 改到下一个确定窗口（建议不超过 30 天），`reason` 写明阻塞原因、计划窗口与已完成的对象核验，由 owner 批准。
- 续期是临时措施，不是核销；同一批不应反复续期而不安排重锚。
- 若到期既未重锚也未续期，门禁对这 11 条判过期 FAIL，CI/审计变红，且直接 `sqlx migrate run` 的库会在首个漂移版本中止。

---

## 6. 风险与回滚

- **对象差异被掩盖**：重锚等于让账本声明「生产已执行当前文件字节」。本次已核验约束定义、FORCE RLS、注释无对象影响；窗口当天须复跑第 3 节查询并由 owner 确认。若发现某条存在未核验的结构/数据差异，该条**不重锚**，改为先补前向迁移或单独处置。
- **误批量对齐**：优先用 `--only` 锁定 11 条（#1049，白名单外漂移 fail-closed）；若脚本版本不支持，必须以全量 dry-run 输出确认恰好 11 条，混入其他版本时停止，不得批量 `--apply`。
- **回滚**：`_migration_checksum_audit` 保存了 old checksum；如需回退，按审计表 old 值对对应 version 执行反向 `UPDATE`（同样单事务、先备份）。账本 UPDATE 不触碰任何业务表数据与迁移对象。
- **核销后冻结**：这 11 个文件不得再改字节；确需再改必须新增前向迁移，否则会重新产生漂移并被门禁拦截。

---

## 7. 时间线建议

| 时间 | 动作 |
|---|---|
| 2026-12-15 前 | owner 确认生产窗口、备份/回滚预案；完成 dev/测试环境盘点；先补登 BI 210000/220000 manifest 让 main 门禁转绿 |
| 2026-12-22 前 | 生产窗口执行重锚 + 验证；核销 PR 合并 |
| 2026-12-28 | 兜底决策点：无法窗口则正式续期并写明新窗口 |
| 2026-12-31 | I3 到期；未核销且未续期则门禁 FAIL |

---

## 8. 参考

- 门禁实现：`scripts/ci/check-migration-immutability.py`（I1/I2/I3/I4 判定、过期与「建议核销」提示）。
- 重锚工具：`scripts/align_migration_checksums.py`（审计表 + 单事务 + `--only` 白名单，#1049）、`scripts/migration/rebaseline-ledger.sh`（按 description 精确匹配）。
- 账本只读校验：`scripts/db/verify-sqlx-ledger-convergence.sql`、`scripts/db/verify_prod_ledger.sh`。
- 历史先例：`docs/ops/receipt-prod-window-2026-11-25.md`（生产窗口后受控对齐 checksum）、`docs/database/ledger-checksum-map-20261125.json`（本地归一映射）。
- 本次登记与台账：#1027（I3 登记）、#1033（manifest 证据）、#1034（通知 FORCE RLS 前向收敛）、#1049（align `--only` 白名单）。
