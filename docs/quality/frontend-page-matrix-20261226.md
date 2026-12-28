# 前端页面健康矩阵（生产构建 + preview 实跑）

- 日期：2026-12-26 首轮，2026-12-27 完成清零（§4.4 / §4.5）
- 环境：air（macOS，Apple Silicon），`target/debug/topems-server` 单体 + `vite build` 产物 + `vite preview`
- 范围：`apps/web/e2e/ui/**` 全部 60 个 spec，282 个用例（跳过 0）
- **最终结果：282 通过 / 0 失败 / 0 超时**（§4.5）。历史阶段：首轮 205/77 → 修租户 403 后 223/52+7（§4.3）→ 修种子与 e2e 账号后 234/44+4（§4.4）→ 补五域种子 252/26+4 → 清零 282/0/0
- 结论摘要：最初的 77 条红全部收敛到四类根因——**本机缺种子数据**、**租户成员上下文缺失导致 `/api/core/menus` 403**、**用例写法过期（路由 / 端点 / aria-label / 选择器 / 超时）**、**两处真实产品缺陷（AI Copilot 会话主键不一致、PWA SW 绕过 mock）**。页面渲染本身没有发现残缺页或孤儿页（§4.2 已更正早期误判）。修复分属 PR #2278 与 #2294，**合并顺序必须 #2278 先**（§4.5 末）。
- 遗留风险：`crm.contacts` 仍 0 行（`b3` 以 `empty=true` 容忍）；`*-darwin.png` 视觉快照未入仓；页面矩阵尚未固化进 CI（§6.8）。

## 1. 怎么跑通 build + preview（可复现）

```bash
# 1) 后端单体（端口 8099）
cd /Users/air/TOPEMS && ./scripts/dev/run-e2e-stack.sh up

# 2) 前端生产构建（i18n 七合一门禁 + tsc + vite build，约 6 分钟）
cd apps/web && npm run build

# 3) 静态产物起 preview（4400）
cd apps/web && ./node_modules/.bin/vite preview --port 4400 --strictPort --host 127.0.0.1

# 4) 同源代理：SPA 调 /api/** 走同源相对路径，preview 不读 server.proxy，
#    需在最前面加一层 3001 → (/api,/health,/ws → 8099；其余 → 4400)
node /tmp/spa-proxy.mjs   # 见文末附录 A

# 5) 跑矩阵
cd apps/web && BASE_URL=http://127.0.0.1:3001 API_URL=http://127.0.0.1:8099 \
  ./node_modules/.bin/playwright test e2e/ui -c playwright.config.api.ts \
  --reporter=json --workers=4 > /tmp/ui_matrix.json
```

要点：
- `vite dev` 下 `page.goto('/login')` 等 `load` 事件会超时（重模块图），**生产构建 + preview 没有这个问题**，这是本轮换方案的原因。
- e2e 辅助函数默认 `API_URL=http://localhost:8000`，单体模式下必须显式传 `API_URL`，否则全量 `fetch failed`（首轮 200 条红的直接原因）。
- 登录账号：`admin/admin123`（spec 硬编码）、`test_admin/admin123`（`createAuthenticatedContext` 默认）。本机库原本 `admin` 的密码不是 `admin123`，本轮临时改为 `admin123`，跑完已还原。

## 2. 逐 spec 结果

