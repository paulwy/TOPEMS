# 20261202001300 `monitor-thresholds` 菜单种子补登方案（2026-12-02）

> 性质：只读勘查结论 + 交 monitor/迁移归属批次落地的改造清单。**本轮未写迁移、未改账本、未在 prod 执行任何 DDL。**
> 关联：`docs/audit/2026-11/遗留问题总清单-2026-11-30.md` §8.2.1 `menu-db-verify` 挂账行（monitor-thresholds runtime:missing=1）。

## 零、结论先说

- **阻断现象**：pre-push `menu-db-verify` 报 `runtime:missing=1`：前端已声明菜单 `monitor-thresholds`（`/monitor/thresholds`），库内 `core_menus` 缺该 global 行；其余 path_mismatch / legacy_tenant / orphan_group / dup_global 均为 0。
- **根因**：`20261202000700_monitor_threshold_permissions.sql` 只补了 `core_permissions` 两条码（read/admin）与 admin/superadmin/monitor_manager 角色授权，**漏种 `core_menus` 入口行**。权限码已在库、前端 navItem/config/i18n/页面均就位，仅差菜单种子。
- **处置**：另出一条幂等种子迁移 `20261202001300`，照 `20261202000101_scm_purchase_anomalies_menu.sql` 范式补登 global 菜单行。**不改 0700 字节**；生产窗口 apply 后连库门禁归零。
- **数据风险**：纯 INSERT 幂等守卫，无存量数据改写；不放宽访问——模块门仍在 `svc/server`（`require_module_access("monitor")`），菜单行只控制入口可见性与细粒度授权/审计。

## 一、坐实事实（prod `topems_prod` + 前端勘查，2026-12-02）

| 项 | 勘查结果 |
|---|---|
| 前端 code / path | `monitor-thresholds` / `/monitor/thresholds`（`apps/web/src/module-configs/monitor/config.ts` 164、283 行） |
| 前端组 / 排序 | group `setting`，order `2`（config.ts 168、289 行） |
| 前端图标 / 权限 | icon `SlidersHorizontal`，permission `monitor:threshold:read`（config.ts 286、288 行） |
| 前端展示态 | `showInSidebar: false`（前端展示态，不落库列；门禁不校验该字段） |
| 中文 / 英文文案 | 中文 `监控阈值`（desc `单指标阈值与平台全局阈值配置`）；英文 `Thresholds`（`i18n/locales/{zh,en}/monitor.json`） |
| 库内菜单组 | `monitor_setting`（监控设置，id `aed445cb-3309-4ba1-872c-b85810e164cb`，`tenant_id IS NULL`）；现有 `monitor-rules` order 4、`monitor-settings` order 7，无 order 2 冲突 |
| 权限码 | `monitor:threshold:read`（监控阈值-只读）、`monitor:threshold:admin`（监控阈值-管理）均已在 `core_permissions`；0700 已授予 admin / superadmin / monitor_manager |
| 库内现状 | `core_menus` 7 条 monitor 菜单（dashboard/alerts/alert-history/rules/metrics/logs/settings），**无** `monitor-thresholds` 行 |
| 现有菜单行形态 | `status='active'`，`permissions={"permission":"..."}` json，`deleted_at IS NULL`，global（`tenant_id IS NULL`），走部分唯一索引 `uq_core_menus_global_code` |

## 二、为什么是新种子迁移，而不是回改 0700

- 0700 已在 prod 应用成功（manifest `applied`，ledger_evidence 已回填）。迁移纪律：**已应用迁移不得回改字节**。
- 正确路径：新版本号（> 账本 max）的前向种子迁移，`INSERT ... SELECT ... WHERE NOT EXISTS` 幂等补登；重建库按顺序跑完 0700（权限/授权）再被 01300 补菜单行，终态一致。

## 三、处置方案（DDL/DML，生产窗口执行）

版本号 `20261202001300`（段空闲，> 当前磁盘最大 `20261202001100`），文件名草稿：
`database/migrations/20261202001300_monitor_thresholds_menu.sql`

要点：
- 约束/形态沿用库内既有 global 菜单：`tenant_id IS NULL`，组按 `g.code='monitor_setting' AND g.tenant_id IS NULL` 取 `group_id`。
- 幂等：`NOT EXISTS` 守卫（非 `ON CONFLICT`），可重复执行；二次执行 INSERT 0 行。
- **不加顶层 `BEGIN;/COMMIT;`**：外层 apply-forward 单事务；本迁移仅一条 INSERT，无需 `DO` 块。
- 不补 `showInSidebar` 类前端展示态列；不重复授予权限（0700 已授）。

SQL 草稿（附录 5.1 为全文）：

