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
