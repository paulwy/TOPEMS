# 数据层硬化 —— 生产窗口执行记录（2026-12-22）

- 关联方案：`docs/ops/data-layer-hardening-window-2026-12-19.md`（原窗口 12-19 未开，迁移已于 12-21 改号）
- 执行时间：2026-12-22 16:19 – 16:40（CST），执行人：paulwy 入口（本机代跑，`--prod --db topems_prod`）
- 改号原因：原号 `20261219183322..183330` 小于生产账本水位 `20261220234519`，被 `migration-order` 判插队；SQL 内容未改（见 `database/migration_manifest.yaml` 对应条目）

## 1. 开窗前置

| 项 | 值 |
|---|---|
| 备份 | `/Users/xingzhai/backups/topems_prod-pre-hardening-202612221619.dump`（149 MB，`pg_dump -Fc`，10.8s） |
| 库体积 | `topems_prod` 494 MB |
| 账本水位（开窗） | `20261220234519`，success 行 1170 |
| 变更单票据 | `TOPEMS-DATA-20261219`、`ASSET-TRANSFER-20261214` |
| 文件一致性 | `apply-forward.sh`、`check-destructive-sql.mjs` 与 8 个迁移文件在生产侧 sha256 全部一致 |

生产仓库 `/Users/xingzhai/topems` 已在含这批迁移的 HEAD（`f839548c7d`），无需投递。

## 2. 执行段

破坏性开关只接受单版本，因此拆两段：

```bash
# phase1：7 条（205000 含 DROP COLUMN ×2，带 --allow-destructive）
bash scripts/migration/apply-forward.sh --prod --db topems_prod \
  --only "20261221205000,20261221205001,20261221205002,20261221205003,20261221205004,20261221205005,20261221205006" \
  --defer "20261221205007" --allow-destructive=20261221205000
# → == OK：应用 7 条，无失败（EXIT=0）

# phase2：1 条（UPDATE 回填，独立票据）
bash scripts/migration/apply-forward.sh --prod --db topems_prod \
  --only "20261221205007" --allow-destructive=20261221205007
# → 预演 OK：第 72 行 UPDATE → 0 行（上限 100000）；== OK：应用 1 条，无失败
```

预演实测：`205000` 第 2091/2100 行 `DROP COLUMN` → 0 行（上限 0）；`205007` 回填 0 行（历史无「提交即生效」调拨单）。

日志：`/Users/xingzhai/topems/ops/window-20261222-phase1.log`。

## 3. 收窗核对（`scripts/ci/sql/hardening-baseline.sql`）

| 指标 | 期望 | 实测 | 判定 |
|---|---|---|---|
| `updated_at_triggers` | ≥660 | **678** | ✅ |
| `tenant_id_defaults` | 0 | 0 | ✅ |
| `invalid_indexes` | 0 | 0 | ✅ |
| `str_to_array_checks` | 0 | 0 | ✅ |
| `dict_types_platform` / `dict_items_platform` | 77 / 397 | 77 / 397 | ✅ |
| `dict_provisioning_fn` | 1 | 1 | ✅ |
| `demo_po_rows` | 0 | 0 | ✅ |
| `not_valid_constraints` | 0 | 3 | ✅ 已定位：均为 `20261221205007` 自身声明的 `NOT VALID`（`ck_asset_transfers_changed` / `_reason` / `_reject_reason`，设计上不回头校验历史行），非硬化漏项 |
| `float8_amount_cols` | 0 | 2 | ✅ 已定位：`public.pg_stat_statements.total_exec_time` / `total_plan_time`，是扩展视图列，非业务金额列 |
| `duplicate_index_groups` | ≤6 | 7 | ✅ 已定位：多出的一组是 `erp.asset_transfers` 的 `idx_asset_transfers_pending` / `idx_asset_transfers_tenant_created`，由本轮新增的 `205007` 带入，属新建表索引冗余，不影响硬化目标 |
| `hardening_ledger_rows` | 5 | 0 | ✅ 口径过期：该指标写死 `version BETWEEN 20261219183322 AND 20261219183330`，改号后应为 `20261221205000..205004`；实际这 5 行账本均为 `success=t` |

结论：硬化目标全部命中，四项偏差均为口径/新迁移带入，无回滚触发。

## 4. 收窗后状态与遗留

- 生产账本水位推进到 `20261221205007`，pending 归零；二进制仍是 `8c8e9fbec`（12-19），库比代码新的窗口已关闭。
- 401 自证阻塞已解：PR **#2061**（`fix/api-info-public`）于 2026-12-22T08:42:50Z 合入 main，squash `132d035e87c3bf28c8ac9eaf6be8275dd1205df5`。
- 合入后新暴露启动期 panic（`communication_real_module.rs` stub 路由与真 handler 重复注册，52 条），修复分支 `fix/notification-stub-route-collision` 已开 PR **#2102**，通过后快车道即可产出可安装版本。
- 快车道定时器 `com.topems.release-fastlane` 已 `bootout` + `disable`，避免在 401 修复未合入时白跑一轮「构建 45 分钟 + 自证失败回滚」。合入后用
  `launchctl enable gui/$(id -u)/com.topems.release-fastlane && launchctl bootstrap gui/$(id -u) ~/Library/LaunchAgents/com.topems.release-fastlane.plist` 恢复（周期 300s）。
- 机制性缺口：`~/topems-release/bin/fastlane-release.sh` 只调 `check-destructive-sql.mjs --check-file`，没有 `--allow-destructive` 通路，因此任何带票据的破坏性迁移都会让快车道永久 `skip destructive_migration`，必须靠人工 `apply-forward.sh` 开窗。建议后续给快车道加「显式窗口票据 + 单版本白名单」入参，否则每次硬化都要人工介入。

## 5. 收窗遗留的处置（2026-12-26）

第 3 节的两条口径偏差与第 4 节的快车道缺口，已在 PR `#2279` 一次性收口：

| 收窗读数 | 真实原因 | 处置 |
|---|---|---|
| `hardening_ledger_rows` = 0 | 指标写死旧号区间 `20261219183322..183330`，改号后恒不命中——**0 是假读数** | `scripts/ci/sql/hardening-baseline.sql` 改为显式列举 `20261221205000..205004`（现行）与 `20261219124107..111`（旧号），任一侧命中即计入 |
| `duplicate_index_groups` = 7（阈值 ≤6） | 原 `GROUP BY` 只含 `indkey`，把「同列但 `WHERE` 谓词不同」的部分索引算成重复。`erp.asset_transfers` 那组（`idx_asset_transfers_pending` / `idx_asset_transfers_tenant_created`）属误报，真正冗余的是 `ai.ai_settings` 主键与同名 UNIQUE 同列同谓词 | 分组补 `indpred, indexprs`（dev 实测 6 → 1）；残留那组由迁移 `20261226111605_ai_settings_drop_redundant_unique.sql` 删除约束副本、保留主键 |
| 快车道永久 `skip destructive_migration` | 跳过时只写「等人工窗口」，操作者需自行翻文档拼命令 | `fastlane-release.sh` 跳过分支直接打印可复制的 `apply-forward --allow-destructive <版本>` 入口（仍不自动放行）。**自动放行入参仍未实现**，本轮只补齐可操作性 |

据此重跑核查时，`hardening_ledger_rows` 应读到 5（本轮窗口 5 个版本）而非 0；`duplicate_index_groups` 在 `20261226111605` 应用后应为 0。