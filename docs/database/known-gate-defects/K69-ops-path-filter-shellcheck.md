# K69 `ops/**` 不在任何路径过滤里：以 root 运行的运维脚本改动不过 shell 检查 — RESOLVED（2026-12-13 登记）

- **状态**：RESOLVED
- **登记日期**：2026-12-13
- **现象**：`#1645` 改 `ops/runner/tool-perm-guard.sh`（每 3 分钟以 root 跑、会 `chown`/`chmod` 生产 runner 的 `_work-N`）时，该 PR 的 `ShellCheck 回归防线` 是 **skipping**，本地只有作者手跑的 `bash -n`。同一条 PR 的 `ci-fast` 照样绿——因为它不进 `ci-fast` 的 `needs`，红绿都不影响合并。
- **根因**：`changes` 的 `ci` 过滤只含 `.github/**`、`scripts/**`、`deploy/docker/**`、`deny.toml` 与 `docs/database/status-vocabulary-candidates.md`；`ops/**` 不在任何过滤项里。而 `shellcheck` job 的 `if` 只认 `needs.changes.outputs.ci == 'true'`，于是「扫全部 git 跟踪的 *.sh」这条门禁，对 `ops/` 下的 `.sh` 从来没有真正触发过。
- **判定法**：`gh pr checks <n>` 里 `ShellCheck 回归防线` 为 `skipping`，且 PR 文件列表只含 `ops/**`（或 `ops/**` + md）→ 本条；若只见 `scripts/**` 变更而 skipping，则是另一类（`changes` job 自身失败，看 `Detect Changes` 结论）。
- **处置**：`changes` 新增独立过滤 `ops: ['ops/**']` 与对应 output（`schedule` / `dispatch` / tag / main 推送时为 `true`），`shellcheck` 的 `if` 改为 `ci == 'true' || ops == 'true'`。**没有**把 `ops/**` 并入 `ci`：`ci == true` 会连带拉起 `rust-smoke` / `cargo-check` / `db-tests` 一整串，一条运维脚本改动的代价会变成半小时级。
- **边界**：只覆盖 shell 的语法与告警，不覆盖脚本逻辑（`tool-perm-guard.sh` 的扫描路径选择对不对，仍只能靠人看 + 宿主实测）；`ops/` 下的非 `.sh` 文件（`.service` / `.timer` / plist）依旧没有门禁；`shellcheck` 本身在 main 推送与 fork PR 上不跑，这条只对仓库内 PR 生效。
- **关联**：PR #1658 / `.github/workflows/ci.yml`
