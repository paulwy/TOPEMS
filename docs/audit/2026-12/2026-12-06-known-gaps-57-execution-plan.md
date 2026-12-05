# 剩余 57 条假缺口执行清单（2026-12-06）

接 #97 / #102 两轮 route-graph 契约面收紧（83→57）。本清单把剩余 57 条按「可处置方式 + 影响面」分成 4 批，每批一个 PR，全部以 `check-openapi-coverage --live-csv` 待办 0 收口。

## 总览

| 批次 | 类别 | 条数 | 处置 | 是否需要起进程 | 预估 |
|---|---|---|---|---|---|
| 1（P0） | communication 旧路径组 | 20 | 转设计豁免（`standalone-legacy`） | 否 | 0.5 天 |
| 1（P0） | communication `/im/locations/*` | 2 | 转设计豁免（独立部署真路由，前缀本为 `/im/`） | 否 | — |
| 2（P1） | WebSocket 双前缀 `core/ws` + `ws/*` | 8 | 先核实 mirror 是否注释/未启用，再定「豁免 or 删 mirror 路由」 | 是（8000 / 8040） | 1.5 天 |
| 2（P1） | SSE `/api/sse/*` | 2 | 核实 `public_routes` 是否进 `base_router` | 是（8040） | 0.5 天 |
| 2（P1） | lims calibration 3 条 | 3 | 核实独立部署实现，属实则转豁免，否则删 | 是（lims 端口） | 0.5 天 |
| 2（P1） | doc checkout 2 条 | 2 | 沿用 `spec-undelivered.json`，转豁免 | 否 | 0.2 天 |
| 3（P2） | ai/search `mcp*` 3 条 | 3 | 扩 `system-root` 规则（`/mcp` 挂进程根） | 否 | 0.5 天 |
| 3（P2） | `metrics`/`health/detailed`/`api-docs` 漏网 6 条 | 6 | 扩 `system-root` 规则到 `routes.rs`/`mod.rs`/`embedded.rs` | 否 | 0.5 天 |
| 3（P2） | plugin-health 双 `/api` 拼接 2 条 | 2 | 加「路径含两个 `/api/` 段」误拼规则 | 否 | 0.3 天 |
| 3（P2） | integration external-erp 3 条 | 3 | 核实 `create_routes` 是否被聚合面复用 | 是（integration 端口） | 0.5 天 |
| 3（P2） | `/audit-logs` 2 条 | 2 | 查哪些服务挂了 bootstrap audit router | 否 | 0.3 天 |
| 4（P3） | dev/internal/bi-mes ws 4 条 | 4 | 逐条判定「内部端点 → 豁免」或「死代码 → 删」 | 否 | 0.5 天 |

## 批次 1（P0）：communication 22 条

**现状**：`svc/communication/src/main.rs` 337 行把 `notification_read` / `notification_write` / `im_routes` merge 进主 Router，主 Router nest 到 `/api/communication`。聚合面（server 的 `communication_real_module.rs`）按前端三子客户端 base（`/api/communication/{notification,im,mail}`）手写路由，不复用 `create_routes`，因此独立部署的 `/notify/*`、`/locations/*` 在 8000 上不存在。

**判据**（已核）：前端零消费 —— `apps/web/src` 里没有 `/notify/`、`/locations/geofences`、`pois/search` 的调用；仅 `NotificationDashboardPage.tsx` 注释提到 `/notification/notification/channels`（双前缀，与这 7 条单前缀路径不同）。

**动作**：
1. `/api/communication/notify/*`（5）、`/locations/*`（7）、`/notification/channels*`（7）、`/pois/search`（1）→ 追加进 `docs/api/openapi-baseline-gaps.json` 的 `classification.design_exemptions`，reason 写 `standalone-legacy: 独立部署 svc/communication 提供，聚合面按客户端子路由重写；前端零消费`。
2. `/api/communication/im/locations/*`（2）→ 同上，reason `standalone-only: 独立部署前缀即 /im/locations，聚合面不镜像`。
3. 台账补一节，附前端零消费证据（grep 命令与结果）。

**验收**：known-gaps 22→0，coverage 待办仍 0、设计豁免 166→188。

## 批次 2（P1）：实时链路