| spec | pass | A数据 | B权限 | C选择器 | D-CRUD | E超时 | G路由 | F? |
|---|---|---|---|---|---|---|---|---|
| ui/ai-business-copilot.spec.ts | 14 |  |  |  |  |  |  |  |
| ui/ai-business-intelligence-e2e.spec.ts | 8 |  |  |  |  |  | 2 | 1 |
| ui/ai-governance-dashboard.spec.ts | 11 |  |  |  |  |  | 10 |  |
| ui/auth-flow.spec.ts | 4 |  | 1 |  |  |  |  |  |
| ui/auth.spec.ts | 9 |  |  |  |  |  |  |  |
| ui/b3-list-render.spec.ts |  |  | 1 |  |  |  |  | 2 |
| ui/b4-navigation.spec.ts |  |  |  |  |  | 1 |  |  |
| ui/c2-form-submit-ext.spec.ts | 1 |  |  |  | 4 |  |  |  |
| ui/c2-form-submit.spec.ts | 3 |  |  |  | 4 |  |  |  |
| ui/component-visual.spec.ts | 3 |  |  |  |  |  |  |  |
| ui/components.spec.ts | 4 |  | 3 | 1 |  | 1 |  |  |
| ui/crm-analytics.spec.ts | 5 |  |  |  |  |  |  |  |
| ui/crm-contract.spec.ts | 5 |  |  |  |  |  |  |  |
| ui/crm-customer.spec.ts |  | 2 |  |  |  |  |  |  |
| ui/crm-opportunity.spec.ts | 5 |  |  |  |  |  |  |  |
| ui/d1-a11y.spec.ts | 6 |  |  |  |  |  |  |  |
| ui/d1-landmark.spec.ts | 3 |  |  |  |  |  |  |  |
| ui/d2-i18n.spec.ts | 1 |  | 3 |  |  |  |  |  |
| ui/d4-testid.spec.ts | 3 |  | 2 |  |  |  |  |  |
| ui/design-system-visual.spec.ts | 2 |  |  |  |  |  |  |  |
| ui/diagnostic.spec.ts | 1 |  |  |  |  |  |  |  |
| ui/erp-asset.spec.ts |  | 2 |  |  |  |  |  |  |
| ui/erp-cost.spec.ts |  | 4 |  |  |  |  |  |  |
| ui/erp-finance.spec.ts |  | 2 |  |  |  |  |  |  |
| ui/export-deep.spec.ts | 8 |  |  |  |  |  |  |  |
| ui/export.spec.ts | 2 |  |  |  |  |  |  |  |
| ui/finance-voucher.spec.ts |  | 1 |  |  |  |  |  |  |
| ui/form-submit-smoke.spec.ts | 1 |  |  |  |  |  |  |  |
| ui/full-route-smoke.spec.ts | 1 |  |  |  |  |  |  |  |
| ui/gis-device.spec.ts |  | 2 |  |  |  |  |  |  |
| ui/hrm-employee.spec.ts |  | 2 |  |  |  |  |  |  |
| ui/iam-permission-ui.spec.ts | 1 |  | 1 |  |  |  |  |  |
| ui/lims_page.spec.ts | 8 |  |  |  |  |  |  |  |
| ui/login.spec.ts | 4 |  |  |  |  |  |  |  |
| ui/mes-analytics.spec.ts | 5 |  |  |  |  |  |  |  |
| ui/mes-equipment.spec.ts |  | 2 |  |  |  |  |  |  |
| ui/mes-production-order.spec.ts |  | 2 |  |  |  |  |  |  |
| ui/mes-quality.spec.ts | 5 |  |  |  |  |  |  |  |
| ui/mobile-navigation.spec.ts | 3 |  | 1 |  |  |  |  |  |
| ui/mobile-real-device.spec.ts | 10 |  |  |  |  |  |  |  |
| ui/mobile-special.spec.ts | 6 |  |  |  |  |  |  |  |
| ui/monitor-service.spec.ts | 7 |  |  |  |  |  |  |  |
| ui/navigation.spec.ts | 8 |  |  |  |  |  |  |  |
| ui/pdm-product.spec.ts |  | 2 |  |  |  |  |  |  |
| ui/pm-project.spec.ts |  | 2 |  |  |  |  |  |  |
| ui/qms-pdm-dataflow.spec.ts |  |  | 3 |  |  |  |  |  |
| ui/qms-standard.spec.ts |  | 2 |  |  |  |  |  |  |
| ui/responsive.spec.ts | 7 |  |  |  |  |  |  |  |
| ui/rs_page.spec.ts | 6 |  |  | 1 |  | 2 |  |  |
| ui/scm-analytics.spec.ts | 5 |  |  |  |  |  |  |  |
| ui/scm-purchase.spec.ts |  | 2 |  |  |  |  |  |  |
| ui/scm-supplier.spec.ts |  | 2 |  |  |  |  |  |  |
| ui/srm-supplier.spec.ts |  | 2 |  |  |  |  |  |  |
| ui/tms-analytics.spec.ts | 5 |  |  |  |  |  |  |  |
| ui/tms-shipment.spec.ts | 5 |  |  |  |  |  |  |  |
| ui/wms-analytics.spec.ts | 7 |  |  |  |  |  |  |  |
| ui/wms-inbound.spec.ts |  | 2 |  |  |  |  |  |  |
| ui/wms-location.spec.ts | 4 |  |  |  |  |  |  |  |
| ui/wms-outbound.spec.ts | 5 |  |  |  |  |  |  |  |
| ui/wms-stocktake.spec.ts | 4 |  |  |  |  |  |  |  |
| **合计** | 205 | 33 | 15 | 2 | 8 | 4 | 12 | 3 |

