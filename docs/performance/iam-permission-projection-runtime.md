# IAM 权限投影运行时读数（生产真流量）

> 采集对象：`8e0e6a606` 把 IAM 权限投影的 5 处三表 join 改写为 `p.id = ANY(子查询)` 之后，该语句在
> 生产 `topems_prod` 的 `pg_stat_statements` 里的 `calls / mean_exec_time / max_exec_time / total_exec_time`。
> 这是该改写线上收益的唯一直接度量。本文是它在 `main` 上的正式载体，后续由每 15 分钟一次的采样器追加。

## 当前结论

截至 2026-12-11 21:06 CST，投影语句（queryid `1968706603848110052`）累计 **22 次调用，均值 0.33 ms、峰值 0.65 ms、累计 7.4 ms**。改写前离线基准是 13.4 ms / 4887 buffers，改写后 8.4 ms / 1022 buffers；线上均值已稳定在亚毫秒级，说明投影结果命中 shared_buffers，未再出现首日冷缓存那种量级（12-07 首条采样 mean 76.04 ms）。

## 读数表

| 采集时间（CST） | calls | mean_ms | max_ms | total_ms | queryid | 备注 |
|---|---|---|---|---|---|---|
| 2026-12-07 19:52:18 | 18 | 76.04 | 323.85 | 1368.7 | — | 发布首日，冷缓存 + 冷连接 |
| 2026-12-08 19:53 | 19 | 9.53 | 13.30 | 181.2 | — | 缓存逐步热起来 |
| 2026-12-09 01:08 | 55 | 10.13 | 73.05 | 557.3 | — | 凌晨批量流量拉高 calls |
| 2026-12-09 19:53:18 | 4 | 0.39 | 0.67 | 1.6 | — | calls 由 55 掉到 4：此前 `pg_stat_statements` 被重置过，计数从头开始 |
| 2026-12-11 21:06:34 | 22 | 0.33 | 0.65 | 7.4 | 1968706603848110052 | 采样器重建后首条有效读数；12-10 那次「无新增」是采集器已死导致的假阴性 |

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

```bash
# 只读查看当前库内读数 + 日志状态（不改任何东西）
ssh topems-prod /Users/xingzhai/topems-runtime/perf/c3-projection-recheck.sh --check

# 手动采一次（为新读数追加一行；无变化不追加）
ssh topems-prod /Users/xingzhai/topems-runtime/perf/c3-projection-recheck.sh
```

## 口径说明

- `pg_stat_statements` 是**累计计数器**，`calls` 只增不减，但会被统计重置归零（上表 12-09 的 55 → 4 即此）。因此跨 reset 的 `calls` 不能直接相减，`total_ms / calls` 才是该统计代次内的均值。
- `mean_ms` 下降不代表单次变快，也可能是大量低成本调用摊薄；判断回归要看同一窗口内的 `max_ms` 与 `total_ms / 窗口调用数`。
- 本文只覆盖独立的投影语句本身。会话用户信息查询（`SELECT rt.user_id, ... core_permissions`）内部内嵌了同一条投影子查询，属于另一批 queryid（如 `6340624239128499940`，2026-12-11 为 159 次 / 11.63 ms），不与本表混算。

## 出处与变更

- 原载体是 12-07 发布当天的一次性基线文档 `docs/performance/baseline-2026-12-07-production.md`「发布与验证（10:17 CST）」节 + `docs/audit/2026-12/代码优化实施清单-2026-12-06.md` §1.68。这两份文件从未合入 `main`，只存在于历史快照分支 `ci/green-main-20261203`（与 `main` 分叉逾万提交），不再回捞；本文承接其中的读数与结论。
- 改写提交 `8e0e6a606`（`lib/shared-auth/src/auth.rs`、`unified-core/iam/{auth.rs,user/models.rs,user/crud.rs}`）；同批生产参数调整：`shared_buffers` 128MB → 512MB、`random_page_cost` 4 → 1.1。发布时间 2026-12-07 10:17 CST。
- 2026-12-11：采样器入库重建（`scripts/perf/`），读数落回 `main`，补入 12-11 复采一条。
