# 权限口径对齐：finance 审计/风险写门真按 admin 执行 + mobile 45 处 utoipa 缺 security（B382，2026-11-29）

## 1. 问题定性

`perm-matrix` 在 main 上长期红：`R3=13`（finance 审计/风险 admin 端点无 gate 标注）+ `R5=45`（mobile 45 个 utoipa 操作缺 `security()`）。逐条核对后发现 R3 背后不是一个「缺注释」的小问题，而是**运行时门槛与文档注解不一致**：

| 模块 | 注解（对外契约） | 运行时（B375 后） | 实际后果 |
|------|------------------|-------------------|----------|
| `svc/finance/src/modules/audit_v52.rs` | 7 个写端点 `security(("BearerAuth" = ["finance:admin"]))` | 写 Router 挂 `require_module_write("finance")` | 任何持 finance 写权限的角色（`finance:account:update`、`finance:payment:create`…）都能建/改/删审计规则、跑审计、处置审计发现、改异常检测配置、确认预警 |
| `svc/finance/src/modules/risk_v54.rs` | 6 个写端点同上 | 同上 | 任何 finance 写角色都能确认风险预警、给交易打欺诈分、改反欺诈规则阈值、发起/推进合规审查工作流 |

B375 的棘轮注释写着「字典里没有 audit/risk 的写码 → 写门统一用模块管理员（finance:admin）」，但断言的是 `require_module_write("finance")`——把「文档说仅管理员」和「运行时放行普通写角色」的错位钉成了契约。

`R5=45` 集中在 mobile：`shared/mod.rs` 8 处（扫码/照片/录音/录像的列表与创建）、`oa.rs` 8、`document.rs` 5、`customer.rs` 5、`production.rs` 3、`task.rs` 3、`push_notification.rs` 3、`attendance.rs` 3、其余 `missing_endpoints`/`user`/`shortcut`/`quality`/`photo_upload`/`offline_sync` 各 1。mobile 的运行时口径（`main.rs` 网关）是：读方法持任一 `mobile:` 前缀码即可，非只读方法必须 `mobile:admin`——但注解一个都没有，OpenAPI 上这些端点是「无鉴权」的样子。

## 2. 修复内容

1. **finance 写门对齐注解**：`audit_v52` / `risk_v54` 的写 Router 从 `require_module_write("finance")` 改为 `require_permission("finance:admin")`；读 Router 保持 `finance:audit:read` / `finance:risk:read` 不变。
2. **13 个 admin 端点补 gate 标注**：`// gate: admin-only —— 写端点按 B363 口径仅 finance:admin 可执行（router 层 require_permission("finance:admin") 强制执行）`。
3. **mobile 45 个操作补 `security()`**：读端点按模块给细码（`mobile:scan:read` / `mobile:photos:read` / `mobile:media:read` / `mobile:attendance:read` / `mobile:task:read` / `mobile:customer:read` / `mobile:push:read` / `mobile:document:read` / `mobile:tasks:read`），非只读端点一律 `mobile:admin`（与 `main.rs` 网关口径一致：非只读必须管理员）。
4. **32 个 mobile 写端点补 gate 标注**：`// gate: admin-only —— 非只读方法按 main.rs 网关口径要求 mobile:admin`。
5. **订正 B375 棘轮合约**：`audit_and_risk_write_routers_require_module_admin` 改为断言 `require_permission("finance:admin")` 且反向禁 `require_module_write("finance")`，并把「为什么不能再用模块写门」写进测试注释，避免下一个人又改回去。

## 3. 棘轮

- `svc/finance/src/write_perm_split_ratchet.rs::audit_and_risk_write_routers_require_module_admin`（改约）：写块必须 `require_permission("finance:admin")`、不得出现 `require_module_write("finance")`、读块必须仍是细粒度只读码。
- `perm-matrix` 的 R3/R5 本身就是棘轮：13+32 处 gate 标注与 45 处 `security()` 一旦被删即重新报红。

## 4. 验证

- `node scripts/ci/perm-matrix-toolkit.cjs ci-report`：**R1..R7 全 0，exit 0**（此前 R3=13、R5=45、exit 1）。
- `cargo test -p topems-finance --lib`：1178 通过（含更新后的 10 条 `write_perm_split_ratchet`）。
- `cargo test -p topems-mobile --lib`：258 通过。
- `cargo check -p topems-finance -p topems-mobile --all-targets`：零 error / 零 warning；`cargo fmt --all` 已格式化。

## 5. 未覆盖 / 已知边界

1. **没有新增 audit/risk 细粒度写码**：权限字典（`permissions.ts` / seed）目前只有 `finance:audit:read`、`finance:risk:read`，写码缺失，故写门统一 `finance:admin`。若后续要给「审计专员」这类非管理员角色开口，需要先补 `finance:audit:write` / `finance:risk:write` 字典项再拆门。
2. **mobile 的写端点仍是 `mobile:admin`**：与 `main.rs` 网关口径一致，但粒度很粗（一个管理员码覆盖审批、报销、质检上报、文档删除等）。细分化需要 mobile 权限字典先扩容，属独立批次。
3. **未做运行时越权回归测试**：本次靠静态门槛与单测覆盖，未新增「普通 finance 写角色访问审计规则写端点应 403」的集成用例（需要真实 DB + JWT 构造），留档待补。

## 6. 门禁现状（本批实测）

- `perm-matrix` 首次全绿（R1-R7 全 0）。
- main 其余既存红项与本批无关，未在本批处理。

## 7. 本机 pre-commit 实跑补记（mobile-contract-smoke）

改 mobile 的 `.rs` 会触发 `mobile-contract-smoke`（pre-commit 第 ~548 行起），它用 `postgres:///topems_test` 起隔离 mobile。首次全量跑失败的原因**不是本批代码**，而是本机 `topems_test` 库缺失（`createdb -h /tmp topems_test`）后又是一张空库，`/user/*` 等 56 个端点因缺表返回 `http=500 handler_error`。

修复方式（仅本机测试库，不涉仓库代码）：把已具备完整 schema 的 `topems_prepare` 克隆成 `topems_test`，并把两条**陈旧约束**对齐到仓库现行迁移：

- `mobile.push_notifications` 上的 `ck_push_notifications_status_standard`（只允许 `active/inactive/archived`）——仓库 `20261121110000_mobile_schema_canonical.sql` 对 `status` 只给 `DEFAULT 'pending'`、未定义该约束，而 `push_notification.rs` 写入 `status='sent'`，因此在带旧约束的库上建推送必 500；本机克隆库直接 `DROP CONSTRAINT`。
- `mobile.mobile_tasks` 的 `ck_mobile_tasks_status_standard`——克隆库仍是旧版（`active/inactive/archived`），按 `20261029190000_mobile_tasks_status_constraint.sql` 重建为 `pending/in_progress/completed/cancelled/on_hold`。

对齐后单跑 `bash scripts/mobile_smoke_precommit.sh`：**114/114 PASS，0 FAIL**（无 FAIL，转发类端点按设计记 WARN 503/502）。

> 顺带留档（**未在本批修**）：`ck_push_notifications_status_standard` 这条旧约束在「由旧 dump 升级而来」的库上依然存在，而 canonical 迁移用 `CREATE TABLE IF NOT EXISTS` 不会清它 —— 这类库上 `POST /api/mobile/push/notifications` 会稳定 500。属「schema 迁移链与既有约束漂移」缺口，建议下一批补一条 `DROP CONSTRAINT IF EXISTS` 迁移并加棘轮。
