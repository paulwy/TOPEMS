# Runner 优化方案（修正版 · 2026-12-11 03:40）

> **本文修正了初版的三个错误结论**，全部基于现场重测。初版写完后实测发现：checkout 早已是浅克隆、Coverage 早已移出 PR、按分支分组会重犯 K32 的冷冻 bug。现在的结论只保留有证据的部分。

---

## 一、修正了什么

| 初版结论 | 实测结果 | 处置 |
|---|---|---|
| 53 处 checkout 每 job 拉 1.6 GB | `actions/checkout` 默认 `fetch-depth: 1`，实测 **30 秒 / 64 MB** | ❌ 作废，不需要改 |
| Coverage 移出 PR 能省 86 job-分钟 | 2026-12-07 已实现（`rust-coverage` / `frontend-coverage` 的 `if` 已限 push/schedule/dispatch） | ❌ 已完成 |
| 把 concurrency 改成按分支分组 | 会重犯 K32：按 ref 分组时新 run 取消 pending，pending 释放后不自启动，实测导致 main 一次都没跑起来 | ❌ 不能做 |
| 100 Mbps 网口是 CI 瓶颈 | 跨境下载实测只有 **2.1 MB/s**（17 Mbps），网口本身还剩 5 倍余量 | ⚠️ 降级：是次要项 |

---

## 二、真实瓶颈（有证据）

### 2.1 main 上堆了 42 条互不取消的 run

```
queued run 总数：92
涉及分支：42 个
其中 main 一个分支就占：42 条
```

`concurrency.group` 按 `github.sha` 分组 + push 不取消（K32 的刻意设计，为了不重犯"pending 冷冻"）。代价是**每一次合入 main 都独占一条 run，永不取消**。今天合了 60+ 次，于是堆了 42 条。

### 2.2 每条 run 只剩 3.4 个 job，但就是跑不完

抽样 25 条 queued run：未完成 job 合计 85 个，平均 **3.4 个/run**，推算全队列约 **312 个 job**。

尾部卡住的永远是这三个聚合 job：

```
ci-fast                queued（无 runner）
Quality Gate           queued（无 runner）
CI Converge（K25 锚点）  queued（无 runner）
```

它们全在 `lane-2`，而 7 个 lane 被 42 条 main run + 50 条分支 run 的长 job 占满。**聚合 job 排在最后 → 永远等不到槽 → run 永远不收敛 → 分支保护拿不到绿 → 再 push → 队列更长。** 这是一个正反馈。

### 2.3 取消接口在 GitHub 侧失效

```
$ gh run cancel 48501684886      → ✓ Request ... submitted
$ gh api .../runs/48501684886    → queued      （10 分钟后仍是 queued）
$ gh api -X DELETE .../runs/...  → 403 Forbidden（未完成的 run 不允许删除）
```

49 条取消请求全部被接受、全部无效。**这一项不是配置问题，是 GitHub 侧的 run 状态机卡死**（历史记录里 2026-12-09 也出现过一次，同样不收敛）。

### 2.4 容量缺口

```
可用：7 lane
积压：312 个未完成 job ≈ 45 个 job 深度
按单 job 5~10 分钟 → 需要 4~6 小时才能排空，且期间新 push 持续进入
```

---

## 三、可选方案（互斥，需要你拍板一条）

### 方案 A：main 不再逐次跑 CI（推荐）

```yaml
on:
  push:
    branches: [main]
    paths-ignore: ['**/*.md', 'docs/**']   # 或直接移除 main 的 push 触发
  schedule: [{cron: '0 18 * * *'}]        # 保留夜间全量
```

**收益**：42 条 main run 立刻归零，队列总量从 92 降到 ~50，池子立刻有 40% 空出来。
**代价**：main 的"每次合入都有跑完的结论"这条 2026-12-07 的决定要推翻；红灯发现延迟到夜间。
**前提**：PR 侧的门禁必须真的能拦住（目前 `ci-fast` 是 required check，PR 绿了才合）。

### 方案 B：保留逐次跑，但把聚合 job 挪出争夺

把 `ci-fast` / `quality-gate` / `ci-converge` 三个 job 的 `runs-on` 改成一条**专用标签**（如 `topems-aggregate`），只挂在 win-02 上，并在 win-02 的 runner 上同时保留 `topems-ci`。

**收益**：聚合 job 不再排在长 job 后面，run 能收敛；成功率从 30% 回到 80%+。
**代价**：win-02 要重新 `config.sh remove/add` 加标签（约 5 分钟停机）；等于拿走一个 lane 做专用。
**风险低**，但需要动 runner 配置，不能只改 YAML。

### 方案 C：加 2~3 个 lane（WS10/WS09）

**收益**：+30~40% 供给，队列排空时间从 5 小时降到 3 小时。
**代价**：需要 WS10/WS09 的登录权限；而且解决不了"聚合 job 排在最后"的结构问题——加完仍然会卡。
**排序：B 做完之后再考虑 C。**

---

## 四、我的建议

**先 B 再 A，不要先加机器。**

1. **B（今天，5 分钟）**：给 win-02 加 `topems-aggregate` 标签，三个聚合 job 改用它。这一步直接打断"run 不收敛"的正反馈，成功率立刻可见回升。
2. **A（本周）**：main 的 push 触发收掉，改夜间全量。42 条积压 run 随下一个夜间周期自然消化，不用去碰那个失效的 cancel 接口。
3. **C（下周）**：等 WS10/WS09 权限到位再加 lane。

---

## 五、需要你确认的三件事

1. **main 是否可以不再逐次跑 CI**（方案 A）？这会推翻 12-07 的决定，需要你点头。
2. **win-02 能不能停机 5 分钟**重新注册标签（方案 B）？
3. **WS10 / WS09 的登录方式**——现在只有 WS04 有密钥，另外两台 SSH 直接拒。没有这个，C 做不了，连"这两台到底什么配置"都还不知道。

---

## 六、现场证据附录

```bash
# 队列里各分支的堆积
gh api "repos/paulwy/TOPEMS/actions/runs?per_page=100&status=queued" \
  --jq '.workflow_runs | group_by(.head_branch) | map({b:.[0].head_branch,n:length}) | sort_by(-.n) | .[:5] | .[] | "\(.n)\t\(.b)"'

# 单条 run 还剩哪些 job 没跑
gh api "repos/paulwy/TOPEMS/actions/runs/<id>/jobs?per_page=100" \
  --jq '.jobs[] | select(.status!="completed") | [.name,.status,(.runner_name//"-")] | @tsv'

# WS04 上三个聚合 job 卡住时，池子的真实占用
# （API 的 busy 不可信，看进程）
```