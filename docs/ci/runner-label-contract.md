# runner 标签契约

> 对应实现：`scripts/ci/check-runner-labels.py`、基线 `docs/ci/runner-inventory.json`。
> 池子的规模与预算在 `docs/ci/runner-policy.md`；本文只管**标签本身**这个接口。

## 1. 为什么需要这份契约

标签是 workflow 和物理机之间**唯一的接口**，而这个接口此前没有任何校验。三种故障都不会报错，只会表现为「CI 很慢」：

| 故障 | GitHub 的表现 | 人的感受 |
|---|---|---|
| 标签名写错（`lane2` / `hevy`） | job 永远 `queued`，没有 annotation | 「机器不够？加机器」 |
| 标签发了但没 workflow 用（孤儿） | 机器闲着 | 「池子明明很大」 |
| 两个标签覆盖同一批机器 | 两台标签的引用互相抢槽 | 「lane-2 怎么越加越慢」 |

2026-12-24 立契约时实测到的三个形态（保留作历史记录，说明这些故障为什么必须被断言）：

- `lane-1` 与 `lane-2` 覆盖**完全相同的 10 台**（`ws03-01..04` + `ws10-01..06`）。引用计数上 `lane-2` 有 17 处、`lane-1` 有 7 处，看起来是两个池，实际是一批。给 `lane-2` 加负载等于给 `lane-1` 加负载。
- `tail` 的 6 台（`ws10-09..14`）**全部**同时带 `io`，且在同一个宿主 `ws10`。抢 `tail` 的槽就是抢 `io` 的槽。
- `rust` 标签发给 6 台，但**全部 workflow 零引用**。这 6 台带着一个没人用的标签——不排查就永远不知道它是「预留」还是「接错了」。

这三种都是「靠作业记录反推」才能发现的问题——这份契约把它们变成 CI 里的断言。

**2026-12-28 现状**（#2300 基线唯一化、#2325/#2334 io 与 lane 重排、#2276 spec 上线之后）：

- `lane-1` 与 `lane-2` 已**互不重叠**：`lane-1` 4 台（`ws09-01..04`）、`lane-2` 10 台（`ws10-01..08` + `ws06-03..04`）。RL-5 不再触发。
- `tail` 2026-12-28 从 14 台收到 **6 台**（`ws10-09..14`），`ws10-01..08` 只留 `lane-2` —— `lane-2 ⊂ tail` 已解除。剩下的形态是 `tail ⊂ io`（这 6 台同时带 `io`），`tail` 的需求只有 2 条并发，6 槽留 3 倍余量。
- `rust` 6 台已有明确引用（`rust-test` 钉 `rust`），RL-3 不再触发。
- `db` 是**现役池**，不是孤儿：#2314（2026-12-27 合入）把 7 条纯 `io` lane 摘 `io` 换 `db`，`ci-heavy.yml` 的 `db-tests`（180min）、`migration-test`、`hrm-setup-smoke` 钉 `db`，目的是把 DB 长跑与前端/服务型作业隔离（见 `runner-policy.md` §3.4）。
- `spec` 2026-12-28 从 6 扩到 **8**：`ws03-01`/`02` 两条原先只带 `io` 的空闲 lane 同时补上 `spec`（保留 `io`，不是替换）。触发证据：spec 池 13 条排队（02:17–03:55Z 创建）、6 条 spec lane 全 busy、单条 gate 40–60 分钟，`#2362` 的 OpenAPI 门禁 02:27Z 排队 80 分钟未起；落标签后两条 lane 立即接走 2 条排队作业。容量口径要跟着改，`spec` **不再整体落在 `heavy` 池内**：新增的 `ws03-01/02` 只带 `io`，占的是 io 槽；`heavy` 池 16 台与「纯 heavy 2 台」的结论不变（§2.1 的三条包含关系 `lane-1 ⊂ heavy`、`rust ⊂ heavy`、`tail ⊂ io` 也都没变）。代价是 spec 队列一深就会吃掉 2 个 `io` 槽（§2.1 的 `io 10/15 富余` 降为 8/15），扩 spec 不是免费扩容。
- 该隔离在 2026-12-28 一度失效：#2334 先给这 7 台加回了 `io`，#2314 随后合入又把 `db` 加回，于是 7 台同时带 `io` 与 `db`（`io` 实际 22 台、基线却写 15 台）。2026-12-28 已摘掉这 7 台的 `io`，恢复 `io 15 / db 7` 零重叠。