```sql
INSERT INTO core_menus (group_id, name, code, path, icon, sort_order, status, permissions)
SELECT g.id, '监控阈值', 'monitor-thresholds', '/monitor/thresholds',
       'SlidersHorizontal', 2, 'active',
       json_build_object('permission', 'monitor:threshold:read')
FROM core_menu_groups g
WHERE g.code = 'monitor_setting'
  AND g.tenant_id IS NULL
  AND NOT EXISTS (
      SELECT 1 FROM core_menus m
      WHERE m.tenant_id IS NULL
        AND m.code = 'monitor-thresholds'
        AND m.deleted_at IS NULL
  );
```

### 落地后门禁复核

1. `python3 scripts/audit_menu_consistency.py --verify-db --gate`（注入 `TOPEMS_AUDIT_DSN`）：`runtime:missing=0`、`orphan_FE=0`、path_mismatch=0。
2. 连库复核：`core_menus` 存在 `code='monitor-thresholds'` global 行，`group_id` 指向 `monitor_setting`，`permissions` 含 `monitor:threshold:read`。
3. 角色可见性：monitor_manager 经 0700 持有 `monitor:threshold:read`，菜单过滤后应可见该入口。

## 四、前置核实与风险（批次拍板前确认）

1. **组存在性**：`monitor_setting` 组在 prod 已存在（见事实表）；若窗口前组被改名/删除，迁移 `SELECT ... FROM core_menu_groups` 命中 0 行、INSERT 0 行，不报错但菜单仍缺——落地前先核组 code 未变。
2. **权限码一致性**：菜单 `permissions.permission` 用 read 码（与前端 `requiredPermissions` 一致）；admin 码为管理操作授权，不挂菜单入口。
3. **存量数据**：无 UPDATE/DELETE，不影响既有 7 条 monitor 菜单；幂等可重入。
4. **生产窗口**：随 monitor 批次在变更窗口经 apply-forward 落地；`applied` 条目按 manifest 口径补 `ledger_evidence`（应用条数、账本行数/max/failed、复核结论）。

## 五、附录

### 5.1 新迁移 SQL 草稿全文（未落库）

```sql
-- monitor-thresholds 菜单登记（/monitor/thresholds）
--
-- 背景：前端 config/navItem/页面已入库；权限码 monitor:threshold:read/admin 与角色授权
-- 已由 20261202000700 落库，core_menus 漏登 global 行，menu-db-verify 报 runtime:missing=1。
--
-- 形态：global 菜单（tenant_id IS NULL），走部分唯一索引 uq_core_menus_global_code。
-- 分组：monitor_setting（监控设置）；sort_order 2；权限 monitor:threshold:read；icon SlidersHorizontal。
-- 幂等：INSERT ... WHERE NOT EXISTS，可重复执行；无显式 BEGIN/COMMIT（执行器负责事务）。

INSERT INTO core_menus (group_id, name, code, path, icon, sort_order, status, permissions)
SELECT g.id, '监控阈值', 'monitor-thresholds', '/monitor/thresholds',
       'SlidersHorizontal', 2, 'active',
       json_build_object('permission', 'monitor:threshold:read')
FROM core_menu_groups g
WHERE g.code = 'monitor_setting'
  AND g.tenant_id IS NULL
  AND NOT EXISTS (
      SELECT 1 FROM core_menus m
      WHERE m.tenant_id IS NULL
        AND m.code = 'monitor-thresholds'
        AND m.deleted_at IS NULL
  );
```

### 5.2 manifest 条目草稿（`pending_forward_patches`，落地时补 `ledger_evidence`）

```yaml
  - version: "20261202001300"
    file: "database/migrations/20261202001300_monitor_thresholds_menu.sql"
    status: to_apply
    ledger_evidence: "待应用（生产窗口经 apply-forward 落地后回填：应用条数、账本行数/max/failed、菜单复核结论）"
    effect: "补登 monitor-thresholds 菜单 global 行：挂 monitor_setting 组，path /monitor/thresholds，权限 monitor:threshold:read，icon SlidersHorizontal，sort_order 2，NOT EXISTS 幂等"
    destructive_scan: "仅 INSERT core_menus（WHERE NOT EXISTS 幂等）；无 UPDATE/DELETE/TRUNCATE/DROP TABLE"
    note: "2026-12-02 方案草稿：0700 只补权限码与角色授权、漏种菜单入口。模块门仍在 svc/server，菜单行只控入口可见性；showInSidebar=false 为前端展示态不落库"
```

### 5.3 关联产物同步清单（落地批次执行）

- 新迁移 SQL 入 `database/migrations/`；`database/checksums.txt` 由 `scripts/migration/validate.sh` 重算（SHA-256），勿手改。
- `database/migration_manifest.yaml` 按 5.2 登记 `pending_forward_patches`。
- 0700 行**不**在 manifest 改判；其权限/授权已生效，本迁移只补菜单行。