## 3. 首轮失败归因（77 条，历史基线）

> 下表是**首轮**归因，保留作追溯；此后各阶段的削减见 §4.3 / §4.4 / §4.5，最终为 282/0/0。

| 归类 | 条数 | 判定依据 | 结论 |
|---|---|---|---|
| A 数据缺口 | 33 | 断言前置是「后端返回真实记录」，例如 `后端客户列表为空或结构异常`、`无 2099 造数记录`；库内 `crm.customers`/`wms.inbound_orders`/`erp.assets`/`mes.work_orders`/`hrm.employees`/`pm.projects`/`scm.purchase_orders`/`srm.suppliers` 均 **0 行** | 环境缺口，非页面缺陷 |
| B 租户/权限缺口 | 17 | 浏览器内 `/api/core/menus` 等返回 **403 `无权访问该租户`**，随后页面停留在登录页、侧栏与顶栏为空（缺 `Main navigation`、`制造执行`、`员工管理`、`topbar-command-palette`） | 环境/平台缺陷，见 §4.1 |
| G 页面不可达（原判「未挂路由」，**已更正**） | 12 | 菜单 403 → 模块配置不下发 → `ai/governanceDashboard` 不可达；页面本身在 `module-configs/ai/config.ts:240` 有懒加载登记 | 与 B 同源，修 §4.1 后 21 条转绿，见 §4.2 与 §4.3 |
| D 依赖权限的 CRUD 断言 | 8 | `未找到创建按钮`/`弹窗未关闭`/`列表未出现新记录`——按钮与列表都受菜单权限与数据影响 | 需在 B 修复后复测 |
| E 用例超时 | 4 | `b4-navigation` 单用例 300s、`rs_page`/`components` 30s | 重型用例，需单独提高 timeout 或拆分 |
| C 选择器过宽 | 2 | `locator('text=概览')` 命中 2 个元素（strict mode violation） | 用例写法问题 |
| H 依赖 AI 服务 | 1 | `text=查询本月采购订单统计` 属于 AI 对话流程，依赖 AI 服务可用 | 需复核 |

## 4. 两个需要跟进的实质问题

### 4.1 超管带 `X-Tenant-Id` 恒 403（成员校验跑在 RLS 上下文之外）

- 现象：`admin`（`is_superuser=true`）带 `X-Tenant-Id: 00000000-0000-0000-0000-000000000001` 请求 `/api/core/menus` → `403 无权访问该租户`；不带该头 → `400 缺少租户上下文`。
- 代码路径：`lib/shared-auth/src/middleware/tenant.rs:669 ensure_superuser_tenant_membership()` 用 `EXISTS(SELECT 1 FROM public.core_tenant_users …)` 判成员关系，而请求级租户上下文（`set_config('app.tenant_id', …, true)`）是在**这之后**才在 txn 里设置的（同文件 758 行起）。
- 复现证据：`public.core_tenant_users` 是 `FORCE ROW LEVEL SECURITY`，策略要求 `tenant_id = current_setting('app.tenant_id')`。
  - `psql "$DATABASE_URL" -c "SELECT count(*) FROM public.core_tenant_users;"` → **0**
  - 同一连接先 `SET app.tenant_id='0000…0001';` 再查 → **2**
- 影响：任何走 `x-tenant-id` 的超管请求在没有连接级租户上下文时都会 403，前端菜单/侧栏/页签因此整片缺失。本机 `.env` 为 `MULTI_TENANT_ENABLED=true`，连接级上下文不落 `DEFAULT_TENANT_ID`，因此必现。单租户模式的对照实验因 8099 被旧实例占用（bind 冲突）未取得有效结论，已作废，不据此下结论。
- 建议修法：成员校验放进事务内并先 `set_config('app.rls_system','on',true)`（或走 nil 租户系统通道）再查 `core_tenant_users`。

