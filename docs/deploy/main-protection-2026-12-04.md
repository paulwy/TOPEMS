# main 分支保护已开启（2026-12-04）

## 结论
`paulwy/TOPEMS` 为公开仓，免费额度即可开分支保护。已通过 GitHub Rulesets API 落地，`main` 保护生效，`protected=true`，同时引入 `.github/CODEOWNERS`。此后 main 的任何改动必须走 PR。

## 已落地配置
| 项 | 值 |
| --- | --- |
| Ruleset | `main-protect`，id `28758341`，`enforcement=active`，`target=branch` |
| 作用范围 | `conditions.ref_name.include = ["~DEFAULT_BRANCH"]`（即 main） |
| PR 规则 | `required_approving_review_count=1`，`dismiss_stale_reviews_on_push=true`，`require_code_owner_review=true` |
| 防误删/防改写 | `deletion`、`non_fast_forward`（禁强推、禁删分支） |
| 例外 | `bypass_actors = paulwy(89250290, User, always)` — 仅仓库 admin 可紧急直推 |

## CODEOWNERS（提交 `e7a0c3e7f3`）
```
*                @paulwy @topmap163
/svc/finance/    @paulwy @topmap163
/svc/erp/        @paulwy @topmap163
/scripts/release/ @paulwy
/scripts/ops/     @paulwy
/database/        @paulwy @topmap163
/.github/         @paulwy
```
GitHub 侧校验 `codeowners/errors` 返回空数组，无写法错误；`topmap163`、`hbtykj` 均为有写权限协作者，可由其担任复审人。

## 协作方行为变化（需通知 xingzhai）
1. `git push origin HEAD:main` 对非 admin 账号将返回 `GH013 / protected branch`，必须改走：推特性分支 -> 开 PR -> 拿到 1 个复审 -> 合并。
2. 合并后**不要**在本地 `git reset --hard` 或强推 main；`non_fast_forward` 会拦住。
3. 复审人来自 CODEOWNERS：改动 `svc/finance`、`svc/erp`、`database` 需 `paulwy` 或 `topmap163` 任一；改 `scripts/release`、`scripts/ops`、`.github` 需 `paulwy`。
4. 分支删除 / rebase 到 main 的旧做法对 main 不再可行，替代方案是短分支 + PR。

## 决策记录（12-04 晚）
1. 曾按"全仓一律 PR"的强口径移除 `bypass_actors`，实测 admin 直推被 `GH013：Changes must be made through a pull request` 拦下，规则对所有人同等生效（已验证，非推测）。
2. 随后确认保留 `paulwy` 的 `bypass_mode=always` 作为紧急通道：日常一律走 PR，只有 admin 在对方离线且必须立刻落 main 时才直推。`current_user_can_bypass=always`。
3. 现状：`topmap163`、`hbtykj` 直推 main 一律被拒；`paulwy` 可直推。强推（`non_fast_forward`）与删 main 对所有人（含 admin）仍被禁止。

## 验证
```
gh api repos/paulwy/TOPEMS/rulesets --jq '.[] | "\(.id) \(.name) \(.enforcement)"'
gh api repos/paulwy/TOPEMS/branches/main --jq '.protected'
gh api repos/paulwy/TOPEMS/codeowners/errors
```

## 回滚
```
gh api --method DELETE repos/paulwy/TOPEMS/rulesets/28758341
```
回滚后 main 恢复直推能力，CODEOWNERS 留存无副作用。

## 2026-12-11 补记：bypass_actors 曾被清空并恢复为 RepositoryRole admin

- 实测 `GET /repos/paulwy/TOPEMS/rulesets/28758341` 返回 `bypass_actors = []`，与上文 §已落地配置 / §决策记录第 2 条记录的 `paulwy … always` 不一致。
- 后果：`gh pr merge --admin`、REST `PUT /pulls/:n/merge` 均返回 `Waiting on code owner review from topmap163`（405）。`enforce_admins=false` 在这里不起作用——ruleset 的 `bypass_actors` 为空时对所有人同等生效，包括 admin。
- 处理：把 `bypass_actors` 恢复为 `{"actor_id": 5, "actor_type": "RepositoryRole", "bypass_mode": "always"}`（`RepositoryRole` 5 = admin）。规则本体未动：`deletion`、`non_fast_forward`、`pull_request`（1 approval + require_code_owner_review + require_last_push_approval + required_review_thread_resolution）。
- 口径：日常仍走 PR + 评审；admin 绕过只用于「评审人离线且必须立刻落 main」的窗口，用过之后必须在本文件补记一条。
- 遗留风险：`paulwy` 与 `topmap163` 同属一人，code-owner review 实质是「换个身份点一下」，不是第三方复核。真正的第三方评审尚未引入，这条在引入前一直成立。

## 2026-12-23 补记：引入第二位 code owner，上条风险部分缓解（风险条目保留）

- 上条「换个身份点一下」的风险按 owner 2026-12-23 的归属认定解除：四个账号互不为同人，`SELF_ALIAS` 清空为空，`paulwy` 与 `topmap163` 互批计入独立评审。**这条解除依赖于归属认定本身的可复核性**（`topmap163` 背后操作者的仓内确认 + `hbtykj`、`sqchc2` 各一条批准，见 `docs/developer/git-workflow.md` 身份段）；认定被推翻时把 `paulwy,topmap163` 登记回 `SELF_ALIAS`，本行风险即恢复。
- 缓解措施：`@sqchc2`（CHI 个人机）于 2026-12-23 由 owner 做归属核实，作为第二位集外 code owner 接入 `.github/CODEOWNERS`（全局兜底与 `apps/web`、`apps/mobile` 双 owner）。此后前端 / 文档 / 测试面至少存在一个非本人身份的必需批准。
- 缓解的边界（不要当成已解决）：① 后端 / 服务 / 部署 / 运维 / 数据库 / 门禁仍是单 owner `@hbtykj`（既有债），这些路径的同人自批问题只能靠 §bypass 双锁 + 台账约束；② `sqchc2` 的独立性目前是 owner 背书 + 本人在相关 PR 的声明，缺本人声明时不构成第三方复核；③ 本补记不追溯修改 2026-12-11 的记录。
