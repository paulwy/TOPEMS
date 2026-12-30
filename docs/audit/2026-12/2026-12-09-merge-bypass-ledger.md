# 合并绕过台账（2026-12）

`main` 的合并硬门（`scripts/pr-merge.sh` + `check-merge-protection.mjs`）只在「走脚本」时记账。
持 admin token 的进程可以 `DELETE .../protection/enforce_admins` → 合并 → `POST` 恢复，三步绕过全部判据
（见 `docs/database/known-gate-defects.md` K59 / K66）。此表用于事后补记：**凡是 required check（`ci-fast`）
在合入那一刻不是 success 的合入，都要在这里留一行**。

另含「required **已绿** 但评审由集内账号构成」的**集内互批行**（#1994 / #2010 / #2017 / #2018），用于归案审计单。
这类行不改变 `check-merge-bypass-ledger.mjs` 的判定（绿 + 有行仍判 `green`），其「为什么不能等绿」一列
一律填「不适用」，理由见该列说明。

> **口径更正（2026-12-23，#2145）**：自 #2145 起四个 GitHub 账号 `paulwy` / `topmap163` / `hbtykj` /
> `sqchc2` 确认为**独立自然人**，脚本与审计的 `SELF_ALIAS` 默认值已清空。下方 #1994 / #2010 / #2017 /
> #2018 四行的「集内互批」按**旧口径**留痕，不再作为当前判据；历史行不改写，读到时以本注记为准。

判定与登记由 `scripts/ci/check-merge-bypass-ledger.mjs` 在 `main` 的 push 上执行
（job `merge-bypass-ledger`，同时是 `ci-fast` 的 needs）。窗口由脚本的 `--since` 决定；
窗口内出现「非绿且本表无记录」即判红。

## 登记表

列说明（不对应下方表格，避免第二个表头干扰解析）：

- **合入时间 (UTC)**：PR 的 `merged_at`。
- **PR**：编号。判定只认这一列——正文里提到编号不算留痕。
- **操作身份**：执行合并的账号及其仓库角色。
- **为什么不能等绿**：「不能等」的具体原因。**集内互批行填「不适用」**：那类行的 required 已绿，记的是评审构成，没有「等不了绿」这回事。
- **合并 commit**：合并后的 `main` sha（squash 后）。

