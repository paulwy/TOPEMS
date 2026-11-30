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
2. R3 九条归属并行会话，两种改法二选一，**都不需要造权限码**：
   - 真管理员专属：在 `#[utoipa::path]` 上方 5 行内加一行 `// gate: admin-only`（工具链原生认可的显式声明口），声明与函数体行为一致；
   - 有正式权限码：把空的 `security(("BearerAuth" = []))` 换成 `security(("BearerAuth" = ["<域>:admin"]))`。

   注意现状：这 10 条已经有 `security(("BearerAuth" = []))`，缺的是「管理员」这一层语义，不是缺注解——判据是 `(utoipa 声明 admin || 函数体判管理员) && 无 gate 注释`。
3. R5 按「每个 path 必须显式声明鉴权策略」统一收口：
   - 公开端点（健康/信息/metrics/插件）显式写 `security(())`，使 Swagger 正确显示为无鉴权；
   - 受保护端点补 `security(("BearerAuth" = ["<perm>"]) )`，无权限码的至少 `security(("BearerAuth" = []))`；
   - 建议分服务批量推进，先补 17 条公开端点（低风险、纯声明），再按服务清 341 条。
4. 在 358 清零前，任何「OpenAPI 注解补齐」类提交都应在本地先跑一次 `node scripts/ci/perm-matrix-toolkit.cjs ci-report`，不要只看 vitest。

---

# 附：2026-11-30 运行态巡检发现（与权限门禁无关，同一轮发现）

## P1 · 网关 `/api/search` 丢失供应商投影

现象（全部经实测，服务已在 `start-all` 后 30/30 在线）：

| 入口 | `keyword=供应商` | `keyword=SUP-2f32f0cf` | `keyword=测试` |
| --- | --- | --- | --- |
| 网关 `:8099/api/search` | 0 条 | 0 条 | 0 条 |
| 检索服务 `:8082/api/search` | 20 条 | 有 | 4 条 |

- 网关只返回 `module=user` 的结果，任何供应商词（含精确编码）都是 0；中文与 ASCII 都试过，`x-tenant-id` 换零租户/业务租户结果相同。
- 同一份 `svc/search/src/handlers.rs`（查 `public.search_entity_projections`），服务直连正常，网关直连异常；`topems-server` 二进制 `20:08` 晚于全部相关源码 mtime，排除「二进制陈旧」。
- 数据侧健康：投影 288（tenant …0001）+ 1（…0000）与在册数一致；`search_entity_projections_v2` 只是双写副表（`projection.rs` 明确「不切查询」）；RLS 策略对 `app.tenant_id='…0001'` 放行。
- 未定论：网关以模块形式内嵌 search（`svc/server/src/modules/search_real_module.rs`，`enable_request_context:false`），怀疑其内嵌形态的租户上下文/装配与服务独立进程不一致，导致投影查询陷入「查不到」而非报错。属并行会话正在推进的检索装配范围，未改动其代码。

**处置**：冒烟脚本已加分层定位，网关为 0 时自动直连 `:8082` 对照，输出指向网关装配而不是让人误判投影坏了。

## 运维事实：镜像/二进制会静默陈旧

- 本轮 `start-all` 后 reconcile 报 `backfill MDM 快照端点返回 404`：`target/release/topems-master-data`（11-29 22:40）不含 `internal/searchable-snapshot` 路由字符串，说明该二进制不是从当前源码构建；`cargo build --release -p topems-master-data` 重建 + `restart master-data --force` 后，路由返回 401（需认证，符合预期），reconcile 恢复为 `源快照 313 条 → 补写 313 行`。
- 结论：判定「服务是不是最新代码」不能只看进程启动时间，要看二进制里有没有对应符号/字符串；改完接口先 `strings` 校验再重启。

## 冒烟脚本升级（本轮）

1. 投影期望值不写死：改为与 `master_data.mdm_suppliers` 在册数比对（新增供应商不再误报）。
2. 分类契约收紧而非放宽：NULL 允许（新建未分类，前端显示 `-`）并作为 INFO 报出；非空值必须命中 `mdm_supplier_categories` 的码或中文名，漏出原始码才算失败——这才是当初「分类列恒为 -」那类问题的正确断言。
3. 计数查询加 `SET app.rls_system='on'`：`topems_owner` 受 FORCE RLS 约束，不设 GUC 会把 288 数成 0。
4. 网关为 0 时自动直连 `:8082` 做分层定位（DIAG 行）。

