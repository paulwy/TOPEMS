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

2026-12-24 实测到的三个具体形态：

- `lane-1` 与 `lane-2` 覆盖**完全相同的 10 台**（`ws03-01..04` + `ws10-01..06`）。引用计数上 `lane-2` 有 17 处、`lane-1` 有 7 处，看起来是两个池，实际是一批。给 `lane-2` 加负载等于给 `lane-1` 加负载。
- `tail` 的 14 台**全部**同时带 `io`，且在同一个宿主 `ws10`。抢 `tail` 的槽就是抢 `io` 的槽。
- `rust` 标签发给 6 台，但**全部 workflow 零引用**。这 6 台带着一个没人用的标签——不排查就永远不知道它是「预留」还是「接错了」。

这三种都是「靠作业记录反推」才能发现的问题。这份契约把它们变成 CI 里的断言。

## 2. 基线只有一个：`docs/ci/runner-inventory.json`

机器可读、逐台登记、跟代码一起走 PR。**不再有第二份人工维护的清单。**

```jsonc
{
  "total_count": 47,
  "base_labels": ["self-hosted", "Linux", "X64", "topems-ci"],   // 每台都有，不参与校验
  "pool_labels": {
    "io":     {"count": 31, "hosts": ["topems-ws03","topems-ws04","topems-ws10"], "required": true},
    "heavy":  {"count": 14, "hosts": ["topems-ws06","topems-ws07","topems-ws08","topems-ws09"], "required": true},
    "tail":   {"count": 14, "hosts": ["topems-ws10"], "required": true},
    "lane-1": {"count": 10, "hosts": ["topems-ws03","topems-ws10"], "required": true},
    "lane-2": {"count": 10, "hosts": ["topems-ws03","topems-ws10"], "required": true},
    "rust":   {"count": 6,  "hosts": ["topems-ws01","topems-ws06","topems-ws08"], "required": false}
  },
  "runners": [ {"name": "topems-ws01-01", "host": "topems-ws01", "labels": ["topems-ci","rust"]}, ... ],
  "exemptions": [ {"rule": "RL-5", "subject": "lane-1==lane-2", "reason": "..."} ]
}
```

`exemptions` 是**精确匹配**（规则 + 对象），不做通配——豁免本身也要能被审计和到期。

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

| 豁免 | 内容 | 到期条件 |
|---|---|---|
| `RL-5 / lane-1==lane-2` | 两个标签覆盖同一批 10 台 | 确认是「有意共池」则写入 runner-policy.md 的分层说明并保留豁免；确认是「漏摘」则摘掉其中一个标签并删除本条 |
| `RL-3 / spec` | 5 台带 `spec` 但尚无 workflow 引用（#2276 未合） | #2276 把 W6-C 切到 `spec` 后删本条，并把 `pool_labels.spec.required` 置 `true` |
| `RL-3 / rust` | 6 台带 `rust` 但零引用 | 有 workflow 显式把 Rust 作业钉到 `rust`（而不是像现在这样全走 `heavy`）后删除本条；若确认是误发则摘标签 |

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