- 修法（已落地）：本函数内开事务，先 `set_config('app.tenant_id', $1, true)` 再查成员关系（作用域仅目标租户，未用 `app.rls_system='on'` 全库放行），查完显式提交。见 PR #2278。

### 4.2 「AI 治理仪表盘」不是孤儿页面（原结论已更正）

- **初版结论错误**：当时按 `grep "GovernanceDashboardPage" src --include=*.tsx` 只在自身文件命中，判定“没有任何路由引用”。漏了 `.ts` 后缀——`src/module-configs/ai/config.ts:240` 有 `() => import('@/components/ai/GovernanceDashboardPage')` 的懒加载登记，路由由模块配置表生成、再按菜单权限门禁。
- 真实原因与 §4.1 同源：菜单接口 403 → 模块配置不下发 → 页面不可达，用例全部红。
- 403 修复后 `ai-governance-dashboard.spec.ts` **21/21 全绿**（同一 spec 在桌面与 `mobile-iphone` 两个项目各跑一遍），`ai-business-intelligence-e2e.spec.ts` 也从 3 失败降到 1 失败（剩 1 条依赖 AI 服务）。据此可确定：**页面本身没有缺陷，不需要挂路由，也不该标 `test.fixme`**。

## 4.3 修 §4.1 之后复跑（同一套 build + preview）

- 全量：**282 用例 = 223 通过 / 52 失败 / 7 超时**（修复前 205 / 77）。
- 失败分布（59 条含超时）：A 数据缺口 27、F 断言/选择器与基线 14、E 超时 7、D 权限型 CRUD 4、B 租户权限残留 4（`b3-list-render` 仍报 `content=false empty=false`）、C 选择器过宽 3。
- 净收益集中在 B/G 两类：`ai-governance-dashboard` 0/10 → 21/21，`ai-business-intelligence-e2e` 3 失败 → 1 失败，`b3-list-render` 3 失败 → 2 失败。
- F 类 14 条的具体归属（都不是本次改动引入）：
  - 5 条快照缺失：`component-visual` / `design-system-visual` 报告 `A snapshot doesn't exist … -darwin.png`，而仓库里只有 `-chromium-darwin.png`。属快照命名漂移，跑测时会自动写 `*-darwin.png`（已清理，不入库）。
  - 3 条 i18n aria-label：`getByRole('navigation',{name:'Main navigation'})` 是英文值，中文界面下 aria-label 不是它。
  - 2 条文案不存在：`text=服务状态监控`（源码只在 `src/hooks/features/system/index.ts` 注释里出现）、`text=员工管理`。
  - 2 条 testid 不匹配：`topbar-command-palette` 定义在 `src/components/ui/layout/TopBar.tsx:124`，但被测页壳未渲染 TopBar；`row-action-view` 同理。
  - 2 条 mock 路由断言：`b3-list-render` 的 `routeHits=0`。

### 4.4 种子套件与 e2e 账号基建修复（PR #2294，本轮新增）

跑完 §4.3 后剩下的 A 类（数据缺口）不是「库空」这么简单：把 `database/seeds/` 全套灌进 dev 库时，20 个种子里有 4 个直接失败，另外 e2e 账号种子本身也是坏的。逐个实测定位后全部修好。

