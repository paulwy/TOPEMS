# K70 Windows 上 pre-commit 里 `grep -E "…"` 的引号被吞：一条硬红挡提交，另两条静默失效 — RESOLVED（2026-12-13 登记）

- **状态**：RESOLVED
- **登记日期**：2026-12-13
- **现象**（同一根因，两种表现）：
  - 任何提交都被 `migration-prod-guard` 打断：`sh: -c: line 2: syntax error near unexpected token 'directed'`，`exit status 2`。本地提交只能长期挂 `--no-verify`。
  - `migration-validate`、`rls-permissions` 不报错，但暂存区里明明有 `database/migrations/*.sql` 也一律 ✔️ 跳过（0.25–0.3 秒），迁移命名门与 RLS 门在 Windows 上等于没有。
- **根因**：lefthook v2.1.10（`lefthook-windows-x64@2.1.10`）把 hook 的 `run:` 脚本递给 `/usr/bin/bash -c` 时，脚本内的**双引号在这一层被吃掉**。于是 `grep -E "^a|^b"` 退化成 `grep -E ^a|^b`：`|` 被 bash 当管道，后半截 `^b` 被当成命令名（找不到），整条管道失败；外面那句 `|| true` 把失败吞掉 → `STAGED` 恒为空 → `[ -z "$STAGED" ] && exit 0` 静默跳过。含括号的 `check-(directed|destructive)-sql` 则退化成裸 `(…)`，bash 解析到 `(` 直接语法错，hook 退出 2，提交被硬挡。
- **判定法**：`git commit` 出现 `syntax error near unexpected token 'directed'`，或 `lefthook run pre-commit --command <hook> --force` 在暂存了匹配文件的情况下仍在 0.3 秒内 ✔️，即本条。受影响面可直接数：`grep -E "`（双引号版）在 `lefthook.yml` 里的条数——修复前 3 条，修复后 0 条。注意静默跳过那两条不会在 CI 上暴露，只有本地 Windows 开发会中。
- **处置**：三处 `grep -E "…"` 改单引号（`lefthook.yml` 其余 60+ 处本来就是单引号，属回归既有约定）；正则内容逐字不变，对同一组样本路径 `grep -E` 的匹配集合两端一致。Linux 侧不受影响（单双引号在无变量展开时等价）。同一批改动重生 `docs/ci/gate-index.md`，否则 `gen-gate-index.py --check` 会因三条命令的引号形态漂移。
- **证据**：同一份暂存区、同一个 lefthook 二进制、同一台机器——原配置下 `migration-validate` ✔️ 0.28s 跳过、`rls-permissions` ✔️ 0.28s 跳过、`migration-prod-guard` exit status 2；改单引号后，同样暂存 `database/migrations/99991231_0000_k70_probe.sql`，三个 hook 全部实跑到门禁并 `exit status 1`（探测文件本就不合规，正是期望行为）。撤掉探测文件后三者恢复 ✔️ 0.25s 跳过。
- **边界**：根因在 lefthook 的 Windows 参数传递层，不在 `grep`。继续用双引号包内联 shell 片段就会复发；确实需要双引号（要展开变量）时，应把逻辑抽成 `scripts/` 下的独立脚本再调用，而不是内联。`--no-verify` 只掩盖症状，且会连带跳过其它门禁，不要把长期 `--no-verify` 当既有习惯。
- **关联**：PR #1681 / `lefthook.yml` / `docs/ci/gate-index.md`
