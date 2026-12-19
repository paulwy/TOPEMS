# B5 CI 容量与 `continue-on-error` 实测基线（2026-12-19）

治理方案 §5 的三条动作都建立在「`ci.yml` 238KB、30 处 `continue-on-error`、9 个 cron、required 只有 `ci-fast`」这组数字上。本文件把每个数字换成可复跑的实测值，并给出一个与方案判断相反的关键结论。

## 一、结论先说

**「30 处 `continue-on-error` = 红了也不看」不成立。** 28 条真实条目里，27 条的步 outcome 被所在聚合 job 的「汇总判定」显式收集，任何一条失败都会让该 job 判红；只有 1 条是刻意的 advisory（`quality-gate` 的 `sqlx-cache`，warn 模式，只看状态不进判定）。也就是说「静默红」的真数量是 **0**，剩下的问题是**理由注释不全**与**新增条目没有守卫**，不是「红了不看」。

## 二、`ci.yml` 容量事实

| 指标 | 方案口径 | 实测（2026-12-19） |
|---|---|---|
| 行数 / 字节 | 238KB | 4075 行 / 234,336 字节 |
| job 数 | — | 50（顶格两空格键名计） |
| `continue-on-error` 文本命中 | 30 | 33，其中 5 条是注释里的说明文字，**真实条目 28** |
| cron（全仓工作流） | 9 | 9（`ci.yml` 里只有 2 条） |
| 工作流文件 | — | 16 个（含 README），`ci.yml` 之外 15 个 |
| required check | `ci-fast` | `ci-fast`，`needs` 10 个上游（见下） |

`ci-fast` 的 `needs`：`changes`、`shellcheck`、`gate-static-lite`、`changelog-gate`、`connection-governance`、`frontend-gate`、`i18n-quality-gate`、`error-silent-gate`、`gate-selftest`、`environment-check`。它本身的取舍记录在 `ci.yml:3940-3956`（K39 托管 runner checkout 9 分 25 秒 + 连接截断，K43 钉 tail 专用 lane），不是随手写的。

## 三、28 条 `continue-on-error` 的分布与归属

| job | 条数 | 步 id | 是否进汇总判定 |
|---|---|---|---|
| `gate-static-lite` | 17 | pyyaml / cfg_registry / cfg_sources / cfg_manifest / cfg_module_map / oas_ratchet / date_type / schema_drift / nullable / contract_501 / cargo_pkg_names / axum_layer / group2 / status_prov / status_vocab / schema_boundary_py / schema_boundary_node | 全部（`ci.yml:764` 汇总步读 `steps.<id>.outcome`） |
| `frontend-gate` | 7 | eslint / a11y / dep_audit / api_boundary / empty_handlers / tokens_build / tokens_check | 全部（`:1721` 汇总步） |
| `error-silent-gate` | 3 | err_handling / sf_selftest / sf_changed | 全部（`:3445` 汇总步） |
| `quality-gate` | 1 | sqlx-cache | **否，按设计**：`:3575-3578` 写明 advisory + warn 模式，`:3638` 只在 summary 里展示 `outputs.status` |

判据（可复跑）：对每条真实条目取最近的 `id:`，在该 job 范围内检索 `steps.<id>.outcome`；27/28 命中，唯一未命中的就是上面那条 advisory。

## 四、9 条 cron 的分布（跨 8 个工作流）

| 工作流 | 表达式 | 频率 |
|---|---|---|
| `sweep-stale-runs.yml` | `*/15 * * * *` | 每 15 分钟（队列清扫，K36/K37） |
| `ci.yml`（schedule） | `0 2 * * *` | 每天 02:00 UTC |
| `ci.yml`（schedule） | `0 1 1 * *` | 每月 1 日 01:00 UTC |
| `ai-tests.yml` | `30 2 * * *` | 每天 02:30 UTC |
| `cache-cleanup.yml` | `30 3 * * 1` | 每周一 03:30 UTC |
| `derived-assets-drift.yml` | `0 3 * * 1` | 每周一 03:00 UTC |
| `e2e.yml` | `0 3 * * *` | 每天 03:00 UTC |
| `e2e-web.yml` | `45 3 * * *` | 每天 03:45 UTC |
| `secret-scan.yml` | `0 6 * * 1` | 每周一 06:00 UTC |