**WS 8 条**（`/api/core/ws/core/{im,notifications}`、`/api/core/ws/healthz`、`/api/core/ws/{p}/{p}`、`/api/ws/{core/notifications,healthz,mes/dashboard,{p}/{p}}`）：
1. 先看 `svc/unified-core/src/routes/mod.rs` 的 `public_routes` 是否被 embed 进 `base_router`（注释里提到「嵌入模式此前因 public_routes 不入 base_router 而整体丢弃」）。
2. 看 `svc/server/src/modules/unified_core_real_module.rs` / `mes_real_module.rs` 的 `/ws/*` 是否在 `#[cfg(feature)]` 关闭分支里。
3. 判定：未启用/被注释 → 删该 mirror 路由或转豁免；真启用 → 补进 spec。

**SSE 2 条**（`/api/sse/connect`、`/api/sse/session/{session_id}`）：`routes/mod.rs` 里路径写死 `/api/sse/*`，与 `api_prefix=/api/core` 组合后成为 `/api/core/api/sse/...`？实际 full 是 `/api/sse/*`（说明走了根级），需起 8040 用 `curl -X OPTIONS` 实测。

**lims calibration 3 条**（`/api/lims/calibration-records`、`/calibration-schedules`、`/calibrations/overdue`）：路由在 `svc/lims/src/main.rs:348-356`，确认独立部署是否 nest 到 `/api/lims`；属实则转豁免（聚合面 lims mirror 未复用）。

**doc checkout 2 条**：`spec-undelivered.json` 已登记，转豁免即可（reason `undelivered`）。

## 批次 3（P2）：route-graph 规则扩展（纯代码，不碰服务）

1. `/mcp` 类：`svc/ai/src/dsh/mcp/handler.rs`、`svc/search/src/mcp.rs` 的 `/mcp`、`/mcp/sse` 挂进程根 → 在 `non_contract_reason()` 加 `system-root` 匹配（`{prefix}/mcp`、`{prefix}/mcp/sse`，来源文件 stem 含 `mcp`）。
2. `metrics`/`health/detailed`/`api-docs` 漏网 6 条（`/api/ai/health/detailed`、`/api/ai/metrics`、`/api/core/metrics`、`/api/metrics`、`/api/health/detailed`、`/api/portal/api-docs/openapi.json`）：把 R1 的 stem 白名单从 `main` 扩到 `main|routes|mod|embedded`，但保留「只在文件顶层 system/public router 中成立」的约束（`routes/mod.rs` 的 `/api/monitor/health` 等已特判，需回归测试防误杀）。
3. plugin-health 双 `/api` 拼接（`/api/plugin-health/{p}/api/plugins/health|info`）：加规则「full_path 中出现第二个 `/api/` 段且来自 nest 拼接」→ `malformed-join` 剔除。
4. integration 3 条、`/audit-logs` 2 条：先核实（`create_routes` 是否被 embedded 复用、哪些服务用 bootstrap audit router），再定豁免或补注。

## 批次 4（P3）：内部/调试

`/api/dev/runtime/{p}/register`、`/api/internal/im/rooms/{p}/access`、`/api/bi/ws/bi/dashboard/{p}`、`/api/mes/ws/mes/dashboard` —— 逐条确认是否内部端点（豁免）或死代码（删路由 + 删注解）。

## 通用起进程实测脚本

```bash
# 单服务实测（以 lims 为例，端口取各服务 Cargo.toml 默认/环境变量）
cargo run -q -p topems-lims &
for p in /api/lims/calibration-records /api/lims/calibration-schedules /api/lims/calibrations/overdue; do
  printf '%s -> ' "$p"; curl -s -o /dev/null -w '%{http_code}\n' -X OPTIONS "http://127.0.0.1:8100$p"
done
# OPTIONS 200/405 = 路由存在；404 = 未挂载

# 生成 AST 基线并复跑门禁
./target/release/route-graph --repo . --out /tmp/live-next.csv
node scripts/ci/check-openapi-coverage.cjs --live-csv /tmp/live-next.csv --prune-known-gaps
```

## 每批收口标准

`spec-floor-check` OK、`spec-superset-check` 丢失 0（新增删除项须登记 `spec-prune-allowlist.json`）、`inventory --check` / `docs-index --check` PASS、coverage 待办 0、known-gaps 只降不升、台账留痕（判据命令 + 读数 before/after）。

