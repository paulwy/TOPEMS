# 合并绕过台账（2026-12）

`main` 的合并硬门（`scripts/pr-merge.sh` + `check-merge-protection.mjs`）只在「走脚本」时记账。
持 admin token 的进程可以 `DELETE .../protection/enforce_admins` → 合并 → `POST` 恢复，三步绕过全部判据
（见 `docs/database/known-gate-defects.md` K59 / K66）。此表用于事后补记：**凡是 required check（`ci-fast`）
在合入那一刻不是 success 的合入，都要在这里留一行**。

判定与登记由 `scripts/ci/check-merge-bypass-ledger.mjs` 在 `main` 的 push 上执行
（job `merge-bypass-ledger`，同时是 `ci-fast` 的 needs）。窗口由脚本的 `--since` 决定；
窗口内出现「非绿且本表无记录」即判红。

## 登记表

| 合入时间 (UTC) | PR | 操作身份 | 为什么不能等绿 | 合并 commit |
| --- | --- | --- | --- | --- |