**收敛不是「合成一个」**：`sweep-stale-runs` 是分钟级运维，`ci.yml` 的月度 cron 是依赖刷新，四个夜间批（02:00 / 02:30 / 03:00 / 03:45）才是可合并对象。真正的问题是夜间四条互相排队、抢同一批自托管 lane，合并的价值在**错峰**而不是合并文件。

## 五、最近 20 条 CI run 的失败分布（gh API，2026-12-19 取）

| 失败 job | 次数 |
|---|---|
| Gate · 静态检查合并组（`gate-static-lite`） | 6 |
| Gate · runtime SQL contract (all 29 crates) | 3 |
| Cargo Test (V251 blocking) | 2 |
| i18n Quality Gate | 2 |
| Migration Up-Down-Up Test | 2 |
| Gate · DB integration tests (db-tests) | 1 |
| OpenAPI Contract Gate（W6-C） | 1 |
| Gate L · cargo check --all-targets -D warnings | 1 |

这张表就是「动作 2 周报」的第一版：`gate-static-lite` 占了 6/20，且它内部有 17 条 `continue-on-error`——汇总判定能把它判红，但**看不出是 17 条里的哪一条**。下一步应当让汇总步在红的时候把失败子项名字打到 summary 首行，否则看 run 的人还得点进去数。

## 六、动作落地建议（按性价比）

1. **给汇总步补「失败子项直出」**：`gate-static-lite` / `frontend-gate` / `error-silent-gate` 的汇总步现在只输出表格，失败时把 `❌` 行提到 summary 顶部。改动 3 处，直接减少「点进去数」的成本。
2. **加守卫而不是加注释**：新增 `scripts/ci/check-continue-on-error-covered.mjs`——凡出现 `continue-on-error: true` 的步，其 `steps.<id>.outcome` 必须在同 job 的汇总判定里出现，或在同 job 内带 `# advisory:` 标注；否则退出非零。这比给 15 处补散文更耐用（新加的静默项会被拦）。
3. **夜间错峰**：把 `ci.yml` schedule 与 `ai-tests` 的 02:00/02:30 错到 21:00/21:30 UTC（本地凌晨 5 点前后不挤），`e2e` 与 `e2e-web` 保持 03:00 前后。
4. **周报落地**：把第五节的统计做成 `docs/audit/<年-月>/ci-failure-weekly-<date>.md`，用 `gh api .../jobs` 聚合，30 条 run 一次即可，不引入新服务。

## 七、复跑命令

```bash
cd D:/tywork/TOPEMS

# 容量
wc -l .github/workflows/ci.yml; wc -c .github/workflows/ci.yml
grep -c 'continue-on-error' .github/workflows/ci.yml          # 含注释，33
grep -rn "cron:" .github/workflows/*.yml | grep -v '^\s*#'    # 9

# 每个 job 的 continue-on-error 是否被汇总收集（本轮的判据）
python3 - <<'PY'
import io,re
L=io.open('.github/workflows/ci.yml',encoding='utf-8').read().splitlines()
jobs=[(i+1,m.group(1)) for i,l in enumerate(L) if (m:=re.match(r'^  ([A-Za-z0-9_-]+):\s*$',l))]
for i,l in enumerate(L):
    if not re.match(r'^continue-on-error:',l.strip()): continue
    ln=i+1; job=[n for jl,n in jobs if jl<=ln][-1]
    sid=None
    for k in range(i-1,max(i-10,0),-1):
        m=re.match(r'^\s+id:\s*([A-Za-z0-9_-]+)\s*$',L[k])
        if m: sid=m.group(1); break
    jend=min([jl for jl,_ in jobs if jl>ln] or [len(L)])-1
    cov=sid and f'steps.{sid}.outcome' in '\n'.join(L[ln-1:jend])
    print(ln,job,sid,'covered' if cov else 'NOT-COVERED')
PY

# 最近 20 条 CI run 的失败 job（Windows 侧 gh 已登录）
gh run list --workflow CI --limit 20 --json databaseId \
  | jq -r '.[].databaseId' \
  | while read id; do gh api "repos/paulwy/TOPEMS/actions/runs/$id/jobs" \
      --jq '.jobs[]|select(.conclusion=="failure")|.name'; done | sort | uniq -c | sort -rn
```