## 批次 1 执行结果（2026-12-06 已落地）

communication 22 条全部转设计豁免，`route-graph-known-gaps.json` 57→35。

**判据（可复现）**：
- 前端零消费：`grep -rn "/notify/\|/locations/geofences\|notify/read-all\|pois/search" apps/web/src` 无命中；`NotificationDashboardPage.tsx` 注释中的是 `/notification/notification/channels`（双前缀），与本批 7 条单前缀 `notification/channels*` 不同。
- 聚合面不复用 create_routes：`svc/server/src/modules/communication_real_module.rs` 按 `/notification`、`/im`、`/mail` 三子客户端手写路由；`svc/communication/src/main.rs:337-363` 的 `notification_read` / `im_routes` 只存在于独立部署。

**处置**：20 条 `standalone-legacy`（`notify/*` 5、`locations/*` 7、`notification/channels*` 7、`pois/search` 1）+ 2 条 `standalone-only`（`im/locations/*`），登记 `docs/api/openapi-baseline-gaps.json` 的 `classification.design_exemptions`（183→205），每条附 reason。

**读数**：missing 223 = 假缺口 35 + 设计豁免 188 + 待办 0；extra 0；`check-openapi-coverage --live-csv` PASS。

**遗留技术债（P3，不阻塞）**：独立部署的 `notify/*`、`locations/*` 既然前端零消费，可随下一次 svc/communication 清理一起删（需同步删 handler 与单测），删完这 20 条豁免即可退出 baseline。

## 批次 2 执行结果（2026-12-06 已落地）

实时链路 10 条全部收口，`route-graph-known-gaps.json` 35→25（AST 侧根治 8 条 + spec 补 2 条），无新增豁免。

**WS 8 条（`root-ws`，AST 侧根治）**：`unified-core` 的 `/api/core/ws/*` 4 条 + 聚合面 `server` 的 `/api/ws/*` 4 条，真实挂载都在**进程根** `/ws/*`。

- 源码依据：`svc/unified-core/src/routes/mod.rs:96-116` 把它们放在 `public_routes`（`create_routes` 后由 `main.rs` 直接挂进程根，不经 `nest(api_prefix,..)`）；`svc/server/src/modules/unified_core_real_module.rs:57-77`、`mes_real_module.rs:105-110` 的 `ws_routes` 也是 `.merge()` 到模块顶层，而模块由 `registry.merge_routes()` 平铺合并（`svc/server/src/registry.rs:174-178`，无 `nest`）。
- 线上实测（:8000 = `topems-unified-core` release）：`/ws/healthz` → 200、`/ws/core/notifications` / `/ws/core/im` / `/ws/mes/dashboard` → 400（缺 Upgrade 头，handler 存活）、`/api/core/ws/*` 与 `/api/ws/*` → 404、`/api/core/ws/__nope__` → 404（对照组）。
- 规则改动：`tools/route-graph/src/main.rs` 的 `non_contract_reason()` 新增第三类 `root-ws`（仅限 `crate ∈ {unified-core, server}` 且原始 `path` 以 `/ws/` 开头、`full_path ≠ path`），剔除明细落 `{out}.non-contract.txt`。业务服务自己的 ws（`/api/gis/ws/gis*`、`/api/mes/ws/mes/dashboard`、`/api/bi/ws/bi/dashboard/{id}`）写在各自 `/api/{svc}` 前缀下，不命中规则，仍在契约面。
- 读新证据：`auth_middleware` 的 `is_websocket_path()` 只认 `/ws/` 前缀（`lib/shared-auth/src/auth.rs:816`），前端 `useWebSocket.ts:84` 连 `host/ws/core/notifications`——两处都证明真实路径是根级 `/ws/*`，`/api/ws/*` 是 AST 前缀拼接假阳性。

**SSE 2 条（补 spec，非豁免）**：`/api/sse/connect`、`/api/sse/session/{session_id}` 路由早就挂着（`public_routes`，`/api` 前缀写死，实测 GET 200 / 对照组 404），只是 handler 没有 `utoipa` 注解。

