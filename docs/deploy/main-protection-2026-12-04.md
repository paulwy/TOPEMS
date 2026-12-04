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
| 例外 | `bypass_actors = []`（12-04 23:20 按决定移除）——**admin 也不再例外**，`current_user_can_bypass=never` |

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

> 12-04 23:20 已移除 admin 直推豁免：main 对所有人一律走 PR，紧急修复同样需要 1 个复审。
1. `git push origin HEAD:main` 对**所有人**（含仓库 admin `paulwy`）都将返回 `GH013 / protected branch`，必须改走：推特性分支 -> 开 PR -> 拿到 1 个复审 -> 合并。
2. 合并后**不要**在本地 `git reset --hard` 或强推 main；`non_fast_forward` 会拦住。
3. 复审人来自 CODEOWNERS：改动 `svc/finance`、`svc/erp`、`database` 需 `paulwy` 或 `topmap163` 任一；改 `scripts/release`、`scripts/ops`、`.github` 需 `paulwy`。
4. 分支删除 / rebase 到 main 的旧做法对 main 不再可行，替代方案是短分支 + PR。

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