## 2. 基线只有一个：`docs/ci/runner-inventory.json`

机器可读、逐台登记、跟代码一起走 PR。**不再有第二份人工维护的清单。**

```jsonc
{
  "total_count": 47,
  "base_labels": ["self-hosted", "Linux", "X64", "topems-ci"],   // 每台都有，不参与校验
  "pool_labels": {                                                // 台数与宿主以 2026-12-27T16:55Z 快照为准
    "io":     {"count": 15, "hosts": ["topems-ws03","topems-ws04","topems-ws10"], "required": true},
    "heavy":  {"count": 16, "hosts": ["topems-ws01","topems-ws06","topems-ws07","topems-ws08","topems-ws09"], "required": true},
    "tail":   {"count": 6,  "hosts": ["topems-ws10"], "required": true},
    "lane-1": {"count": 4,  "hosts": ["topems-ws09"], "required": true},
    "lane-2": {"count": 10, "hosts": ["topems-ws06", "topems-ws10"], "required": true},
    "rust":   {"count": 6,  "hosts": ["topems-ws01","topems-ws06","topems-ws08"], "required": true},
    "spec":   {"count": 8,  "hosts": ["topems-ws03","topems-ws06","topems-ws07","topems-ws09"], "required": true},
    "db":     {"count": 7,  "hosts": ["topems-ws03","topems-ws04"], "required": true}
  },
  "runners": [ {"name": "topems-ws01-01", "host": "topems-ws01", "labels": ["topems-ci","heavy","rust"]}, ... ],
  "exemptions": []
}
```

`exemptions` 是**精确匹配**（规则 + 对象），不做通配——豁免本身也要能被审计和到期。

## 2.1 名义台数 ≠ 可用槽（2026-12-28 实测）

`python3 scripts/ci/check-runner-labels.py --check` 在现版基线上的结果是 `0 ERROR / 0 WARN / 3 INFO`，三条 INFO 全是 RL-6 单向包含。它们不是噪声，是容量口径：

| 包含关系 | 物理事实 | 规划含义 |
|---|---|---|
| `lane-1` ⊂ `heavy` | `ws09-01..04` 同时是 heavy | 抢 lane-1 的槽等于占 heavy 的槽 |
| `rust` ⊂ `heavy` | 6 台 rust 全在 heavy 池内 | `rust-test` 是最长作业，占住 6 台时 heavy 只剩 10 台 |
| `tail` ⊂ `io` | `ws10-09..14` 这 6 台同时带 `io` | push 的 `ci-fast`/`quality-gate` 可能排在 `io` 长作业后面；需求仅 2 并发，6 槽有 3 倍余量，收尾排队超 10 分钟先查这 6 台的 io 占用 |

按台折算：heavy 的 16 台里 14 台兼了 `rust` / `lane-1` / `spec`，**纯 heavy 只有 `ws07-03`、`ws09-05` 两台**。所以容量叙事必须按单向包含算，把各池台数直接相加会高估。

需求侧对照（19 个 workflow 的 `runs-on` 行 vs 2026-12-28 摘掉 db lane 上 `io` 之后的供给）：`lane-2` 16/10 最紧、`lane-1` 7/4 偏紧，`io` 10/15、`heavy` 6/16 富余，`tail` 2/6、`db` 3/7 够用。`db` 与 `io` 摘干净后互不重叠，DB 长跑不再挤前端槽位。2026-12-28 的队列证据是 46/47 全忙、最长排队 13 分钟仍落在最长的 `rust` 作业上——**当时的瓶颈是 CPU，不是槽位**，加标签不会更快。

## 3. 规则

文件级（PR 门禁可跑，不需要任何凭据）：

