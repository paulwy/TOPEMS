# #1771 本地解冲突交接说明（未推送）

## 状态

- 分支：`rebase/1771-local`（worktree `/private/tmp/tp-1771`）
- 基线：`origin/main` `70affacf85`（#1885）
- 两个提交（作者保留自原 PR，未改 committer 身份）：
  - `e2cd708442` chore(ci): 7 个轻量门禁合并为 2 组，削减排队槽位（作者 hbtykj）
  - `d9e3e66ca7` docs(ci): 同步门禁合并后的 job 名引用与悬空注释（作者 topmap163）
- **未推送**。按既定方案：本地解完、落可推送分支/diff，交作者身份推送或待明确授权后再推。

## 重构映射（第一层，已落地）

| main 旧 job | 并入新组 | 蓝本 step |
|---|---|---|
| connection-governance | gate-static-scan | g1–g13 |
| shellcheck | gate-static-scan | g14–g16（触发条件补回 `ops`，沿用 K69 口径） |
| error-silent-gate | gate-static-scan | err_handling / sf_selftest / sf_changed |
| code-quality | gate-static-scan | g17–g20 |
| permission-matrix-gate | gate-analyze | g1–g4 |
| menu-health-gate | gate-analyze | g5–g6 |
| api-audit-gate | gate-analyze | g7 |

job 数：main 43 → 删 7 旧 + 加 2 新组 = 38，差集核对无丢失、无误删。

## 第二层分叉口径（已拍板：以 main 为准）

main 在 #1814 已把 typecheck/mock-fallback、npm audit、表单值两门聚合进 `frontend-gate`；
#1771 蓝本仍将它们拆成三个独立 job。本次按 main 现状**保留在 frontend-gate 内**，
**未**引入 `frontend-typecheck` / `security-scan` / `web-form-value-gates` 独立 job，
也未从 frontend-gate 摘除对应步骤（避免双重执行）。

> 待作者复核：若重构意图是把 npm audit 拆成独立 `security-scan`、把 typecheck / 表单值门拆成独立 job，
> 需另起调整：从 frontend-gate 摘除对应步骤并在 quality-gate / ci-converge 的 needs、RESULTS、summary 补回引用。

## 本地静态校验（均通过）

- YAML `safe_load` 解析 OK；38 个 job
- 全部 `needs` 引用闭环（引用名均有 job 定义，无悬空）
- 新组汇总判定的 `steps.<id>.outcome` 闭环：gate-static-scan 23/23、gate-analyze 8/8
- 新组引用的 26 个脚本在仓库均存在，无缺失
- `changes` outputs 含 ops/permission/menu/api_audit，新组触发条件引用齐全
- `check-config-sources.cjs --check` rc=0（38 服务全一致）
- pre-commit：gitleaks / cargo-pkg-names / docs-path / no-prod-dsn-defaults 全绿

## 待办 / 风险

1. **身份**：两提交作者为 hbtykj / topmap163。推送宜由作者本人身份（pusher=作者，不触发「最新可评审 push 需重审」互锁）；若由 paulwy 侧代推，现有 APPROVED 可能失效需重审。
2. **新基线复跑**：旧基线 3 条 fail（Frontend Coverage runner shutdown、Quality Gate 上游取消传导、Rust Tests 容器/网络/长编译）定性为环境/传导型，非重构代码红；推上去后由新 CI 复跑定论。
3. 推送前在作者本机/授权环境补跑窄面门禁；`.github/workflows/` 只走 SSH push（`topems-push-as-author` 脚本强制 ssh 别名）。
