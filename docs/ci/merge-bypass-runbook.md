# §bypass 双锁 runbook（合并豁免怎么开、怎么关、怎么记）

触发场景：`ci-fast` 绿但 `require_code_owner_reviews` 卡住（CODEOWNERS 按路径登记 owner：后端 / 服务 / 部署 / 运维 / 数据库 / 门禁为 `@hbtykj`，前端与兜底为 `@hbtykj @sqchc2`；作者本人批准不计入），或基础设施阻塞导致 required 长时间拿不到结论。

- **谁有权限**：仓库 admin 为 `paulwy`（owner 身份）。`paulwy` 与 `topmap163` 是同一个人在本机的两个账号（token 不同但同属一人，互批不计审批，见 `docs/developer/git-workflow.md` 身份段）。本机协作账号
  `topmap163` 有 push、无 admin，读 `GET /branches/main/protection` 会 404 —— 404 不等于没有保护，
  required 只有 `ci-fast`，用 `GET /branches/main` 可读到（见 K81）。
- **怎么开**：`TOPEMS_MERGE_BYPASS="原因（≥10 字）" TOPEMS_ALLOW_RULESET_BYPASS=1 \
  scripts/pr-merge.sh <PR号> --admin`。三个条件缺一不可：显式开关、作者 ≠ 当前 token 用户、
  脚本自己临时关 `enforce_admins` 并把规则集 `bypass_actors` 写回快照。
- **怎么关**：`restore_admin_hatch` 只挂 `trap ... EXIT`；INT/TERM 走 `admin_hatch_abort` —— 先复原、
  再显式退出（**130=INT / 143=TERM**），避免「豁免已撤却继续合并」的假台账行（#2018 起）。
  **复原失败统一 66**。**看到 130/143 只说明脚本已复原权限并停止，不等于没合上**：`gh pr merge` 在
  脚本中段执行，此后到进程结束前收到信号同样是 130/143。所以任何非 0 退出码之后，都先回查
  `gh pr view <PR号> --json state,mergedAt` 判断是否已合，再核对 `enforce_admins` 是否为 true、
  `bypass_actors` 是否回到开跑前快照（66 必查；130/143 也要查，因为合并可能已经提交）。
- **137（SIGKILL）没人替你收尾**：`kill -9`、OOM killer、宿主重启、容器被销毁都会直接杀进程，
  `trap` 一行都不执行，`enforce_admins` 可能仍是 `false`、规则集 `bypass_actors` 还带着临时豁免
  （`[{"actor_id":5,"actor_type":"RepositoryRole","bypass_mode":"always"}]`），终端上只剩 `137`（128+9）。
  **137 也不等于没合上**——`gh pr merge` 在脚本中段，被杀之前合并可能已经提交。人工按这个顺序查
  （都要 admin 身份，`topmap163` 没有）：
  1. `gh pr view <PR号> --json state,mergedAt`：已合就按「怎么记」把台账补齐并提交（被杀时那行台账
     已落盘但没提交）。
  2. `gh api repos/paulwy/TOPEMS/branches/main/protection --jq '.enforce_admins.enabled'` 应为 `true`；
     为 `false` 就补回：`gh api -X POST repos/paulwy/TOPEMS/branches/main/protection/enforce_admins`。
  3. `gh api repos/paulwy/TOPEMS/rulesets --jq '.[]|select(.name=="main-protect").id'` 取到规则集 id 后
     `gh api repos/paulwy/TOPEMS/rulesets/<id> --jq '.bypass_actors'` 应为 `[]`；非空就按开跑前快照
     PUT 回去：`gh api -X PUT repos/paulwy/TOPEMS/rulesets/<id> --input <回填后的 JSON>`。
  脚本的自动复原只覆盖 EXIT / INT / TERM，SIGKILL 不在其列，所以这条只能人工兜。
- **怎么记**：在 `docs/audit/<年-月>/<日期>-merge-bypass-ledger.md` 的表格补一行，字段为
  `合入时间(UTC) | PR | 操作身份 | 为什么不能等绿 | 合并 commit`；`scripts/ci/check-merge-bypass-ledger.mjs`
  在 main push 上按 48 小时窗口校验「required 非绿且无记录」即判红（它是 `ci-fast` 的 needs）。
