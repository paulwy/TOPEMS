# 本地开发库对齐 runbook（2026-12-07）

## 症状

- `python3 scripts/audit-rls-coverage.py --gate` 红：`erp.repair_steps` / `erp.repair_workflows` 的策略在无租户上下文时放行且未登记。
- `--probe` 报「干净库 rc=1（期望 0），判据失灵」。

## 根因

本地 `topems_prod` 的 `_sqlx_migrations` 账本停在 `20261205020000`，仓库已到 `20261207190000`——落后 26 条；
`erp` 两表是旧库手工遗留（仓库从无建表迁移），一直没被 `20261207170000_rls_failopen_hardening` / `20261207190000_drop_legacy_erp_repair_tables` 处理。

## 处置

1. 备份：`bash backup-topems.sh`（产物 `~/topems/backups/topems_prod-<ts>.dump`）。
2. 前向应用（`--defer` 列出 3 条插队版本：`20261204510000/04520000/04530000`，它们低于账本水位但已在库中，正常模式永远扫不到）：

```bash
bash scripts/migration/apply-forward.sh --dsn "dbname=topems_prod" \
  --anchor 20261205020000 \
  --defer 20261204510000,20261204520000,20261204530000
```

3. 校验：

```bash
psql -w -d topems_prod -tAc "select to_regclass('erp.repair_steps'), to_regclass('erp.repair_workflows')"   # 两个 NULL
python3 scripts/audit-rls-coverage.py --gate --dsn "dbname=topems_prod" --no-report                            # PASS rc=0
python3 scripts/audit-rls-coverage.py --probe                                                                  # 干净 rc=0 / 注入 rc=1
```

## 2026-12-07 实测结论

- 账本：`20261207190000`；erp 两表已 DROP（owner=air，0 行）。
- gate：`业务表 1110 / 有策略 900 / L1 裸奔 0 / L2 弃用 55 / L3 无租户列 155`，PASS（allow_all 6 张、空上下文 3 张均已登记）。
- probe：`干净库 rc=0 / 注入 public._probe_rls_bare 后 rc=1`，双分支正确。
- 迁移后服务可启动：`login HTTP 200`，core/scm/vite 均 200。
- `gate-selftest-coverage --check` 仍 59/67 + 55/55；`run-gate-selftests.sh` 96 项全绿。

## 注意

- 重装库若报「3 个插队迁移」拒绝：按上面 `--defer` 声明；本地演练可用 `TOPEMS_ALLOW_BACKLOG=1`。
- `rls-coverage` 仍属环境型门禁（CI runner 无 DB），`--probe` 目前只作本地真自证，不接入 CI runner。

## 2026-12-07 续：3 条 deferred 补投与 checksum 漂移

上一轮用 `--defer` 把 3 条 `scm_po_health_*`（`20261204510000/04520000/04530000`）保持在 pending，它们低于账本水位，正常前向模式永远扫不到，需要单独补投：

```bash
bash backup-topems.sh          # 每批补投前都要有独立副本（产物 ~/topems/backups/topems_prod-<ts>.dump）
for v in 20261204510000 20261204520000 20261204530000; do
  bash scripts/migration/apply-forward.sh --dsn "dbname=topems_prod" \
    --apply-deferred "$v" --ticket "T-LOCAL-20261207-$v"
done
```

`--apply-deferred` 的硬规矩：只认单版本、不与 `--anchor/--only/--defer` 组合；缺 `--ticket` 直接 rc=2 拒绝。

补投后 pending 归零，但 `audit_migration_state.py --gate` 仍会红在一条 checksum 漂移：`20261204340000_scm_po_health_actions.sql`（库内记录与现文件不符，且所有 git 历史版本的 `sha384` 都对不上 → 该行不是由当前文件应用的）。

处置：**对象可重建就重建，不要拿仓库豁免清单给自己本机库的偏差兜底**。

1. 确认该迁移只建一张空表、无外键引用：`select count(*) from scm.po_health_actions`（0 行）+ `select conrelid::regclass from pg_constraint where confrelid='scm.po_health_actions'::regclass`（空）；
2. `begin; drop table if exists scm.po_health_actions; delete from _sqlx_migrations where version=20261204340000; commit;`
3. `apply-forward.sh --apply-deferred 20261204340000 --ticket …` 重放；
4. `python3 scripts/audit_migration_state.py --gate --dsn "dbname=topems_prod"` → rc=0。

实测结论：本机 `topems_prod` 至此与仓库账本完全一致——**已应用 1095 条、pending 0、checksum 漂移 0、gate rc=0**，env 抽查 7 条全部成立。

`database/migration-exemptions.json` 的用途是「仓库里的已提交迁移确实被有意修改」，登记需附验证证据；它不用于掩盖本机库历史上被旧稿应用过的偏差——那种情况要走上面重建 + 重放。

## 后续演进（2026-12-07 晚，同一天）

本文开头的实测数字是当天下午的快照，之后账本与抽查层又推进了几步，以这里的数字为准：

- 自证覆盖 `59/67` → **67/67**：7 条需真实 DB 的门禁按 env-only 自证入账（执行点是本机 `--env`，不进 CI runner）。
- `run-gate-selftests.sh` `96` → **97 项**：末项为 21 类外部坏输入的 mutation 抽查。
- env 抽查 `0/7` → **7/7**（缺口 0）：每条都具备注入必红 + 干净库必绿 + fail-closed，`migration-state` 用 `--migrations-dir` 指向临时副本注入未登记漂移。
- 本机库：已应用 1095、pending 0、checksum 漂移 0，`--gate` rc=0。
- 批次收尾统一用 `bash scripts/ci/local-batch-verify.sh`（迁移基线 → 账本 check/selftest → env 抽查 → runner），`--skip-runner` 只跑需库的前三层。
