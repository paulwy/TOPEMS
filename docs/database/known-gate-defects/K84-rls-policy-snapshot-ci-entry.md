# K84 RLS 策略快照无 CI 入口，迁移放宽策略不会红 — RESOLVED（2026-12-22 登记 / 2026-12-22 接入判红）

- **状态**：RESOLVED
- **登记日期**：2026-12-22
- **现象**：`database/rls_policy_expected.json` 是「迁移链终态」的 RLS 策略契约，配套门禁 `scripts/ci/check-rls-policy-snapshot.mjs` 也一直在（`--dsn` / `--snapshot`，逐字比对 `using` / `with_check` / `roles` / `cmd` / `permissive` 与 `relrowsecurity` / `relforcerowsecurity`）。但 `.github/workflows/ci.yml` 里**没有任何 job 调用它**，lefthook 也只有 `check-rls-policy-shape.sh`（静态形态：ENABLE 必须有 FORCE、禁空串豁免）。结果是：迁移把某条策略的 `USING` 放宽、把 `roles` 从 `{public}` 换成别的、或新增一条 `PERMISSIVE ALL` 策略，快照与库都不一致，而 CI 仍全绿。
- **根因**：两个前置缺失，和 K83 同型（「门禁存在但没人跑，且跑了也接不进来」）。
  1. 该门禁**拒绝 superuser / BYPASSRLS**（`assertNonPrivileged`，`scripts/ci/lib/rls-policy-snapshot.mjs` 第 82–99 行：`SELECT current_user||'|'||rolsuper||'|'||rolbypassrls FROM pg_roles`），因为特权连接会绕过 RLS、让断言恒真。而唯一能拿到「已应用迁移链终态」的 CI 作业 `migration-test` 用的是镜像默认超管 `topems_test`，直接把 `$DATABASE_URL` 传进去会被门禁自己拒掉。
  2. 脚本此前**没有 `--selftest`**，Gate ST 的覆盖率账本（`gate-selftest-coverage.py --check`）不接受无自证门禁——这与 2026-12-19 那次 K83 接线被撤回是同一条原因。
- **实证**：`grep -rn check-rls-policy-snapshot .github/` 无命中；`grep -rn rls-policy-snapshot lefthook.yml` 无命中。生成器的文件头也写明它只该走 `MIGRATION_DRILL_WRITE_POLICY_SNAPSHOT=1 bash scripts/dev/run-migration-drill.sh anchor`，即「人工按需」。
- **判定法**：在「baseline 快照 + 全量前向迁移」后的非特权连接上跑 `node scripts/ci/check-rls-policy-snapshot.mjs --dsn '<非特权 DSN>'`，出现 `FAILED n 项不一致` 并列出 `policy:<名>.<字段> 期望/实际` 即为本条；`PASS 策略快照与实测完全一致` 说明快照与迁移链同步。
- **处置**：
  - 第一步（本 PR）：给 `check-rls-policy-snapshot.mjs` 补 `--selftest`——25 项离线夹具，覆盖放行支（同源 0 项）、判红支（多/少表、ENABLE/FORCE 翻转、多/少策略、`using`/`with_check`/`roles`/`cmd`/`permissive` 五个字段逐个）、定位精度（单项改动只出 1 项）、对称性（交换两侧问题数一致）、坏快照结构必须抛错、DSN 口令脱敏。变异实测：把 `using` 从比对字段列表里剔掉 → selftest 判红 2 项 rc=1；把「多表」检测整段短路 → 判红 1 项 rc=1（还原后 25/25 通过）。同时把它登记进 `run-gate-selftests.sh`，并提 `gate-selftest-coverage-baseline.json`。
  - 第二步（同一 PR）：在 `migration-test` 里建只读非特权角色 `topems_gate`（`LOGIN NOSUPERUSER NOBYPASSRLS`，不授任何表权限——`pg_class` / `pg_namespace` / `pg_policies` 对普通角色全可读），用它连接跑「生成 DB 侧快照 + 比对」。**直接判红，不留观察期**，依据是本机实测：在 PG **18.7**（与 `pgvector/pgvector:pg18` 同大版本）上建隔离库 `topems_k84_probe`，走 `init-test-db.sh`（baseline 快照回放 + 全量前向到链尾 `20261221205007`）后，用非特权角色 `topems_k84_gate`（`rolsuper=false` / `rolbypassrls=false`）跑门禁：
        `[Gate RLS-SNAP] 快照 database/rls_policy_expected.json：表 926 / 策略 1017；实测：表 926 / 策略 1017` → `PASS 策略快照与实测完全一致`（rc=0，0 项差异）。即「跨 PG 版本 `pg_get_expr` 文本假红」这个顾虑不成立，快照与 PG18 渲染逐字一致。
  - 第三步（本轮不做）：若后续迁移真的改了策略，按 artifact 逐条判定是「快照过期」还是「迁移漏登记」，只随迁移一起更新快照。
- **边界**：本条只覆盖 `database/rls_policy_expected.json`。`docs/database/status-check-catalog.json` 是 K83（已 RESOLVED），两者不要混成一条红。本条也不覆盖 `audit-rls-coverage.py`（表级覆盖率，属环境型门禁）。
- **关联**：`scripts/ci/check-rls-policy-snapshot.mjs` / `scripts/ci/gen-rls-policy-snapshot.mjs` / `scripts/ci/lib/rls-policy-snapshot.mjs` / `database/rls_policy_expected.json` / `scripts/ci/run-gate-selftests.sh` / `scripts/ci/gate-selftest-coverage-baseline.json` / job `migration-test`（`ci.yml`）/ K83（同型：门禁无 CI 入口）