- 改动：`svc/unified-core/src/routes/sse.rs` 两个 handler 补 `#[utoipa::path]`（GET 200 描述 endpoint 事件与并发上限拒绝；POST 参数 `session_id` + 200 响应语义），`svc/unified-core/src/modules/openapi.rs` 的 `paths()` 登记两条，`routes/mod.rs` 的 `mod sse` 改 `pub(crate)`。
- spec 重生成：4260/5780 → **4262/5782**，`spec-floor.json` 抬线并在 note 留痕。

**读数**：live 6268 路由（剔除 51 条非契约面，其中 root-ws 8）；missing 213 = 假缺口 25 + 设计豁免 188 + 待办 0；extra 0；coverage PASS。

**剩余 25 条分组**：core 3（doc checkout 2 + core/metrics 1）、ai 4（metrics、health/detailed、mcp、mcp/sse）、integration 3、lims 3（calibration）、plugin-health 2、bi/dev/health/internal/metrics/portal/search/root/{p} 各 1。

## 批次 3a 执行结果（2026-12-06 已落地）：root-system 规则收紧

`non_contract_reason()` 新增第四类 `root-system`，按白名单剔除装配层挂在进程根的系统端点，known-gaps 25→16。

**判据**：
- `shared-bootstrap::create_health_router` 直接注册 `/api/health/detailed` 与 `/api/metrics`（`lib/shared-bootstrap/src/lib.rs:544-553`），挂根；
- 各服务 `main.rs` / `routes.rs` / `embedded.rs` 的 `public_routes` 只写 `/health/detailed`、`/metrics`，`{prefix}/health/detailed`、`{prefix}/metrics` 是 AST 前缀拼接产物；
- `shared-bootstrap::audit::create_routes` 注册根级 `/audit-logs`、`/audit-logs/{id}`（`lib/shared-bootstrap/src/audit.rs:126-132`）；
- `{svc}/api-docs/openapi.json` 是文档入口（portal 注释明写「与 /api/openapi.json 同源」）。

**白名单**：`ROOT_SYSTEM_FULL = [/api/health/detailed, /api/metrics, /api/ai/health/detailed, /api/ai/metrics, /api/core/metrics]` + `*.ends_with("/api-docs/openapi.json")` + `full_path ∈ {/audit-logs, /audit-logs/*}`。

**刻意排除（防空杀）**：`/api/{svc}/health`（各服务业务健康检查，spec 已收录）、`/api/bi/health/detailed`（analytics 真实端点，spec 已收录）、`/api/integration/health`（spec 已收录）、`/api/{svc}/audit-logs`（crm/erp/hrm/lims/mes/rd/scm/wms 审计查询，均在 spec）。

**读数**：剔除 23 条（含 3 条原本在豁免清单里的重复项不再命中）；live 5982 路由；missing 202 = 假缺口 **16** + 设计豁免 186 + 待办 0；extra 0；`check-openapi-coverage` PASS。

**剩余 16 条**（全部为真实端点或缺实现，需补 utoipa 注解或产品定义）：ai mcp 2、lims calibration 3、integration external-erp 2、plugin-health 代理 2、doc checkout 2（undelivered）、bi ws 1、mes ws 1、dev runtime 1、internal im 1、search mcp 1。

## 批次 3b 执行结果（2026-12-06 已落地）：剩余 16 条收口到 2 条

批次 3a 剩下的 16 条按三类处置，最终 known-gaps **16→2**，只剩 doc checkout 两条「实现已存在、迁移未部署」的真待办（`spec-undelivered.json` 主动剔除，部署后删条目即自动回归）。

**A. 补 spec（3 条，lint 层补齐）**：lims 仪器校准三条路由早已挂载（`svc/lims/src/main.rs:347-357`），handler 缺 utoipa 注解。
- `svc/lims/src/modules/instrument.rs` 给 `create_calibration_record` / `get_calibration_schedule` / `get_overdue_calibrations` 补 `#[utoipa::path]`；`svc/lims/src/openapi.rs` 的 `paths()` 登记三条。
- spec 4262/5782 → 4265/5785，合入 main 最新（T202 回执催办 +2）后 → **4267/5787**，floor 抬线并留 note。