| 规则 | 级别 | 判据 | 为什么是故障 |
|---|---|---|---|
| **RL-1** | ERROR | workflow 引用了池里不存在的标签（与已知标签编辑距离 ≤2） | `runs-on` 匹配不到任何 runner，job 永远 queued，GitHub **不会标红** |
| **RL-2** | ERROR | `required: true` 的标签在 inventory 里 0 台 | 引用它的 job 拿不到槽 |
| **RL-3** | WARN | 有 runner 携带但全部 workflow 零引用 | 机器白占；或接错了标签 |
| **RL-4** | WARN | 某标签只有 1 台 | 该机停机/满载即无槽 |
| **RL-5** | WARN | 两个标签覆盖完全相同的机器集合 | 不是两个池，是同一批槽的两个名字 |
| **RL-6** | INFO | 一个标签的机器全落在另一个之内 | 分层池的常态（`tail ⊂ io`），但容量规划必须按单向包含算 |

API 级（每日定时，需要 repo admin token）：

| 规则 | 级别 | 判据 |
|---|---|---|
| **RL-7** | WARN | API 里有 runner 但 inventory 未登记（新机没进基线） |
| **RL-8** | ERROR | inventory 登记了但 API 里已不存在（幽灵机器） |
| **RL-9** | WARN | 同一台的标签在 API 与 inventory 之间漂移 |
| **RL-10** | INFO | `total_count` 与条目数不符 |

**设计原则：既存状态不判红。** 接入当天已经存在的重叠（`lane-1==lane-2`、`rust` 零引用）登记在 `exemptions` 里，脚本只对**新出现的**违约判红。否则这份契约上线第一天就是一片红，然后被 `continue-on-error` 关掉——那还不如没有。

## 4. 改池子的流程

标签变更必须**同时**改三个地方，缺一个就会留下静默故障：

1. `docs/ci/runner-inventory.json`（基线）
2. runner 侧的实际标签（主机上的 runner 配置 / 容器 label）
3. 需要新标签的 workflow（`runs-on`）

顺序是先 1 后 2 再 3：基线先落，机器后跟上，最后才允许 workflow 引用。反过来做（先让 workflow 引用一个还没发出去的标签）会让那条 job 静默卡死。

摘标签时反过来：先撤 workflow 引用，再摘机器标签，最后删基线条目。

## 5. 本地用法

```bash
# 文件级校验（PR 门禁里跑的就是这条，不需要 token）
python3 scripts/ci/check-runner-labels.py --check

# 自证（16 条，覆盖每条规则的正反例）
python3 scripts/ci/check-runner-labels.py --selftest

# 带 API 对比（需要 repo admin：只有 paulwy 身份能读 /actions/runners）
GITHUB_TOKEN=$(gh auth token --user paulwy) \
  python3 scripts/ci/check-runner-labels.py --check --from-api

# 机器可读，给定时任务做 diff
python3 scripts/ci/check-runner-labels.py --check --json
```

退出码：`0` 通过（可带 WARN）；`1` 有 ERROR；`2` 用法/数据错误。

## 6. 当前豁免与到期条件

现版 `exemptions` 为**空**：2026-12-24 登记的两条历史豁免都已关闭。

| 历史豁免 | 关闭依据 | 关闭时间 |
|---|---|---|
| `RL-5 / lane-1==lane-2` | `lane-1` 收到 4 台（`ws09-01..04`）、`lane-2` 收敛 10 台（`ws10-01..08` + `ws06-03..04`），两个机器集合已互不重叠 | 2026-12-27（#2300 基线唯一化 + #2325/#2334 lane 重排） |
| `RL-4 / lane-2 单宿主` | `lane-2` 原 8 台全部在 ws10 单宿主；`.runner`/`.credentials` 丢失时整池归零，Gate ST 永久排队 → `ci-fast` 无法产出 → 所有 PR 合并锁死。增 `ws06-03..04` 两台常备（专用 lane-2，CPU 400% / MemoryHigh 6G / MemoryMax 8G），16/10 仍有 1.6 引用/台 | 2026-12-28（#2380 之后） |
| `RL-3 / rust` | `rust-test` 已显式钉 `rust`，不再是零引用 | 2026-12-27（rust 作业固定标签） |

