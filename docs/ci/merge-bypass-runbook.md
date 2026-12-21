# §bypass 双锁 runbook（合并豁免怎么开、怎么关、怎么记）

触发场景：`ci-fast` 绿但 `require_code_owner_reviews` 卡住（CODEOWNERS 只有集外账号 @hbtykj，
作者本人批准不计入），或基础设施阻塞导致 required 长时间拿不到结论。

- **谁有权限**：仓库 admin 为 `paulwy`（owner 身份，token 与 `topmap163` 不同源）。本机协作账号
  `topmap163` 有 push、无 admin，读 `GET /branches/main/protection` 会 404 —— 404 不等于没有保护，
  required 只有 `ci-fast`，用 `GET /branches/main` 可读到（见 K81）。
- **怎么开**：`TOPEMS_MERGE_BYPASS="原因（≥10 字）" TOPEMS_ALLOW_RULESET_BYPASS=1 \
  scripts/pr-merge.sh <PR号> --admin`。三个条件缺一不可：显式开关、作者 ≠ 当前 token 用户、
  脚本自己临时关 `enforce_admins` 并把规则集 `bypass_actors` 写回快照。
- **怎么关**：脚本 `restore_admin_hatch` 挂在 `trap ... EXIT INT TERM` 上，正常结束与被中断
  （INT/TERM）两条路径都会复原；**复原失败以 66 退出**（这是唯一需要在事故里关心的退出码），
  其余路径不额外改写退出码，所以看到任何非 0 都先核对 `enforce_admins` 是否为 true、
  `bypass_actors` 是否回到快照，再继续任何合并。
- **怎么记**：在 `docs/audit/<年-月>/<日期>-merge-bypass-ledger.md` 的表格补一行，字段为
  `合入时间(UTC) | PR | 操作身份 | 为什么不能等绿 | 合并 commit`；`scripts/ci/check-merge-bypass-ledger.mjs`
  在 main push 上按 48 小时窗口校验「required 非绿且无记录」即判红（它是 `ci-fast` 的 needs）。