**B. AST 规则根治（7 条）**：
- `root-artifact`（5 条）：`/api/ai/mcp`、`/api/ai/mcp/sse`（`ai/src/routes.rs:1069` merge 到 `build_application()` 返回的根 router，`ai/src/modules/openapi.rs:11-13` 注释亦明写「挂载在进程根，不在 /api/ai」）；`/api/search/mcp`（`search/src/main.rs:120` merge 根 router，启动日志写明 `mcp: /mcp`）；`/api/integration/external-erp`、`/api/integration/external-erp/health`（`external_erp::create_routes()` 只有 `/connections`、`/sync` 等子路由，无 `/` 与 `/health`，AST 把 `public_routes` 的 `/`、`/health` 误拼到 `.nest("/external-erp", ..)` 段）。
- `root-ws` 扩围（2 条）：crate 名单加 `mes`、`analytics`——`mes/src/main.rs:254` 的 `/ws/mes/dashboard`、`analytics/src/main.rs:113` 的 `/ws/bi/dashboard` 都在挂根的 public router；前端 `useDashboardWebSocket.ts:19-21` 连的是 `host/ws/mes/dashboard`、`host/ws/bi/dashboard`（不带 `/api/{svc}`）。`root-ws` 累计 10 条。

**C. 设计豁免（4 条，附判据）**：
- `POST /api/dev/runtime/{code}/register` → `dev-only`：插件开发期自注册（`plugin-registry/src/main.rs:114`，生产走 plugin.yaml 静态注册，前端零调用）。
- `GET /api/internal/im/rooms/{id}/access` → `internal-only`：服务间内部调用（`communication/src/main.rs:355`），X-Internal-Token 校验，不经网关。
- `/api/plugin-health/{code}/api/plugins/{info,health}` → `stub-compat`（2 条）：聚合面通用兜底桩（`server/src/registry.rs:208-235`），源码注释明写「通用兜底，待上游支持按 code 反代」，按 §36 兜底桩判例（同 2026-12-03 erp smoke stubs）不进 spec；真实插件探活走各 `*real_module` 的 `/plugins/*`。

**读数**：live 5977 路由（剔除 61 条非契约面，root-ws 10）；missing **192 = 假缺口 2 + 设计豁免命中 190 + 待办 0**（豁免清单全量 232 条，含历史存量 42 条已被 AST 规则或 spec 覆盖、不再命中）；extra 0；coverage / floor / superset / inventory / docs-index / api-contract 全 PASS。

**57 条执行清单完成度**：57 → 2（96.5%），剩余两条为 doc checkout POST/DELETE，等迁移 `20261203170000` 上生产后由 `spec-undelivered.json` 移出自动回归，不需要再改代码。

## 收尾：baseline 豁免清单归一化（2026-12-06）

`docs/api/openapi-baseline-gaps.json` 的 `design_exemptions` 从 232 条收敛到 **190 条**，与实测命中数完全一致（清单 = 现状，不留只增不减的历史存量）。

**判据**：按 `method + normalizePath(path)`（`{param}` 折叠为 `{p}`、`/api/core/flow|iam/` 折叠）比对 `/tmp/live-vfinal.csv` 与 `openapi.json` 的 missing 集合，只保留仍命中的条目。

**删掉的 42 条冗余（三类）**：
1. 已被 AST 规则接管：`/{ws}/*` 9 条（root-ws）、`*/metrics`/`*/api-docs`/`/api/health` 18 条（root-system）、`/api/core/ai-form/*` 8 条（cross-crate-prefix）；
2. 已进 spec 的业务端点：`/api/bi/health`、`/api/ehs/health`、`/api/master-data/health`、`/api/ticket/health`、`/api/gis/health/detailed`、`/api/portal/health`；
3. `missed_by_ast` 已归零后不再有对应缺口的重复登记。

**读数不变**：missing 192 = 假缺口 2 + 设计豁免 190 + 待办 0；extra 0；PASS。

## 常规巡检（防再次漂移）

新增 `scripts/ci/refresh-route-graph-baseline.sh`，一条命令完成「编译 route-graph → 重跑 AST → OpenAPI 覆盖校验 → 非契约面分类汇总」。

```bash
bash scripts/ci/refresh-route-graph-baseline.sh              # 全量（约 15-20 分钟）
bash scripts/ci/refresh-route-graph-baseline.sh --csv /tmp/x.csv   # 复用已有 CSV，秒级
bash scripts/ci/refresh-route-graph-baseline.sh --prune       # 顺带收紧已不再复现的假缺口
```

