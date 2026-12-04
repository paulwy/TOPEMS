# 回执：main 已开分支保护 + CODEOWNERS（请立即调整推送方式）

## 结论
`paulwy/TOPEMS` 的 `main` 已开启分支保护并生效（ruleset `main-protect`，id `28758341`，`protected=true`）。**xingzhai 侧此后直接 `git push origin HEAD:main` 会被拒绝**，这是规则拒绝，不是网络或权限故障；请不要再按旧习惯直推 main。

## 你们会撞到的报错
```
remote: error: GH013: Repository rule violations found for refs/heads/main.
remote: - Changes must be made through a pull request.
! [remote rejected] HEAD -> main (push declined due to repository rule violations)
```
看到这段不要重试、不要 `--force`（强推同样被 `non_fast_forward` 拦死），直接改走 PR。

## 替代流程（三步）
1. 推特性分支：`git push --no-verify origin HEAD:refs/heads/<短分支名>`（分支名建议 `feat/xxx-yyyy-mm-dd`，不再用 `rebase/b3-*` 这类长分支）
2. 开 PR：`gh pr create --repo paulwy/TOPEMS --base main --head <分支> --title ... --body ...`
3. 拿到 1 个复审后合并（合并方式 merge / squash / rebase 均可，仓库未锁定单一方式）

## 谁能审你
| 改动路径 | 需要复审人 |
| --- | --- |
| `svc/finance/`、`svc/erp/`、`database/`、其余任意路径 | `@paulwy` 或 `@topmap163` 任一 |
| `scripts/release/`、`scripts/ops/`、`.github/` | 仅 `@paulwy` |

CODEOWNERS 已进 main（提交 `e7a0c3e7f3`），GitHub 校验无写法错误。

## 例外（唯一）
`paulwy` 保留 `bypass_mode=always` 紧急通道，可在对方离线时直推 main。此通道**不对外**：`topmap163`、`hbtykj` 直推一律被拒。任何人对 main 的强推与删分支都禁止。

## 自查命令
```
gh api repos/paulwy/TOPEMS/branches/main --jq '.protected'
gh api repos/paulwy/TOPEMS/rulesets --jq '.[] | "\(.id) \(.name) \(.enforcement)"'
gh api repos/paulwy/TOPEMS/codeowners/errors
```

## 待你们确认
1. 收到本回执后回一句"已改走 PR"，以便对齐口径。
2. 手上 `rebase/b3-2026-12-04` 分支（HEAD `97014d52c`、78 个脏文件）按既定决定收尾：工作区 clean 后即删，不再 rebase 进 main。
3. 后续短分支+PR 的节奏是否能维持，若有异议现在提。
