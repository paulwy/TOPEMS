# CI 并发策略：长跑作业不得被取消

> 对应判据：`scripts/ci/check-concurrency-policy.py`（`--check` / `--selftest`）
> 接入点：`gate-static-lite`（判红）、`scripts/ci/run-gate-selftests.sh`（自证）

## 1. 现象

2026-12-24 采样 11 条 CI run 的作业队列与结局：

| 观测 | 数据 |
|---|---|
| `Rust Tests` | n=6，**3 cancelled + 3 skipped、0 条跑完** |
| `Rust Tests / Rust Coverage / Cargo Deny` 排队 | 各 46.7 分钟 |
| `Quality Gate` 排队 | 47.0 分钟 |
| `CI Converge` 排队 | 47.5 分钟 |
| 40 次 run 查询 | 实际只拿到 11 条已完成 run |

`#2165` 那条把 `Build tests with nextest` 跑到 90 分钟后整条 run 被 cancel；`#2162` 那条
90 分钟仍未出 `Summary`。

## 2. 根因：`cancel-in-progress` 是 run 级的

`ci.yml` 的 concurrency 段：

```yaml
concurrency:
  group: ci-...-${{ github.event_name }}
  cancel-in-progress: ${{ github.event_name == 'pull_request' }}
```

取消发生在 **run** 级，不区分 job。于是：

1. PR 分支每次 push（含自动 rebase 的 force-push）→ 取消同分支正在跑的那条 run；
2. 该 run 里 120 分钟的 `rust-test`、110 分钟的 `rust-coverage`、120 分钟的 `db-tests` 全部中断；
3. 这些作业又是 `quality-gate` / `ci-converge` 的 needs，于是 **PR 的 run 永远不收敛**；
4. 不收敛的 run 继续占并发槽与队列位置，把后来的 run 一起堵住。

`ci.yml` 里 K77 的注释已经自述了这个代价：「一个 45 分钟上限的活卡在 lane 上时，同分支新 push
的 run 会一直 pending」——只是当时把它当成了可接受的取舍。

## 3. 为什么按 workflow 判、不按 job 判

想靠解析 job 的 `if` 判断「这条作业在 PR 上到底跑不跑」走不通。`rust-test` 的条件是：

```yaml
if: (...) && (github.event_name != 'pull_request' || github.event.pull_request.head.repo.full_name == github.repository)
```

后半句是 **fork 守卫**，PR 上照样跑。纯文本匹配 `!= 'pull_request'` 会把它误判成「PR 不跑」，
正好放过最危险的那条。

所以判据只做**可静态确证**的事：workflow 里有没有显式声明 `timeout-minutes ≥ 40` 的作业，
以及这个 workflow 的 `cancel-in-progress` 对 PR / 分支 push 求值成什么。

## 4. 规则

| 规则 | 判级 | 内容 |
|---|---|---|
| **R1** | ERROR | 含长跑作业（timeout ≥ 40min）的 workflow，`cancel-in-progress` 恒为 `true` → 任何 push 都会取消，永远拿不到结论 |
| **R1** | WARN | 同上但只对 PR 为 `true` → PR 侧会取消；修法是把长跑迁到 `ci-heavy.yml`，迁完用 `--strict` 收紧 |
| **R2** | ERROR | 分片 workflow（`ci-heavy.yml`）必须显式 `cancel-in-progress: false`，且 `concurrency.group` 必须按 `ref` / `head_ref` 区分 |
| **R3** | ERROR | 分片 workflow 里每条作业都必须声明 `timeout-minutes` |
| **R4** | INFO | 未声明 `timeout-minutes` 的作业（GitHub 默认 360 分钟）逐条提示，不判红 |

**豁免**：只由 tag / schedule / `workflow_dispatch` 触发的 workflow 不适用 R1。那里的
`cancel-in-progress: true` 是刻意的替换语义（同一 tag 重推取消旧的，不同 tag 走不同 group
互不影响），典型如 `openapi-aggregated.yml`（240 分钟、仅 `v*` tag）。

## 5. 修法

**长跑作业集中到分片 workflow**（`ci-heavy.yml`），两边的取消语义分开：

```yaml
# ci.yml —— 短作业，保持快速取消与快速反馈
concurrency:
  group: ci-${{ ... }}-${{ github.event_name }}
  cancel-in-progress: ${{ github.event_name == 'pull_request' }}

# ci-heavy.yml —— 长跑，不取消、只跑最新
concurrency:
  group: ci-heavy-${{ github.event.pull_request.head.repo.full_name }}-${{ github.event.pull_request.head.ref || github.ref }}-${{ github.event_name }}
  cancel-in-progress: false
```

`cancel-in-progress: false` 不会堆积历史 sha：GitHub 的语义是同组内
**最多 1 running + 1 pending**，新的 pending 会替换旧的 pending（不打断 running）。
这正好是「跑完当前这条，然后只跑最新」——也是不取消方案的第一个担心点的答案。

## 6. 迁移路线

1. **本次**：判据落地（R1 报 WARN、R2/R3 报 ERROR），接进 `gate-static-lite` 与 Gate ST。
   `--check` 当前 0 ERROR / 4 WARN（`ci.yml` 14 条长跑、`ai-tests.yml` 1 条、`e2e.yml` 3 条、
   `e2e-web.yml` 1 条）。
2. **下一步**：建 `ci-heavy.yml` 承接 `ci.yml` 的长跑（`rust-lint` / `cargo-check` / `rust-test` /
   `rust-coverage` / `rust-audit` / `cargo-deny` / `cargo-test` / `rust-smoke` / `mes-online-check` /
   `db-tests` / `migration-test` / `hrm-setup-smoke`），`ci.yml` 删除对应 job 并修 `quality-gate` /
   `ci-converge` / `nightly-failure-notify` 的 needs。注意 `rust-test` 的链条是
   `changes → rust-lint / cargo-check → rust-test / rust-coverage → rust-audit / cargo-deny`，
   必须整条一起迁，不能只摘中间一环。
3. **收紧**：迁移完成后把 `--check` 改成 `--strict`，并把 WARN 升成 ERROR，防止长跑回流到
   会取消的 workflow 里。

## 7. 本地使用

```bash
# 判红（CI 用）
python3 scripts/ci/check-concurrency-policy.py --check

# 自证（Gate ST 用）
python3 scripts/ci/check-concurrency-policy.py --selftest

# 迁移完成后收紧
python3 scripts/ci/check-concurrency-policy.py --check --strict
```
