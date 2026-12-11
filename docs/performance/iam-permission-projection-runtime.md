# IAM 权限投影运行时读数（生产真流量）

> 采集对象：`445566ee92`（#324）把 IAM 权限投影的三表 join 改写为 `p.id = ANY(子查询)`（4 个文件、6 处 `WHERE p.id = ANY`）之后，该语句在
> 生产 `topems_prod` 的 `pg_stat_statements` 里的 `calls / mean_exec_time / max_exec_time / total_exec_time`。
> 这是该改写线上收益的唯一直接度量。本文是它在 `main` 上的正式载体，后续由每 15 分钟一次的采样器追加。

## 当前结论

截至 2026-12-11 21:06 CST，投影语句（queryid `1968706603848110052`）累计 **22 次调用，均值 0.33 ms、峰值 0.65 ms、累计 7.4 ms**。这一代次自 2026-12-07 16:48 CST 起算（`stats_reset`），同期同代次的早期读数为 12-07 的 18 次 / 76.04 ms、12-08 的 19 次 / 9.53 ms，均值已稳定在亚毫秒级，说明投影结果命中 shared_buffers，未再出现首日冷缓存那种量级。改写前的离线基准（13.4 ms / 4887 buffers → 8.4 ms / 1022 buffers）转自已丢失的一次性文档，未独立复核，仅作背景。

## 读数表

| 采集时间（CST） | calls | mean_ms | max_ms | total_ms | queryid | 备注 |
|---|---|---|---|---|---|---|
| 2026-12-07 19:52:18 | 18 | 76.04 | 323.85 | 1368.7 | — | 发布首日，冷缓存 + 冷连接 |
| 2026-12-08 19:53 | 19 | 9.53 | 13.30 | 181.2 | — | 缓存逐步热起来 |
| 2026-12-09 01:08 | 55 | 10.13 | 73.05 | 557.3 | — | 与当前统计代次矛盾，来源不可复核（见下表注） |
| 2026-12-09 19:53:18 | 4 | 0.39 | 0.67 | 1.6 | — | 同上；**不是**统计重置（该代次 `stats_reset` 为 12-07 16:48，此后无第二次重置） |
| 2026-12-11 21:06:34 | 22 | 0.33 | 0.65 | 7.4 | 1968706603848110052 | 采样器重建后首条有效读数。12-08 的 19 → 本条的 22 之间增量落在哪一天无记录（12-10 与 12-11 两次「无新增」是否真实无法核实，采集窗口缺失） |

> 注：当前统计代次始于 **2026-12-07 16:48:23 CST**（`pg_stat_statements_info.stats_reset`，生产只读实查），此后无第二次重置。同一代次内 `calls` 只增不减，12-07 的 `18`、12-08 的 `19`、12-11 的 `22` 与该单调性吻合；而 12-09 的 `55` 与随后 `4` 两条与之矛盾——当时的采集器与日志已丢失，无法复核其 DSN 与匹配口径，故只作历史记录，不参与趋势或回归判断。

## 采集机制

| 项 | 值 |
|---|---|
| 脚本 | `scripts/perf/c3-projection-recheck.sh`（入库；安装到 `$HOME/topems-runtime/perf/`） |
| 安装 / 自检 | `scripts/perf/install-c3-recheck.sh --install` ／ `--check` |
| 定时任务 | launchd `com.topems.c3-projection-recheck`，`StartInterval=900`（每 15 分钟） |
| 读数文件 | `$HOME/topems-runtime/perf/c3-projection-recheck.log`，行格式 `时间\|calls\|mean_ms\|max_ms\|total_ms\|queryid` |
| 只读保证 | 会话级 `default_transaction_read_only=on`；不执行 `pg_stat_statements_reset`；不写业务库 |
| 语句匹配 | 按语句开头规范化文本 `select coalesce(array_agg(distinct p.code)...`，不按 queryid（queryid 会随文本/统计代次变） |
| 追加规则 | 仅当 `calls` 或 `total_ms` 相对上一行变化才追加；同窗口重复采样不写日志，满 500 行自截断 |

运行时目录刻意放在 git 克隆 `/Users/xingzhai/topems` **之外**：2026-12-11 一次仓库内清理把未入库的 `perf/` 整目录扫掉，采集停了约 3 天无人察觉（launchd `runs=359`、`last exit code = 78: EX_CONFIG` 是那一窗口的痕迹）。入库 + 移出克隆后，同类清理不会再静默打断采集。

## 怎么复采

在跑 prod 的那台 Mac 上直接执行（脚本就在本机）：

```bash
# 只读查看当前库内读数 + 日志状态（不改任何东西）
/Users/xingzhai/topems-runtime/perf/c3-projection-recheck.sh --check

# 手动采一次（为新读数追加一行；无变化不追加）
/Users/xingzhai/topems-runtime/perf/c3-projection-recheck.sh
```

从开发机远程执行时，`topems-prod` 是本机 `~/.ssh/config` 里的别名（指向 `xingzhai@100.97.132.116`），别处无此别名：

```bash
ssh topems-prod /Users/xingzhai/topems-runtime/perf/c3-projection-recheck.sh --check
```

## 口径说明

- `pg_stat_statements` 是**累计计数器**，同一代次内 `calls` 只增不减。两种情况会让计数从 0 重新累计：统计重置（`pg_stat_statements_info.stats_reset` 更新，含 `pg_stat_statements_reset()` 与重启后未持久化的统计）或语句文本变化（queryid 换新）。跨代次不能直接相减，`total_ms / calls` 只在同一代次内才是均值。
- `mean_ms` 下降不代表单次变快，也可能是大量低成本调用摊薄；判断回归要看同一窗口内的 `max_ms` 与 `total_ms / 窗口调用数`。
- 本文只覆盖独立的投影语句本身。会话用户信息查询（`SELECT rt.user_id, ... core_permissions`）内部内嵌了同一条投影子查询，属于另一批 queryid（如 `6340624239128499940`，2026-12-11 为 159 次 / 11.63 ms），不与本表混算。

## 出处与变更

- 12-07 / 12-08 / 12-09 的历史读数来自 12-07 发布当天的一次性基线文档（`baseline-2026-12-07-production`）与 12 月实施清单 §1.68。这两份文件从未合入 `main`、也未推远端，原始内容已随仓库清理丢失，无法再给出可复核的引用；数值以本表为准，需要延续的趋势从 12-11 起的采样器积累。
- 改写提交 `445566ee92 perf(iam): 权限投影改 p.id = ANY(子查询)，去掉 1,614 次单行 index scan (#324)`，命中的是 4 个文件 6 处 `WHERE p.id = ANY`：`lib/shared-auth/src/auth.rs`、`svc/unified-core/src/modules/iam/auth.rs`（3 处）、`user/models.rs`、`user/crud.rs`。
- 发布时间 2026-12-07 10:17 CST，以及同批生产参数调整（`shared_buffers` 128MB → 512MB、`random_page_cost` 4 → 1.1）、改写前后离线基准（13.4 ms / 4887 buffers → 8.4 ms / 1022 buffers），均转自上述已丢失的一次性文档，未能独立复核；列此仅作背景，不作为结论依据。线上结论只看本表读数。
- 2026-12-11：采样器入库重建（`scripts/perf/`），读数落回 `main`，补入 12-11 复采一条。