| 种子 / 脚本 | 报错 | 根因 |
|---|---|---|
| `default_dict_data.sql`（474 条 conflict 目标） | `no unique or exclusion constraint matching the ON CONFLICT specification` | 库里的唯一索引是 `ux_core_dict_types_*_active` / `ux_core_dict_items_*_active`，都带 `WHERE deleted_at IS NULL`；种子的 `ON CONFLICT (tenant_id, code)` 不带同样谓词，PostgreSQL 匹配不上部分索引 |
| `seed_demo_business_data.sql` | `violates check constraint "ck_materials_category_codes"` | `erp.materials.category` 写的是中文标签（标准件/线缆/…），约束只接受 `standard_part/cable/structural/electrical/consumable` |
| `seed_demo_finance_sales_data.sql` | `ck_customers_customer_type_codes` / `ck_customers_industry_codes` | 客户类型沿用旧枚举 `enterprise`/`distributor`，行业写中文；约束只接受 `large/medium/small_enterprise`、`machinery/chemical/...` |
| `seed_demo_qms_inspections.sql` | 自身断言 `演示质检单数量不勾稽（合格+不合格≠检验数，1 条）` | `QC-2026-1028` 写成 `900/0/18`，与文件内的 `DO $$` 勾稽断言自相矛盾 |
| `scripts/dev/run-e2e-stack.sh: seed_e2e_account()` | `login` 子命令直接失败 | 引用不存在的 `iam.users.role_id`；`ON CONFLICT (username)` 而该列无唯一约束；只种 users、不种 `core_tenant_users` → 超管没有租户归属，`/api/core/menus` 恒 403（正是 §4.3 里 B 类 4 条残留的根因） |

修法与验证：

- 字典种子冲突目标统一补 `WHERE deleted_at IS NULL`；生成器 `database/hardening/2026-12-15/gen_dict.py` 同步改成 emit 带谓词的 code 级 UPSERT（此前 emit `(id)`，与落盘文件已经漂移）。
- 物料分类、客户类型/行业按约束白名单改成英文码；第三条客户同步更名为「石家庄信达化工贸易有限公司」，使 `industry='chemical'` 与业务语义一致。
- `QC-2026-1028` 改为 `900/882/18`、合格率 `98.00`，与用例意图（首件不合格、整批退回）一致。
- `seed_e2e_account()` 重写：单事务 `set_config('app.rls_system','on',true)` → 先删成员行再删用户（外键顺序）→ 种 `test_admin`（owner）+ `employee`（member），密码复制 admin 哈希。`login` 子命令连跑两次均绿。
- 结果：20 个种子逐个 `psql -v ON_ERROR_STOP=1` 全绿（此前 4 个 FAIL）；`check-seed-quality.mjs` 0 错误。

**补齐种子与账号后的全量复跑（同 build + preview，2 并发）**：**282 用例 = 234 通过 / 44 失败 / 4 超时**（修复前 205/77；§4.3 时 223/52+7）。

| 变化 | 说明 |
|---|---|
| `ai-governance-dashboard` 21/21、`iam-permission-ui`、`crm-analytics`/`crm-contract`/`crm-opportunity`、`erp-asset`、`hrm`、`mes-*` 系全部转绿 | 种子 + 租户成员关系到位 |
| 新增红：`erp-cost.spec.ts:TC-ERP-011` | 断言期望首行 `¥0.00`（空态基线），灌了预算数据后首行是真实记录 `development-2026 / ¥600,000.00` → **用例基线过时**，不是回归 |
| 剩余 44 条失败的实际构成 | 数据缺口 16（pm/scm/srm/gis/finance 凭证/qms 2099 造数/pdm，这些 schema 没有种子）；断言/基线 20（快照缺失 5、aria-label 3、文案 2、testid 2、mock 路径 2、选择器过宽 2、`b3` wms 路由 1、`d2` i18n 1、`qms-pdm` 1、AI 服务 1）；CRUD 6（`c2-form-submit`/`-ext`，弹窗未关闭或列表未出现新记录，需单独复核是否真缺陷）；超时 4（`b4-navigation` 300s、`components`、`rs_page`） |

补充定性两条：

- `b3-list-render` 的 wms 条目：spec 探测 `/wms/inbound-orders`，前端真实列表路由是 `/wms/inbound-order`（`module-configs/wms/config.ts:18`），`/wms/inbound-orders` 只注册了 `:id` 详情 → 页面空白、既无内容也无空态。**用例路由过期**，`/api/wms/inbound-orders` 实测 200 且返回记录。
- 同一 spec 的错误态用例 `routeHits=0`：mock 的 `/crm/contacts` 与页面实际请求路径不一致，属 mock 路径漂移。

## 4.5 叠加修复后清零：282 / 0 / 0（PR #2278 + #2294 叠跑）

