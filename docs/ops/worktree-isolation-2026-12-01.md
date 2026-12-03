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
| `/Users/xingzhai/TOPEMS` | 随当前业务线 owner（**不固定 main**） | 业务线主工作树：并行会话按自己的 feature 分支 checkout、改业务代码；本机 launchd（server 8099、巡检）与 `ops/patrol/*.log` 按该路径写 | 非该分支 owner 在此提交、rebase、checkout 切分支 |
| `/Users/xingzhai/TOPEMS/.worktrees/gov` | `gov/audit` | 治理线：门禁脚本（`scripts/ci/*`）、审计报告（`docs/audit/*`）、运维约定（`docs/ops/*`）、架构文档 | 改 `apps/web/src/components/**` 业务组件、在主树里 rebase/push |
| `/Users/xingzhai/TOPEMS/.worktrees/release` | `release/main`（track `origin/main`） | 发布线：只做 `fetch` + 对齐 `origin/main` + release 构建 + `build-prod-mac.sh deploy` + 端点实测 | 在树里改任何源码/迁移；把未进 main 的改动带进构建 |

边界口径（2026-12-03 修订）：**主树只归当前业务分支的 owner**，其它会话一律不进主树写；治理线在 `gov`、发布线在 `release`。
**谁改业务代码谁在主树**仍然成立，但「主树此刻是 main」不再假设——主树被 owner 切到任意 feature 分支都是合法的，所以任何「主线」动作都不能再依赖主树。

### 2.1 2026-12-03 事故与本次修订

当日治理线（本会话）仍在主树操作，而主树已被 B-3 并行会话切到 `feat/b3-ar-collection-writeback`,
结果迁移登记提交 `a5c25dc76` 落在**他人 feature 分支**上；内容靠 `git push origin HEAD:main` 才正确进入 main（`8b3cf96bd`）。
同日发布被 `build-prod-mac.sh` 的 pending 门禁拦住：主树磁盘上有该分支两条**未提交**迁移
（`20261203170000_doc_checkouts_relocate_collaborator_owner.sql`、`20261203171000_finance_ar_collection_writeback.sql`），
而生产账本 max 停在 `20261203160000` —— 门禁只看「磁盘有、账本无」，不区分这些文件是否已在 main。

两条结论落到本方案：①治理线/发布线不再使用主树；②发布改用 `release` 树，该树只含已进 main 的迁移，pending 门禁天然一致，
主树的未提交迁移不再阻塞发布。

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
| **发布线建树** | `git worktree add -b release/main .worktrees/release origin/main` | 与 gov 树同一套共享对象库；工作区必须干净，不带任何未提交改动 |
| **发布线 target** | `CARGO_TARGET_DIR=~/.cache/topems/target-release` | 与主树 `target` 完全隔离，不与业务线的 debug 构建抢 cargo lock |
| **发布线发布** | `TOPEMS_BIN=/Users/xingzhai/topems/bin/topems-server ./scripts/deploy/build-prod-mac.sh deploy` | `BIN` 默认取 `<repo>/bin`，生产实际由 `~/topems/scripts/deploy/launch-with-keychain.sh` 启动 `~/topems/bin/topems-server`，故必须显式给 `TOPEMS_BIN` |
| **发布线同步** | `git fetch origin main && git reset --hard origin/main` | 发布线不 rebase、不提交；只允许 fast 对齐（树内无改动时 `reset --hard` 安全） |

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

### 4.1 `stale-base` 对 feature 分支放行（2026-12-01，`44984d688`）

原先 `check-stale-base.sh` 无条件要求 `origin/main` 是 `HEAD` 的祖先。主树并行会话高频推 main、单次 push 门禁又可能跑 8 分钟（drill 488 s），`fetch+rebase` 完到 push 结束必然过期，`gov/audit` 会被永久误拦。

现在两路判定：① git pre-push 的 stdin 给了目标 ref 时，全非 `refs/heads/main` 就放行；② lefthook 会消费 stdin，拿不到时回落看 upstream，为 `origin/main` 或无 upstream 才严格。两处都用 `read -t 1` 限时（否则「不会 EOF 的管道」会把门禁挂死，这是实测踩到的）。

对治理线的直接后果：**推 `gov/audit` 不再需要和并行会话抢时间窗口**；推 `gov/audit:main` 时仍按 upstream 严格判定，且远端 non-fast-forward 兜底。

rebase 改写已推送的 `gov/audit` 后，用 `--force-with-lease` 覆盖自己的分支是允许的（不得用于 main）。

## 5. 校验口径

```bash
git -C /Users/xingzhai/TOPEMS worktree list        # 期望 3 行：主树(业务分支) + .worktrees/gov(gov/audit) + .worktrees/release(release/main)
ls -d ~/TOPEMS-* 2>/dev/null                        # 期望空（之前误建的 ~/TOPEMS-gov 已移走）
git -C /Users/xingzhai/TOPEMS/.worktrees/release status --porcelain   # 期望空：发布线永不承载改动
```

发布线放行前置检查（发布前逐条确认，任一不满足先停）：

```bash
cd /Users/xingzhai/TOPEMS/.worktrees/release
git log --oneline -1                                # 打印本次发布的确切提交号，写进回执
ls database/migrations/*.sql | sed 's/.*\// /' | cut -c1-14 | sort -n | tail -1   # 应与账本 max 一致
psql -h /tmp -U xingzhai -d topems_prod -Atc "select max(version) from public._sqlx_migrations where success"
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
git worktree remove .worktrees/release  # 发布线回收，前提：无正在进行的发布
git worktree prune
```

回收即释放 1.9 G（`node_modules` 1.7 G + 工作区源码）。pnpm store 不动。发布线的 release target 独立在
`~/.cache/topems/target-release`，回收后按 `scripts/clean_target.sh --auto` 清理，不随工作树回收自动删除。