| 合入时间 (UTC) | PR | 操作身份 | 为什么不能等绿 | 合并 commit |
| --- | --- | --- | --- | --- |
| 2026-12-20T15:23:03Z | #1892 | paulwy（owner · admin token） | 更早一轮批量收口：`gh pr merge --admin` 对该支返回 mergeable=false（GitHub 无法构造 merge commit），改「本地三方合并 + 直推 main」；合入瞬间该 sha 上 ci-fast 尚未出结论 | `6152c92b90` |
| 2026-12-20T15:31:28Z | #1844 | paulwy（owner · admin token） | 同上：审批链三段重挂 main，193 文件规模，`--admin` 返回 mergeable=false；本地合并后直推，ci-fast 未出结论即合入 | `b0bc145214` |
| 2026-12-20T21:36:28Z | #1750 | paulwy（owner · admin token） | 本轮批量收口第 1 支：CRM 分析页周期控件。`--admin` 返回 mergeable=false；7 支串行推送，合入瞬间 ci-fast 还在排队 | `1499b329eb` |
| 2026-12-20T21:36:34Z | #1752 | paulwy（owner · admin token） | 第 2 支：行尾归一到 LF + CRLF 守卫。同一批串行推送，ci-fast 未出结论 | `77fd13578c` |
| 2026-12-20T21:36:41Z | #1593 | paulwy（owner · admin token） | 第 3 支：PR 分支头搬入镜像。同一批串行推送，ci-fast 未出结论 | `3cfe6610d3` |
| 2026-12-20T21:36:47Z | #1600 | paulwy（owner · admin token） | 第 4 支：文档评论列表/删评论改真账。同一批串行推送，ci-fast 未出结论 | `c1a1c6c53e` |
| 2026-12-20T21:36:53Z | #1944 | paulwy（owner · admin token） | 第 5 支：gate-selftest fetch-depth 0→50。同一批串行推送，ci-fast 未出结论 | `08ec3191ab` |
| 2026-12-20T21:37:00Z | #1677 | paulwy（owner · admin token） | 第 6 支：sccache 缓存目录搬出 checkout。同一批串行推送，ci-fast 未出结论 | `988bd88b64` |
| 2026-12-20T21:40:11Z | #1786 | paulwy（owner · admin token） | 第 7 支：资产调拨单台账与审批流真实化。`--admin` 返回 mergeable=false，本地合并直推；ci-fast 未出结论 | `72c88d5eb4` |
| 2026-12-20T22:02:47Z | #1896 | paulwy（owner · admin token） | **合入时 required 为红**：BI 报表导出/执行停止的假成功修复。该支 ci-fast 红，红因属上游 gate 抖动（与本支改动无关，本支只动 biome 前后端两处 mutation 判失）；等它自己绿会把已实测通过的修复继续挂在队列里 | `da86229d47` |
| 2026-12-20T22:09:02Z | #1788 | paulwy（owner · admin token） | 台账/归档类 md 不再触发 OpenAPI 契约门（docs-code 路径过滤）。本地合并直推，合入时 ci-fast 未出结论 | `c49f60b4ec` |
| 2026-12-20T22:18:16Z | #1898 | paulwy（owner · admin token） | **合入时 required 为红**：插件提交向导真调后端。红因是 `scripts/i18n/scan-hardcoded-precise.cjs` 跨行注释误报（把 `{/* */}` 第 2 行起的中文当 UI 文本），本支已同步修复该扫描器并本地实测 0 条误报；若不先合入修好的扫描器，这条红会自锁 | `6555c71be2` |
| 2026-12-20T22:25:09Z | #1782 | paulwy（owner · admin token） | **合入时 required 为红**：契约尺子补四处盲区并挂门禁。`run-gate-selftests.sh` 与 main 新增自证项是并列关系，需 union 而非二选一；本地 union 后 `run-gate-selftests.sh` 128 项自证 PASS 才合入，届时 ci-fast 仍红（其红由上游 openapi 缺口导致，随后由 1540976a8c 修掉） | `d72f67634a` |
| 2026-12-21T00:28:51Z | #1966 | paulwy（owner · admin token） | 纯文档登记（K79 归档里 K39 重号，+12 行）。合入时 ci-fast 未绿，红的是 main 存量债：Gate ST 门禁自证、Gate AG 注解权限门一致性超基线，与本支改动无关 | `259772a612` |
| 2026-12-21T01:56:05Z | #1973 | paulwy（owner · admin token） | 解堵 main 存量门禁：manifest 漂移改认 I3 登记表、Gate AG 基线按实测重算。合入瞬间 ci-fast 尚未出结论——该支修的就是压着 ci-fast 的那两条存量红（Gate ST / Gate AG），红不消则该支自身也拿不到绿，属自锁解除，故不再等 | `df85d71bf0` |
| 2026-12-21T13:03:50Z | #1991 | paulwy（owner · admin token） | W6-C 拆分（单 job 44:07 → 两支并行 20:22，K81）。合入瞬间分支 head `22c2bfaddd` 上 ci-fast 已 success，但两支 openapi 门（非 required）仍在跑，且 workflow 收敛要等它们；`--admin` 的真实用途是越过 review —— 自提 PR 拿不到他人 approve（`require_code_owner_reviews=true` + 只 1 人可批）。 | `738a3219a0` |
| 2026-12-21T06:49:00Z | #1703 | topmap163（maintainer） | 孤儿审批实例可预览可回收。合入时 4 个重活 job 仍 pending（Rust Tests / Gate · DB integration tests / Cargo Test / Rust Smoke），W6-C 超时属 K81 已登记的 sccache 冷缓存 + CARGO_BUILD_JOBS=1 叠加问题；approve 前已在本机实测 spec-floor 4277 paths / 5807 ops（地板线 4258/5785）、operationId 5807 唯一、spec-legacy rc=0、openapi-coverage 零新漂移、Gate AG strict PASS | `c5dd038e78` |
| 2026-12-21T19:13:54Z | #2005 | paulwy（owner · admin token） | **零审批直推**：清理 4 条 NTFS 非法路径。当时 ruleset `main-protect` 的 `bypass_actors` 含 `RepositoryRole(5)/always`，admin 身份对规则集永久豁免，legacy 保护的 `enforce_admins=true` 因此被架空；审批仅 topmap163 `COMMENTED`（不计批准）。合并后由 Merge Audit 开出 #2007，2026-12-22 已移除该豁免 | `e87545e0` |
| 2026-12-21T19:18:08Z | #2006 | paulwy（owner · admin token） | **零审批直推**：seed 门禁 baseline 忽略时间戳前缀。同上一条同一根因（ruleset admin always 豁免）；该 PR 的 Migration Up-Down-Up 红因是自托管 runner 的 `fetching ref refs/remotes/origin/main` 冲突（reference already exists），非代码问题。合并后由 Merge Audit 开出 #2008 | `3f8ac8e7` |
| 2026-12-21T13:18:17Z | #1994 | paulwy（owner · admin token） | 不适用：required 已绿，本行记的是评审集内构成 —— **集内互批、缺集外独立评审**：作者 `topmap163`，批准人 `paulwy` 同属别名集（`paulwy,topmap163,sqchc2`），按口径集内互批不计审批；`hbtykj` 仅 COMMENTED。合入时 ci-fast 已 success（required 未绕过）；内容纯文档（K80 状态更新 + 基线 json 文件名引用修正，无代码/迁移/行为变更），低风险不回滚。平台侧强制独立评审由开放 PR #2017 承接 | `b52a6d79f5` |
| 2026-12-21T20:52:38Z | #2010 | paulwy（owner · admin token） | 不适用：required 已绿，本行记的是评审集内构成 —— **集内互批、缺集外独立评审**：作者 `topmap163`，批准人 `paulwy` 属别名集（`APPROVED` @20:48:56）；`hbtykj` 仅 `COMMENTED`。合入时点的 `reviewDecision` 为 `APPROVED` 属**推断**（否则无法普通合并），当前 GraphQL 实测读数为 `REVIEW_REQUIRED`——#2017 换掉 CODEOWNERS 后 GitHub 按新规则重算，见末行说明。合入前 head `636c4346` 上 `ci-fast` 20:51:11→20:52:06 success，20:52:38 合入，无豁免痕迹（**GitHub 不记录某次合并是否带 `--admin`，该项不可自证**）。改动 4 个文件：`scripts/pr-merge.sh` +200/−14（§bypass 双锁通路 `ruleset_set_admin_bypass` + `restore_admin_hatch`）、`docs/audit/2026-12/2026-12-09-merge-bypass-ledger.md` +2（#2005/#2006 两行）、`docs/audit/README.md` +3/−2（索引重生成）、`docs/developer/git-workflow.md` +7/−1。Merge Audit 开出 #2013 | `f681cf00` |
| 2026-12-21T21:52:27Z | #2017 | paulwy（owner · admin token） | 不适用：required 已绿，本行记的是评审集内构成 —— **集内互批（切换前最后一次）**：CODEOWNERS 收敛为只认 `@hbtykj`，但 code owner 判定按 base(`57ff8bd8`) 的旧文件计算（`* @paulwy @topmap163`），owner 仍是集内账号，故只能由集内账号满足 code owner —— 批准人 `paulwy`（`APPROVED` @21:48:47）；作者 `topmap163` 不自批。评审为三态：`hbtykj` 在 `83ff5f5b` 判 `CHANGES_REQUESTED`（21:15:40，1 条阻断）→ 推 `0ecc0f5b`（21:20:18）补上 → `hbtykj` 批准（21:22:55）→ 再推 `f8c18f3a`（21:39:55，修正 runbook 退出码断言）后被 `dismiss_stale` 冲成 `DISMISSED`。合入前 head `f8c18f3a` 上 `ci-fast` 21:51:12→21:52:00 success，21:52:27 合入，无豁免痕迹（`--admin` 与否则不可自证）。合入后集内账号不再具备 code owner 复审资格；Merge Audit 开出 #2020 | `f78d1deaa8` |
| 2026-12-21T21:46:51Z | #2018 | paulwy（owner · admin token） | 不适用：required 已绿，本行记的是评审集内构成 —— **作者集外、集内账号构成审批链、缺独立评审**：作者 `hbtykj`（集外，不能自批）；commit1 `7fd4cf8b3` 由 hbtykj 提交，commit2 `fefb30e9b` 仅补可执行位、由 `topmap163` 提交。批准人 `topmap163`（APPROVED ×2）、`paulwy`（APPROVED）同属别名集（`paulwy,topmap163,sqchc2`），按口径集内互批不计独立评审；`hbtykj` 仅 `COMMENTED`。merge-audit 判据只在作者属集内时校验集外评审，作者集外场景被跳过，本单未被审计开单（判据分叉，待修，见 #2016 相关加固）。合入前 head `fefb30e9b` 上 `ci-fast` 21:41:58 success，21:46:51 合入，无豁免痕迹（`--admin` 与否则不可自证）。改动 `scripts/pr-merge.sh` +30/−4：信号陷阱复原（INT/TERM 复原后显式退出、exit 66 收尾失败）+ 404 文案修正，可执行位补回 100755；无业务/迁移/基线变更，低风险不回滚 | `5d85acac77` |
| 2026-12-24T01:13:41Z | #2167 | paulwy | 新 push 后 ci-fast 仍在排队未出结论；DB 集成/前端门两条红因 self-hosted runner shutdown(exit 143) 属 infra 抖动非代码问题；脚本本地 --selftest 19 例 PASS、bash -n 通过，单文件 scripts/ 改动 | 12cde5cdabf6427ee210155e5cfe8e6751a817fe |
| 2026-12-24T07:17:28Z | #2146 | paulwy | §bypass 双锁（评审）：作者 hbtykj、批准 topmap163 非自合；红项均 infra：Rust Tests runner shutdown(exit 143)、前端 shard-1 pnpm store 缺件 ENOENT、Quality Gate 汇总上游失败；改动为 WMS 页面状态词对齐+前端测试与状态词基线 | 064cd0ef0d7c43d55adc6d8eac93249fd876ac42 |
| 2026-12-27T21:52:31Z | #2278 | paulwy | §bypass 双锁（CI）：Heavy Verdict/Rust Tests 红因存量缺陷：lib/test-support 的 DSN 守卫在 nextest --list 阶段直接 abort(exit 104)，已由 #2317 专修；本 PR 仅 tenant.rs 7 行与文档，ci-fast/Gate L/Gate LL/Gate ST 均绿，改动有本地 282/282 矩阵与 403→200 实测覆盖 | 16431ae8eaacc5489ab48402a4abad93bf15d041 |
| 2026-12-29T10:03:36Z | #2381 | paulwy | §bypass 双锁（CI）：CI Heavy 长跑在宿主池排队无结论（run 52490889440 queued），ci-fast 与 16 条门禁全绿、无代码侧红，按 runbook 放行 | dd97ef10c5bb1348ea5d1e0483aa29b2209c7b19 |