## P1 根因（已定位）：运行态二进制混入了 `main` 分支的构建产物

证据链：

1. 网关 `/api/search` 只回 `module=user`，供应商词（含精确编码）全 0；同一份 `svc/search/src/handlers.rs` 在 8082 独立进程里同一关键词返回 20 条。
2. `strings target/release/topems-server`：**`supplier-management` = 0 次、`搜索投影` = 0 次**（这两串是当前 `handlers.rs` 里实打实的字面量），而 `search_entity_projections` 出现 20 次（来自其它代码）。⇒ 该二进制里根本没有本分支的供应商检索分支，也就不会有「搜索投影失败」这类日志，与「无报错但返回 0」完全吻合。
3. 项目目录里存在**第二份 checkout**：`/Users/air/TOPEMS/TOPEMS`，分支 `main`、HEAD `a59d99878`（2026-11-29 03:14），其中 `svc/search/src/handlers.rs` 里 `search_suppliers` 出现 **0 次**——本分支的供应商检索工作没有进 `main`。
4. 同一批二进制里，`topems-master-data`（11-29 22:40）缺少 `internal/searchable-snapshot` 路由字符串，同源问题。

结论：`target/release/` 下的 `topems-server`、`topems-master-data` 是从 `main` 那份代码构建的，而 `topems-search`（8082）是本分支构建的——**同一套运行栈里混了两个分支的二进制**，表现就是「服务直连正常、网关走旧代码」。

**处置口径**：不要靠重启解决，也不要只重建单个 bin。等当前 `cargo` 释放后，从**本仓库、本分支**一次性重建 `topems-server` + `topems-master-data`（必要时含 `topems-search`、`topems-erp`），再 `restart server --force`；重建后用 `strings` 校验 `supplier-management` 存在再重启。
**防复发**：`/Users/air/TOPEMS/TOPEMS` 这份嵌套 checkout 是错源的头号风险，建议移出仓库目录（如 `~/work/TOPEMS-main`），避免脚本或人再从这里拷二进制。

## P1 已修复（实测）

从本仓库本分支重建 `topems-server` + `topems-master-data`（13m48s），`restart` 后：

| 入口 | `供应商` | `测试` | `SUP-2f32f0cf` |
| --- | --- | --- | --- |
| 网关 8099 | 20（全 supplier） | 4（1 product + 3 supplier） | 1（supplier） |

`scripts/test/smoke-supplier-search.sh` 全绿 `SMOKE OK`（6 段：健康 5/5、token、检索内容含分类+信用、投影 288=在册、事件流消费者 1/pending 0/lag 0、列表字段域内）。

样例：`测试**供应商**-ace336 | 编码 SUP-ace336fe | 分类 原材料 | 信用 AAA | 联系人 | active`。

**遗留审计项**：`target/release/` 下仍可能有其它从 `main` 构建的 bin（本轮只确认并重建了 `topems-server`、`topems-master-data`）。收口动作是等并行会话停手后跑一次全量 `--bins` 重建，之后每轮改接口都先 `strings` 校验再 `restart`。

## 收尾结论（2026-11-30 晚）

1. **嵌套 checkout 已移出仓库**：`/Users/air/TOPEMS/TOPEMS` → `~/.Trash/TOPEMS-main-copy-20261130`。
   移前核过：工作树 0 改动（含未跟踪）、`main` 仅落后 origin 46 个提交（无本地领先提交）、
   无 `target/`、`node_modules/`、`.env` 等唯一产物，忽略文件只有一个 `.DS_Store`。⇒ 技术上可直接
   `rm -rf`，实际用废纸篓保留可恢复性。
2. **全量 `--bins` 重建：不做，理由改为「按需重建 + 守卫」**。核查发现 Nov 29 那批 28 个 bin
   本身就是本分支构建的（`topems-erp`/`topems-search` 都含 `searchable-snapshot` 这个本分支独有串），
   只有 `topems-server`、`topems-master-data` 混入了 `main` 构建，已在 21:11 前重建。此刻跑全量重建
   会把并行会话未提交的半成品编译进全部 30 个服务，风险大于收益。
3. **新增守卫** `scripts/ops/verify-binaries.sh`：查 4 个关键服务二进制里是否含本分支标记串，
   顺带提示「源码新于二进制」的未生效改动；已实测 4/4 PASS。
