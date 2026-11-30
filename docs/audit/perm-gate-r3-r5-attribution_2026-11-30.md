# 权限门禁 R3/R5 红点归因（2026-11-30）

## 一句话结论

HEAD 门禁是绿的；工作区的 `R3=10`、`R5=358` 全部来自并行会话未提交的改动，其中 R3 是 9 个管理端 handler 缺显式注解，R5 是「OpenAPI 注解补齐」把原本没被扫描的 handler 暴露出来——不是鉴权回归。

## 实测对照

| 环境 | R1 | R2 | R3 | R4 | R5 | R6 | 结论 |
| --- | --- | --- | --- | --- | --- | --- | --- |
| HEAD（干净 worktree） | 0 | 0 | 1 | 0 | 0 | 0 | `RC=0` 通过 |
| 当前工作区 | 0 | 0 | 10 | 0 | 358 | 0 | `RC=1`，仅 R3 断言失败 |

R3 基线为 8：HEAD 只用掉 1，工作区超到 10。

## R3 十条明细（判据均为 `body-admin-call`：函数体里自己判管理员，`#[utoipa::path]` 上没有 `security(...)` / `permission(...)`）

- `svc/finance/src/modules/mod.rs:8121` `list_expense_approvals`
- `svc/unified-core/src/modules/file/download.rs`：`39 download_file`、`221 preview_file`、`403 get_thumbnail`
- `svc/unified-core/src/modules/file/manage.rs`：`65 list_files`、`261 get_file`、`415 update_file`、`617 delete_file`、`794 move_file`、`976 copy_file`

十行 `git blame` 全部是 `Not Committed Yet 2026-11-30`，即这十个属性块是工作区新增的；HEAD 上唯一命中是 `svc/wms/src/modules/stock_take.rs:937 cancel_stock_take`。

## R5 为什么从 0 涨到 358

规则实现是「扫 `#[utoipa::path]` 块，块内既无 `permissions?(` 也无 `security(` 就记一条」。HEAD 上这批 handler 大多根本没有 `path` 注解，压根不进入扫描；并行会话把 OpenAPI 注解补上之后，缺口一次性显形。

分布：

- 按服务：`mes 84`、`pm 56`、`ai 55`、`mobile 45`、`unified-core 37`、`finance 34`、`ehs 30`、`wms 14`、`analytics 2`、`integration 1`
- 按路径：`/api/...` 占 215 条；其余为 `quality`、`hazardous-materials`、`sync-records`、`process-flows` 等模块内路径
- 其中健康/信息/metrics/插件类疑似公开端点 17 条，其余 341 条需要有明确鉴权策略

## 门禁链路差异（为什么本地只看到 R3 红）

- 单测 `apps/web/src/__tests__/permission-matrix-guard.test.ts` 只断言 `R1/R2/R3 ≤ baseline`，R4/R5/R6 仅打印 WARN；
- CI `.github/workflows/ci.yml:1318` 跑 `node scripts/ci/perm-matrix-toolkit.cjs ci-report`，STRICT 默认 `R5>0 → exit 1`。

即：本地绿、CI 红是分叉的，R5 必须在提交前收口，否则合并即 CI 失败。

## 处置口径（已定，不接受两种偷懒做法）

1. 不调高 R3 基线、不把 R5 从 STRICT 降级为 WARN——那和「checksums 自举」属同类错误，等于给缺失的权限声明盖章。
2. R3 九条归属并行会话：补 `security(("BearerAuth" = [...]))` 或 `permission(...)`，与新增 OpenAPI 注解同一个提交完成。
3. R5 按「每个 path 必须显式声明鉴权策略」统一收口：
   - 公开端点（健康/信息/metrics/插件）显式写 `security(())`，使 Swagger 正确显示为无鉴权；
   - 受保护端点补 `security(("BearerAuth" = ["<perm>"]) )`，无权限码的至少 `security(("BearerAuth" = []))`；
   - 建议分服务批量推进，先补 17 条公开端点（低风险、纯声明），再按服务清 341 条。
4. 在 358 清零前，任何「OpenAPI 注解补齐」类提交都应在本地先跑一次 `node scripts/ci/perm-matrix-toolkit.cjs ci-report`，不要只看 vitest。