**规则单测**：`tools/route-graph/src/main.rs` 末尾 `non_contract_tests` 覆盖 5 类判据（root-ws 只认四个 crate、root-system 不误伤业务 health/audit、root-artifact 只认白名单、system-root 仅装配层 main.rs），`cargo test --manifest-path tools/route-graph/Cargo.toml` 4/4 通过。

建议节奏：发版前跑一次全量；日常改路由后用 `--csv` 复用当天 CSV 快速判定。当前基线健康值：missing 192 = 假缺口 2 + 豁免 190 + 待办 0，extra 0；非契约面 77 条 = system-root 30 + root-system 23 + root-ws 10 + root-artifact 5 + cross-crate-prefix 9。

## 生产部署确认与 spec 回归（2026-12-06 已落地）

最后 2 条 `/api/core/doc/documents/{document_id}/checkout`（POST + DELETE）属「源码已注解、生产未部署」类，按 `docs/api/spec-undelivered.json` 从 spec 剔除。本轮在运维侧（xingzhai Mac mini）核验生产库后确认**迁移早已成功应用**，随即完成仓库侧回归。

**生产核验（topems-prod → xingzhai.lan，macOS 27.2.1，PG 18.4 Homebrew / 5432，库 `topems_prod`）**：

| 项 | 结果 |
| --- | --- |
| `_sqlx_migrations` 20261203170000 | `doc checkouts relocate collaborator owner`，`success=true`，`installed_on` 2026-12-03 20:55:55 +08 |
| checksum | `78ad2b87d2c15b7f…b3c11bced`，与本机 `database/migrations/20261203170000_doc_checkouts_relocate_collaborator_owner.sql` 的 SHA-384 **完全一致**（即生产执行的就是当前仓库版本） |
| 表 | `public.core_doc_document_checkouts` 存在，11 列（id/tenant_id/document_id/checked_out_by/checked_out_at/expires_at/released_at/note/created_at/updated_at/deleted_at） |
| 索引 | `core_doc_document_checkouts_pkey`、`uq_core_doc_checkouts_active`、`idx_core_doc_checkouts_user`、`idx_core_doc_checkouts_doc` |
| 迁移台账 | `database/migration_manifest.yaml` 已有 apply-forward 记录：2026-12-03 20:59 `--allow-destructive=20261203170000`（票据 TOPEMS-DOC-B2-2-20261203），破坏性预演两条 DROP TABLE 均 0 行，应用后账本 1019 行 / max 20261203170000 / failed 0 |
| RLS 复核 | manifest 记载 `relrowsecurity=relforcerowsecurity=true`、策略 `rls_tenant_isolation` 就位、`topems_app` 具备 SELECT/INSERT/UPDATE/DELETE；`doc.document_shares`、`doc.document_checkouts` 均已不存在 |
| 端点实测 | `:8099`（topems-server）`POST` / `DELETE /api/core/doc/documents/{id}/checkout` 均返回 **401**（认证层拦截，非 404），`/health` 200 → 路由确实在线 |

结论：无需重复执行迁移（重复执行反而会因 `_sqlx_migrations` 已登记而跳过或报冲突），本项属台账未同步，不是部署缺口。

**仓库侧回归（本次落地）**：

1. `docs/api/spec-undelivered.json` 清空 `paths`（note 注明生产部署证据与日期）；
2. `scripts/ci/spec-prune-allowlist.json` 删除该条剪枝豁免（398→397）；
3. `cargo run -q -p topems-server --bin openapi-gen`：`+ /api/core/doc/documents/{document_id}/checkout`，spec **4267→4268 paths / 5787→5789 operations**（POST+DELETE 各 1）；
4. `scripts/ci/spec-floor.json` 抬线至 **4268/5789**；
5. `docs/api/route-graph-known-gaps.json` `count` 2→**0**、`gaps` 清空，人读版 `route-graph-known-gaps.md` 改为归零版（含各批次收敛表与历史修复追溯）；
6. 门禁：floor OK、superset OK（新增 path 1 属真实回归）、inventory PASS（29 服务/35 模块/1074 路由）、docs-index PASS（audit 606）、api-contract PASS（未登记缺口 0）。

**最终读数**：known-gaps **0**、design_exemptions 190、spec 4268/5789、missing 192→190（假缺口 0 + 豁免 190 + 待办 0）。