## 八、本批未做

- 第 6 节四条建议里已落地第 1、2 条（见第九、十节）；第 3 条（cron 错峰）未做：改 cron 要走「先合 PR 再改分支保护」的顺序（`AGENTS.md` 已写死），且影响所有在跑的 PR，属于需要单独一批的变更。
- 第 4 条（周报落盘）已落地：`docs/audit/2026-12/ci-failure-weekly-2026-12-19.md`。

## 九、动作 1 已落地（2026-12-19）：三个汇总步「失败子项直出」

改的是 `ci.yml` 里三个汇总判定步，行为不变、只改可读性：

| 步骤 | 位置 | 改动 |
|---|---|---|
| `gate-static-lite` 汇总判定 | `ci.yml:764` | 原来只在失败时 `echo` 一行；现在把 17 条子门禁的结果写进 `$RUNNER_TEMP` 的 ROWS 文件，失败时先在 summary 顶部打 `### ❌ 静态检查合并组失败：<子项名>`，再输出表格 |
| `frontend-gate` 汇总判定 | `ci.yml:1730` | 原来边循环边写表格，红的名字只在表格里；改为先收集 `FAILED_ITEMS` + ROWS，再「横幅 → 表格」 |
| `error-silent-gate` 汇总判定 | `ci.yml:3454` | 同上，3 条子项 |

**为什么先写横幅再写表格**：`$GITHUB_STEP_SUMMARY` 是只追加的，没法回填，所以必须先把结论行写出去，表格跟在后面——这样打开 run 的第一屏就是「哪条红了」，不用点进 job 数 steps。同时失败行也从 `>&2` 改成 stdout 输出，步骤日志末尾就能直接看到。

**验证方式（可复跑）**：用 `yaml.safe_load` 确认 `ci.yml` 语法（46 个 job），再把三个汇总步的 `run` 单独取出来，把 `${{ steps.<id>.outcome }}` 替换成 `success` / `failure` / `skipped` 三种取值，设 `GITHUB_STEP_SUMMARY` 与 `RUNNER_TEMP` 后直接 `bash -e -c` 执行：

| 场景 | 三个 job 的一致表现 |
|---|---|
| 全绿 | rc=0，summary 只有表格，stdout 打印「全部通过」 |
| 一条 failure | rc=1，summary 首行是 `### ❌ <组名>失败：<子项名>`，表格在次行 |
| 一条 skipped | rc=0（skipped 不算红），表格里标 `⏭` |

9 个场景（3 job × 3 取值）全部符合预期，判据落在「横幅在 summary 首行」与「rc 与 failure/skipped 语义一致」上。

## 十、动作 2 已落地（2026-12-19）：`continue-on-error` 静默红守卫

> **本节已撤回（2026-12-19 同日）。** 落地后核对发现仓库既有 `scripts/ci/check-nonblocking-aggregation.mjs` 守的是同一件事（判据更全：R1–R5 含 `if: always()` 与 changed-only 跳过），本节新建的脚本是重复实现。脚本、两处 `lefthook` 接线、`run-gate-selftests.sh` 的自证登记、`ci.yml` 里的 `# advisory:` 标注全部撤回，收敛回既有门禁的 `# nonblocking-ok:` 语法。原因与教训见 10.1；下面保留原文作为决策记录。

新增 `scripts/ci/check-continue-on-error-covered.mjs`，把第三节的「27 收集 / 1 advisory」这个人工结论变成每次提交都会重算的机器判据。

**为什么按行扫描而不是解析 YAML**：`continue-on-error` 的位置信息是这条门禁的全部价值（要告诉人「哪一行会静默红」），而 YAML 解析后注释与行号都会丢；用行扫描配四个锚点（job `^ {2}name:` / step `^ {6}- ` / 键 `^ {8,}continue-on-error:` / 标注 `# advisory:`）就能既留行号又不必维护一份 schema。

**判据（三选一即通过，全不满足才判红）**：