待办（不豁免，靠人工，回归判据写在这里）：

| 事项 | 处置与到期条件 |
|---|---|
| 机器侧 7 台 `db` lane 上的残留 `io`（`ws03-05/06/08`、`ws04-05/06/08/09`） | **2026-12-28 已处置**：按 #2314 的隔离口径人工 `DELETE /actions/runners/<id>/labels/io`，摘后 `io 15 / db 7` 与 `runner-policy.md` §2 表一致、reconcile 的 `prune 待人工` 归零。以后再动标签仍按 §4 的三步顺序 |

## 7. 与 runner-policy.md 的分工

- `runner-policy.md` 回答「池子多大、每档预算多少、谁在排队」——人读的容量叙事。
- 本文 + `runner-inventory.json` 回答「哪台机器带哪个标签、workflow 能不能匹配到它」——机器校验的契约。

两者不应互相抄数字。`runner-policy.md` 里的台数应当注明「以 `runner-inventory.json` 为准」，否则文档会像 2026-12-24 那次一样：前一天写 46 台 / `rust` 5 台，第二天实际已是 47 台 / 6 台。

## 8. 宿主侧 TSV 从属，以及 PUT 全量替换的事故（2026-12-26）

历史形态：`ops/runner/topems-label-reconcile.sh` 每 5 分钟（ws04 上的 timer）按宿主 `/etc/topems/lane-inventory.tsv` 对全网 47 台做 `PUT /actions/runners/<id>/labels`。于是「基线」实际有两个：仓库 `runner-inventory.json`（本文声称的唯一权威）和宿主机上的 TSV（真正生效的那个）。两者一分叉，机器跟着 TSV 走，而所有校验只盯 JSON。

事故：12-26 spec 池上线时 ws04 的 TSV 被整块重写，`tail` 从 14 台掉到 2 台（只剩 `ws10-01` 与 `ws09-01`，后者还被塞进 heavy 宿主）。`ci-fast` 在 push 事件钉 `tail`、`timeout-minutes: 20`，槽位从 14 掉到 2 且两台同时带 `io`、被 io 长跑占满 → main 与 PR 的 `ci-fast` 一起排队，队列 24 条 run 停在 queued，35 条 open PR 的 required check 拿不到结论。检测面只有 `runner-inventory-drift.yml` 的 RL-9 WARN（日更、没人读），整件事静默了一整天。

现在的口径：

1. 纠偏脚本的期望值取**仓库基线**（`gh api contents/docs/ci/runner-inventory.json?ref=main`），TSV 只在仓库不可达时回退；日志首段写 `基线=repo|tsv`，一眼看出这轮按哪份执行。
2. 脚本**只加不删**：机器上有、基线里没有的标签记成 `prune 待人工`，不直接抹。摘标签回到 §4 的人工序列（先撤 workflow 引用 → 再人工摘机器 → 最后删基线条目）。
3. RL-9 分级：被摘掉的标签若属 `required: true` 的池，判 **ERROR**。因为「排不到机器」GitHub 永远不标红，只能由基线侧喊。

复现判据（下次再撞时先跑这两条，别先怀疑代码）：

```bash
# 池子忙闲：哪个标签没余量
GITHUB_TOKEN=$(gh auth token --user paulwy) gh api repos/paulwy/TOPEMS/actions/runners --paginate \
  --jq '.runners[] | "\(.busy)|\([.labels[].name]|join(","))"' | cut -d'|' -f2 | tr ',' '\n' | sort | uniq -c
# 队列在等哪个标签
gh api "repos/paulwy/TOPEMS/actions/runs?status=queued&per_page=12" --jq '.workflow_runs[].id' \
  | while read r; do gh api "repos/paulwy/TOPEMS/actions/runs/$r/jobs" --jq '.jobs[]|select(.status=="queued")|[.labels[]]|join(",")'; done | sort | uniq -c
```

`runner=null` + `startedAt=null` + `conclusion=cancelled` 三件套出现时，一律先判「没拿到机器」，不要当内容失败。
