# 并发会话目录隔离（git worktree，2026-12-01）

> 目的：终止「两个会话在同一工作树里各自 `pull --rebase` + `push`」造成的提交被吞、ref 锁竞态。
> 做法：治理线搬到独立工作树，物理上不再共享 HEAD / index。

## 1. 为什么必须隔离

同一工作树内，`git pull --rebase origin main` 会把 HEAD 重置到 `origin/main` 再重放「本分支」的提交。
对另一个会话而言，它的未推送提交就不在「本分支」里了 —— 直接被丢弃（已在 2026-12-01 发生过：

- `848df6ddb` 被并行会话 rebase 吞掉，靠 `git reflog` + `git cherry-pick` 恢复，重建为 `b41f7be66`；
- 其后 `7e34a5660`、`77a1fe6fe`、`f14278c5d`、`a603e4836` 四次提交都要靠对方 rebase 才落地，本侧 `git push` 连续收到
  `cannot lock ref 'refs/heads/main'` / `failed to push some refs`。

worktree 隔离后，两棵树有各自独立的 `HEAD`、`index`、工作区；共享的只有对象库和 refs（这是 git 的设计，安全）。

## 2. 分工表

| 路径 | 分支 | 职责 | 禁止 |
|---|---|---|---|
| `/Users/xingzhai/TOPEMS` | `main` | 并行会话业务线（dp1 数值格式化、T95–T99 scm/pm）、本机 launchd（server 8099、巡检）、生产部署 | — |
| `/Users/xingzhai/TOPEMS/.worktrees/gov` | `gov/audit` | 治理线：门禁脚本（`scripts/ci/*`）、审计报告（`docs/audit/*`）、运维约定（`docs/ops/*`）、架构文档 | 改 `apps/web/src/components/**` 业务组件、在主树里 rebase/push |

边界口径：**谁改业务代码谁在主树**；治理线只碰脚本与文档，需要动业务代码时先在主树由业务线改完、`origin/main` 拉下来再继续。

## 3. 落点与配置清单

落点遵循 `ops-workspace-and-build-cache-convention-2026-11-27.md` §2「并行开发工作树 → `<repo>/.worktrees/<name>`」，
**不放 `$HOME` 根**（本次最初建在 `~/TOPEMS-gov`，按规范已 `git worktree move` 纠正）。

| 项 | 做法 | 说明 |
|---|---|---|
| 建树 | `git worktree add -b gov/audit .worktrees/gov origin/main` | `.worktrees/` 已在 `.gitignore:82` |
| 本地 env | `cp -p .env apps/web/.env.local config/standalone.env deploy/docker/.env` | 四个文件均被 gitignore，不进版本库；权限保持 600 |
| JS 依赖 | `pnpm install --offline --frozen-lockfile` | 13.6 s，store 共享 `~/Library/pnpm/store/v3`；占用 1.7 G，其中大部分是指向 store 的符号链接 |
| 移动后是否要重装 | **不需要** | `node_modules/.modules.yaml` 的 `virtualStoreDir: .pnpm` 是相对路径，`worktree move` 后 `pnpm install --frozen-lockfile` 3.3 s 复核通过 |
| git hooks | 不做任何操作 | hooks 在 common dir（`TOPEMS/.git/hooks`），两树天然共享同一套 pre-commit / pre-push |
| cargo target | **不预建** | 治理线默认不编译 Rust；确需编译时显式 `CARGO_TARGET_DIR=~/.cache/topems/target-gov`，收尾 `scripts/clean_target.sh --auto` 兜底。不共享主树 `target`（54 G，cargo 有 build lock，会让两树互相等待） |
| ops 日志 / launchd | 只在主树 | `ops/patrol/*.log` 与 `com.topems.patrol-migration-drift` 都按主树路径写，新树不启动任何 launchd |

## 4. 提交与合并流程（治理线 → main）

```bash
cd /Users/xingzhai/TOPEMS/.worktrees/gov
git fetch origin main
git rebase origin/main          # 只在 gov 树里 rebase，不碰主树
git log --oneline origin/main..HEAD   # 确认本线提交都在

# 二选一
git push origin gov/audit             # 留分支 + PR，最稳
git push origin gov/audit:main        # 直接进 main；推送前必须再 fetch 确认 origin/main 未前进
```

- **禁止** `git push --force origin main`；**禁止**在 gov 树里 `git checkout main` 后操作（那是主树的引用）。
- push 带钩子（50 条门禁），失败先读日志；`--no-verify` 仍只允许 `sqlx-cache-freshness` 场景。
- 若 `gov/audit:main` 被拒（`non-fast-forward`），说明业务线刚推进了 main —— 重新 `fetch + rebase`，不要 force。

## 5. 校验口径

```bash
git -C /Users/xingzhai/TOPEMS worktree list        # 期望恰好 2 行：TOPEMS(main) + .worktrees/gov(gov/audit)
ls -d ~/TOPEMS-* 2>/dev/null                        # 期望空（之前误建的 ~/TOPEMS-gov 已移走）
```

新树最小自检（均应为 rc=0）：

```bash
cd /Users/xingzhai/TOPEMS/.worktrees/gov
node scripts/check-design-tokens.mjs --gate
node scripts/audit-status-vocabulary.mjs --gate
TOPEMS_AUDIT_DSN="dbname=topems_prod" python3 scripts/ci/check-migration-order.py
```

2026-12-01 实测：三条全 PASS（design-tokens 偏差 0 / status-vocab 前端 495 后端 453 / 磁盘 976 版本、账本 985 条、待应用 0）。

## 6. 回收

```bash
cd /Users/xingzhai/TOPEMS
git worktree remove .worktrees/gov      # 有未提交改动会拒绝，先确认/提交
git worktree prune
```

回收即释放 1.9 G（`node_modules` 1.7 G + 工作区源码）。pnpm store 不动。