| 结果 | 含义 |
|---|---|
| `pass-covered` | 步骤带 `id:`，且同 job 内出现 `steps.<id>.outcome` 或 `steps.<id>.conclusion` → 失败会被汇总步读走，job 会红 |
| `pass-advisory` | 步骤块内或紧邻上方 15 行有 `# advisory: <理由>`，理由不少于 6 字 → 显式声明「只提示不判红」 |
| `skip-expr` / `skip-false` | 取值是 `${{ ... }}` 表达式或非 true → 不构成本条门禁的判据范围 |

**当前全量结果**：15 个工作流 / 28 条 —— 已收集 27、advisory 1（`ci.yml` 的 `sqlx-cache`，按第 3 节结论标注）、问题 0。

**接入**：`lefthook.yml` pre-commit 新增 `continue-on-error-covered`（`glob` 限定 `.github/workflows/*.yml|yaml`，`--changed-only`），pre-push 新增同名全量任务；`docs/ci/gate-index.md` 由 `gen-gate-index.py` 重生（`--check` PASS）；`run-gate-selftests.sh` 登记自证，`gate-selftest-coverage.py --check` 回到 71/71。

**自证夹具反证的是「门禁自己会不会空转」**：`good.yml`（1 收集 + 1 带理由 advisory）必须 0 问题，`bad.yml`（未收集、理由过短、无 id、表达式取值混排）必须精确报 4 条并跳过 1 条表达式、1 条 `false`。只有正向夹具的门禁，改一行正则就会变成恒绿。

**复跑**：

```bash
node scripts/ci/check-continue-on-error-covered.mjs              # 全量，0.02s 级
node scripts/ci/check-continue-on-error-covered.mjs --changed-only
node scripts/ci/check-continue-on-error-covered.mjs --selftest
node scripts/ci/check-continue-on-error-covered.mjs --json       # 逐条落 file/line/job/verdict
```

未做：`gate-selftest-coverage-baseline.json` 的基线仍是 70，脚本提示可 `--write-baseline` 提到 71；本批不动基线文件，避免与「不许改基线换绿」的纪律混淆，留给下次专门提。

### 10.1 补记（同日）：这条门禁与既有 `check-nonblocking-aggregation.mjs` 重复

落地后做「同类红只开一处」的惯例核对时发现：仓库里**已经有**一条守同一件事的门禁——`scripts/ci/check-nonblocking-aggregation.mjs`，判据 R1–R5（每步必须有 `id`、必须被汇总步读 `steps.<id>.outcome`、汇总步必须 `if: always()`、放行必须写 `# nonblocking-ok: <理由>`、changed-only 的跳过要能被区分），`--selftest` 9 条反证全过；实跑结果 **15 个 workflow / 34 步：33 步被汇总覆盖 + 1 步 `# nonblocking-ok`（正是 `sqlx-cache`）/ 问题 0**，与本节门禁的 27+1 结论一致。

也就是说第十节新建的 `check-continue-on-error-covered.mjs` 是**同判据的第二实现**，且放行语法不同（`# advisory:` vs `# nonblocking-ok:`）。两条门禁同时挂在 pre-commit 上，等于同一件事审两遍、维护两份豁免语法——这本身违反「同一条红只开一处」。

**结论**：应当退掉第十节新增的脚本与两处 lefthook 接线（保留 `ci.yml` 的 `# advisory:` 注释无害，但与既有 `# nonblocking-ok:` 并存会混淆，一并收敛），保留 B5-1 的横幅改造与本次 `quality-gate` 的单一清单化——那两处是真缺陷，既有门禁管不到。复盘教训：**新写守卫前先 `grep -l continue-on-error scripts/ci/`**，方案里的「未写守卫」是 12-14 的旧判断，12-19 已经不成立。

**已执行（2026-12-19）**：删除 `scripts/ci/check-continue-on-error-covered.mjs`（365 行），撤回 `lefthook.yml` 的 pre-commit / pre-push 两处 `continue-on-error-covered`，撤回 `run-gate-selftests.sh` 的自证登记，`ci.yml` 的两行 `# advisory:` 换成指向既有 `# nonblocking-ok:` 的说明注释。复跑：`check-nonblocking-aggregation.mjs` PASS（15 workflow / 34 步：33 覆盖 + 1 免检 + 0 问题）、`--selftest` 9/9；`gen-gate-index.py --check` PASS；`gate-selftest-coverage.py --check` 70/70（回到加脚本之前的数）。
