# OpenAPI security 空占位回填审计（12-06-04）

审计时间：2026-12-06；基线 main `a3c3303d7`（含 12-06-07 修复）。
扫描范围：`svc/*/src/**/*.rs` 的 `#[utoipa::path(...)]` 块，空占位指
`security(("BearerAuth" = []))`（空数组在 OpenAPI 中等于「无需认证」，与运行时门相反）。

## 一、总量与分布

空占位数 **1126**，按 crate：

| crate | 处数 |
|---|---|
| unified-core | 505 |
| finance | 279 |
| mes | 102 |
| lims | 48 |
| portal | 35 |
| master-data | 33 |
| gis | 29 |
| integration | 27 |
| erp | 20 |
| communication | 20 |
| ehs | 10 |
| ai | 6 |
| 其余（scm/pdm/hrm/srm 等） | 12 |

`tag = "Auto-Backfill"` 共 432 处，与空 security 不完全重合（部分只有 tag 占位）。

## 二、可自动回填度（第一轮，按 Router 块内的 `require_permission` 判定）

| 类别 | 处数 | 处理 |
|---|---|---|
| 块内已有具体 security，空行是重复噪声 | 29 | 直接删除空行（零风险） |
| handler 能映射到带 `require_permission` 的组 | 320 | 脚本回填该码，抽检 10% |
| handler 命中路由但组内只有 `require_module_write` | 4 | 回填 `<module>:admin`，并标注为模块粗门 |
| handler 命中路由但组无任何码 | 53 | 先补门再回填（否则会把「无门」写成「有认证」） |
| handler 未在路由索引命中 | 713 | 索引不全（链式 `get(a).post(b)`、跨文件 `handlers::` 前缀、无 `let X = Router::new()` 绑定的大文件），需第二阶段扩展解析 |

结论：**第一轮可确定回填 353 处（31.4%）**；剩余 773 处不能盲改——其中 53 处属真实缺门，713 处属索引问题，后者扩展 `scripts/ci/check_route_annotations.py` 的 `iter_routes` 后预计可再覆盖 60%–70%。

## 三、复现脚本

审计用一次性脚本（不入仓），核心口径：

1. 以 `let NAME = Router::new()` 切块，块内取 `.route("path", (get|post|put|patch|delete)(handler))` 与 `require_permission("code")` / `require_module_write("module")`；
2. 以 handler 名为键建索引；
3. 对每个含空 security 的 utoipa 块，取紧邻 `fn NAME`，查索引；
4. 分类：already / fillable / module-write / no-code / no-route。

## 四、落地建议（M2）

1. **第一批（当周）**：删 29 处重复空行 + 回填 320 处，按 crate 分 PR（unified-core 单独一支，finance 单独一支，避免超大 diff）；每支附 `openapi-gen` 产物 diff 与 `spec-floor 4273/5794` 对比。
2. **第二批**：扩展 `iter_routes` 支持链式方法与跨文件前缀，重跑报告，把 713 降到 <300。
3. **第三批**：处理 53 处真实缺门——逐条确认是「设计上的公开端点」还是「漏挂门」，前者在注解里写 `security(())` 并加注释说明，后者补 `require_permission`。
4. **门禁**：回填完成后加 ratchet——`security(("BearerAuth" = []))` 计数不得高于本次快照（1126 → 逐步降），新增即失败。
5. **基线同步**：`docs/api/openapi.json` 是 base 优先手工基线，回填后需按 method 逐条改 security，重跑 gen 不会覆盖已有 method。

## 五、与 12-06-07 的关系

12-06-07 已修复（`a3c3303d7`）：单体 finance 的 admin 硬遮罩摘除，`require_scope_write("finance", WRITE_SCOPES)` 生效。finance 的 279 处空注解中，可回填的码集合因此与运行时一致（按 36 个真实码域），回填时以 `svc/finance/src/modules/scopes.rs` 的 75 条前缀映射为准，不自造码名。
