# manifest 重复提交门禁（Gate DUP）— 2026-12-07

## 事故

同一天内 `manifest-drift` 因 BUG-033 两条迁移被重复登记而红第三次。修复 `e6de273f9`
（topmap163，2026-12-07 10:58:43 +0800，直推 main）已把 `backfilled_legacy_versions`
里两条过期 `to_apply` 块删掉，`gen-manifest.sh --check` 在 main 上回到 `duplicate=0`。

38 分钟后，并行会话从旧 base `a353bf8cc` 又提交了同一补丁，成为 PR #325：

- `799572fb2` 与 `e6de273f9` 的 diff **逐字节相同**（同为 `58669b649..96509e009`，同样 14 行）；
- `git diff origin/main -- database/migration_manifest.yaml` 为空；
- 但 GitHub 给的是 `mergeable=true`，因为旧 base 里根本不存在那段被删的行——不报冲突。

于是出现「通过所有本地门禁、PR 也显示可合并、合进去却是空 diff」的形态。审查方只能靠
人工比对 patch 才能发现，这正是要靠门禁消灭的重复劳动。

## 判据

新增 `scripts/ci/check-duplicate-upstream.py`（Gate DUP）：

1. `HEAD` 已包含 `origin/main` → PASS（常态）。
2. 分支落后 main 时，用 `git cherry -v origin/main HEAD` 取 patch-id 比对：带 `-` 的提交
   表示**等价补丁已在上游**。
3. 命中的提交若落在迁移面（`database/migration_manifest.yaml`、`database/checksums.txt`、
   `database/migrations/`、`database/rollback/`、`scripts/migration/`）→ FAIL；落在其它文件
   → WARN（多为有意 backport，人工确认）。
4. 同时输出「落后 N 个提交」，直接给出 `git fetch origin main && git rebase origin/main` 的处置。

为什么不用文本冲突 / RSA patch-id 之外的招：清单 YAML 百万字节、修改点分散，grep 视角的
「有没有冲突」在这类文件上不可靠；patch-id 才是「这段改动是否已经在里面」的机械判据。

## 挂载位置

| 位置 | 触发条件 | 联网 |
| --- | --- | --- |
| `lefthook.yml` pre-commit `duplicate-upstream` | 暂存区涉及迁移面文件 | `--fetch`（20s 超时，失败只 WARN） |
| `lefthook.yml` pre-push `duplicate-upstream` | 每次 push（秒级） | 用本地 `origin/main`，不联网 |

`--no-verify` 能绕过，但 `pre-push` 那条是兜底；真要绕过，PR 模板里也留了自查项。

## 自证

- `python3 scripts/ci/check-duplicate-upstream.py --selftest`：临时仓库造四种形态
  （等价补丁→判红、新颖改动→放行、已含 main→OK、暂存区无关→SKIP），全部通过。
- 真实场景回归：对 #325 的分支跑该脚本 → `❌ 1 个提交的等价补丁已在 origin/main 存在`，
  exit=1；对基于最新 main 的分支 → `OK`。
- `gate-selftest-coverage` 覆盖率 58 → 59，基线已同步更新。
