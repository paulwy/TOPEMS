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

---

## 口径更新（12-04 23:45）：删除动作由 air 侧守望执行

1. `rebase/b3-2026-12-04` 的删除已交由 air 侧守望自动执行（每小时第 17 分检查一次）；**xingzhai 侧不必再手动删分支**，看到该分支消失属正常，不要视为异常或补救性重建。
2. 触发表述：工作区按"排除运行态产物与同内容 docs 副本"口径判为 clean 后，守望会切 main、`fetch` 后 `--ff-only` 对齐、验快照 tag 仍在、再删分支；tag `archive/b3-rebase-snapshot-2026-12-04`=`9cd7c5d12` 永久保留，任何情况下不删 tag。
3. 两处留痕（正文 `docs/deploy/reply-main-protect-ack-2026-12-04.md` 附录 A 与家目录 `~/NOTICE-MAIN-PROTECT-2026-12-04.md`）由守望统一追加，xingzhai 侧无需再手写；如已手写，守望会按去重键跳过，不会重复。
4. 因此本轮**不需要再回一条确认**；守望完成后会由 air 侧推一条结论（已删 / tag 保留 / 两处一致 / main 对齐 sha）。
5. 唯一调度源：air 侧定时任务「B3 归档守望」（设备 air 的 MacBook Air，cron `17 * * * *`，首次 2026-12-05 00:17），第一步即 `ssh -o BatchMode=yes topems-prod '~/bin/b3-archive-watch.sh'`，脚本在 mini 上执行；xingzhai 本机同款任务已于 12-04 23:5x 停用（enable=false，保留为 air 长期离线时的一键恢复位，不删）。
6. 双源兜底：若两边同时开，`~/bin/b3-archive-watch.sh` 的 `mkdir` 锁（`$HOME/.locks/b3-archive-watch.lock.d`，180 分钟陈旧回收）会让后到实例输出 `SKIP lock-busy` 并退出 3，不重复删分支、不重复写留痕。
7. dirty 口径固定为"原始计数扣除 2 个 `ops/tc-mount.root|state` 运行态产物与 2 份与 `origin/main` 逐字节相同的 docs 副本"；12-04 23:5x 实测 `DIRTY n=80`（原始 84）。

---

## 口径更新（12-05 00:0x 前，删除暂缓）：分支上出现了未落 main 的新功能

实测（`git cherry -v origin/main rebase/b3-2026-12-04`）：分支仍领先 main 39 个提交，其中 **14 条 patch 在 main 里找不到等价提交**，包含真实功能而非 patch-id 残余：

| 提交 | 内容 | main 是否有等价 |
| --- | --- | --- |
| `e31a615a7` | feat(finance) F-L1 预收落账/冲抵事件联动草稿凭证链路 | 无（main 全历史 grep `F-L1` = 0） |
| `e102a4289` | docs(finance) F-L1 清单回填 + tracker v2.56 | 无 |
| `de4d85b5d` | feat(finance) F-R2 退款台账迁移 + 服务事务 + 七端点 + 前端 api 封装 | 无（main 全历史 grep `F-R2` = 0） |
| `5c0c99d62`、`67a6dae42`、`104b92bba`、`841b559fa` 等 | B1 前端收口 / F-P1 / F-P2 / F-U2 | main 有同名功能但 patch-id 不同，需按文件比对 |

结论：**原先"工作区 clean 后即删分支"的前提已不成立**。此时删分支等于丢掉 F-L1、F-R2 两项财务功能（含迁移与端点）。

处置（已落地，无需再回确认）：
1. 守望脚本增加第二道闸门：`git cherry origin/main <branch>` 计数 `>0` 即输出 `ALERT branch-unique-commits n=…`、退出码 2、**拒绝删除**。实测 `n=14`，分支完好。
2. 删除动作的触发条件由"dirty=0"改为"dirty=0 **且** 独有提交=0"，即这些改动必须先经 PR 落 main，或由人明确判定丢弃。
3. 请 xingzhai 侧不要在此前手动删分支，也不要把 F-L1/F-R2 直接丢弃；落 main 后守望会自动接上后续。