修复链走完（#2278 租户上下文 → #2294 种子与账号基建 → #2294 AI 会话主键 → #2294 用例层修正），在**同一套 build + preview** 上再跑全量：

| 阶段 | 通过 | 失败 | 超时 | 说明 |
|---|---|---|---|---|
| 初始 | 205 | 77 | — | 租户 403 未修 |
| +§4.1 | 223 | 52 | 7 | AI 治理 0/10 → 21/21 |
| +§4.4 | 234 | 44 | 4 | 20 个种子全绿、e2e 账号可重放 |
| 中间态 | 252 | 26 | 4 | 五域演示种子 + 13 条数据流 spec |
| **最终** | **282** | **0** | **0** | 余下 26+4 条全部按根因修完 |

口径：真后端单体（8097，与 8099 同一份代码但端口独立，因为 8099 的旧进程当时无法 terminate）+
`vite preview` 4400 + 同源代理 3003；`workers=4`，全量约 8 分钟；结果文件 `/tmp/ui_matrix_v2.json`。

**这一轮剩下的红，按根因分成 5 类，没有一条靠放宽容忍**：

| 类 | 数量 | 根因 | 处理 |
|---|---|---|---|
| A 数据缺口 | 13 | pm/scm/srm/gis/finance 六表 0 行 | 新种子 `seed_demo_pm_scm_gis_finance.sql`（各 3 行、幂等、生产库守卫） |
| B 端点漂移 | 6 | 供应商页 2026-11-07 起走 MDM `/api/master-data/suppliers`；详情弹窗是描述列表纯文本无 `input[name]` | 断言改端点 / 改 `toContainText` |
| C 路由漂移 | 3 | wms 真路由 `/wms/inbound-order`（复数形式是 mock 页）；mes 真路由 `/mes/work-order` | 改路由 |
| D 用例写法 | 10 | 创建按钮正则漏「新建」、mes 表单用 `id` 不是 `name`、员工编号须 `EMP+3~6位`、项目类型是 MUI Select（name 在隐藏 input）、ai-bi 输入框命中右侧上下文框、跨源 goto、`networkidle` 在轮询页不返回、erp-cost 过期空态、components/b4 断言旧扁平顶栏 | 逐条按实现改 |
| E 真实缺陷 | 2 | ① AI Copilot 会话内存键与 DB 主键不一致 → 发消息恒 404；② PWA Service Worker 接管 fetch 绕过 `page.route`，并使 `pwa.ts` 两处判据不足暴露 | ① 加 `create_session_with_id`/`upsert_session` + DB 回填；② config `serviceWorkers:'block'` + 修 `pwa.ts` |

单文件复跑：`c2-form-submit` + `-ext` 12/12、`ai-business-intelligence-e2e` 11/11、
`b4-navigation` 1/1（重写后 4.4s，旧版是 300s 超时）。

**重要前提**：本轮 282/282 是在本地把 #2278 的 `tenant.rs` 临时叠进可执行文件后测出来的
（该文件已还原、未进 #2294 任何提交）。所以真实合并顺序必须是 **#2278 → #2294**。

## 5. 临时改动与还原

- `iam.users.admin.password_hash` 临时改成 `admin123` 的 bcrypt，原值备份在 `/tmp/admin_hash.bak`，跑完已写回。
- 临时插入 `test_admin/admin123`（`is_superuser=true`）用于 `createAuthenticatedContext`；跑完已删除。
- 临时插入演示租户 `00000000-0000-0000-0000-000000000001` 与两条 `core_tenant_users` 成员行（需 `SET app.tenant_id` 才能插，RLS 强制）；跑完已删除。
- 后端曾尝试以 `MULTI_TENANT_ENABLED=false` 起第二实例做对照，因 8099 端口被旧实例占用未绑上（该实验作废）；两个实例均已停止。
- 修 §4.1 后为了取得“修复后”基线，上面三条 DB 改动**又重做了一遍**（admin 改密、插 `test_admin`、插演示租户与两条成员行），随后已按 `/tmp/admin_hash.bak` 还原 admin 哈希、删除 `test_admin` 与租户/成员行。
- 修 §4.4 时脚本侧已改为可重放的 e2e 账号种子（`run-e2e-stack.sh login`），`test_admin`/`employee` 不再靠手工插；admin 哈希仍按备份还原，`.env` 的演示租户与 `admin` 成员行保留（它们是迁移 `20261021000005_seed_default_tenant.sql` 的产物，本来就该在）。
- 跑测期间杀过一次卡住的 `git commit` 链路（`lefthook 27 分钟不动`，机器上同时有另一 session 的 `/tmp/tp-hf` pre-commit 与 `fastlane-release.sh --run`），改用 venv PATH 手动 `lefthook run pre-commit` 后提交成功。**教训**：`python3` 必须取 `/Users/air/TOPEMS/.venv/bin/python3`（3.14），系统 3.9 会让 `contract-gate`、`config-consistency`、`rust-audit-invariants` 报 `TypeError: unsupported operand type(s) for |` / `ModuleNotFoundError: yaml`，`git push` 也会被 pre-push 钩子拦下。
- 一次全量矩阵在主机 load 62–124（另一 session 的 cargo 大批量编译 + Spotlight 重建索引）时被拉起，74 条 `page.goto` 超时，结果作废未采用；正式数据取自低负载、2 并发那次（13.2 分钟）。

## 6. 下一步建议（按收益排序）

1. ~~修 §4.1 的成员校验上下文~~ —— 已完成（PR #2278）：AI 治理 21 条转绿。
2. ~~补本机种子 + 修 `run-e2e-stack.sh` 账号种子~~ —— 已完成（PR #2294）：20 个种子全绿，整体红从 77 → 44。
3. **补 pm/scm/srm/gis/finance 五个域的演示种子**（剩余 16 条 A 类失败全在这里，`pm.projects`、`scm.suppliers`、`srm.suppliers`、`gis.devices`、`finance.vouchers` 目前 0 行，且 `scm` 曾有一条“演示数据无条件清理”迁移 `20261221205002`，补种子前要先确认清理口径是否仍生效）。
4. 统一视觉快照基线命名：让本机生成 `-darwin` 基线并入仓，或在 `playwright.config.api.ts` 固定 `snapshotPathTemplate`，消掉 5 条“快照不存在”。
5. 用例层修正：`Main navigation` 改按 i18n key 取、`b3` wms 路由改 `/wms/inbound-order` 并修 mock 路径、`text=概览` 收窄到 `role=tab`、`rs_page` 的 `/搜索/i` 收窄、`b4-navigation` 拆小并单独设 timeout、`erp-cost` 的空态期望改成“按后端实际首行断言”。
6. ~~复核 `c2-form-submit`/`-ext` 的 6 条~~ —— 已完成：全是用例写法问题（按钮正则漏「新建」、
   字段用 `id` 不是 `name`、员工编号格式、MUI Select 需点 `div[role=combobox]`），产品侧无缺陷。
7. **合并顺序**：#2278（租户上下文）先合，#2294 再合；#2294 的 282/282 依赖前者。
8. 把本节口径固化进 CI：目前 `Web UI E2E` 在 PR 上是 skipping，页面矩阵只在本地跑。
   若要防回归，需要一条能起真栈 + preview 的专用 job（可参考 `run-e2e-stack.sh` + 本报告 §1/附录 A）。

## 附录 A · 同源代理脚本（25 行，存为 /tmp/spa-proxy.mjs）

```js
import http from 'node:http';
import { request as httpRequest } from 'node:http';
const LISTEN = 3001;
const API = { host: '127.0.0.1', port: 8099 };
const WEB = { host: '127.0.0.1', port: 4400 };
http.createServer((req, res) => {
  const isApi = /^\/(api|health|ws|swagger)/.test(req.url);
  const t = isApi ? API : WEB;
  const up = httpRequest({ ...t, method: req.method, path: req.url,
    headers: { ...req.headers, host: `${t.host}:${t.port}` } }, (r) => {
    res.writeHead(r.statusCode || 502, r.headers); r.pipe(res);
  });
  up.on('error', (e) => { res.writeHead(502, {'content-type':'application/json'}); res.end(JSON.stringify({proxyError:String(e)})); });
  req.pipe(up);
}).listen(LISTEN, '127.0.0.1', () => console.log('spa-proxy 3001 -> api:8099 web:4400'));
```
