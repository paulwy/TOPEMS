# TODO — TOPEMS 活文档

## 待办唯一源

**未处理事项一律以 [`docs/audit/2026-11/遗留问题总清单-2026-11-30.md`](docs/audit/2026-11/遗留问题总清单-2026-11-30.md) 为准。**
分四级：A（现在可修）/ B（数据治理窗口）/ C（需拍板）/ D（文档卫生），另有 §8 生产窗口与 RLS 残留。

本文件只保留执行纪律 + 历史索引，不再承载待办条目。新增待办请写进遗留清单，不要写回这里——
两份待办源必然漂移，历史上 944 行就是这么长出来的。


## 2026-12-04 审计整改批次

详细方案：[`docs/audit/2026-12/整改实施方案-2026-12-04.md`](docs/audit/2026-12/整改实施方案-2026-12-04.md)；审计依据：[`TOPEMS全面评估与审计-2026-12-04.md`](docs/audit/2026-12/TOPEMS全面评估与审计-2026-12-04.md)。本处只放批次索引，不重复条目。

| 批次 | 内容 | 工期 | 状态 |
|---|---|---|---|
| B1 止血 | 通知设置死链 + 保存落库、ERP 假备份清除、页面清单重生成、缺失迁移登记、菜单-路由门禁 | D0 | **已完成 12-04**（死链 0；清单 540；迁移缺失 12 条已登记（含外部批次 3 条）） |
| B2 假数据清零 | 财务合并公司下拉、APS 对比实际值、AI 模型、报表类型、DOC 知识库 | D1–D2 | **已完成 12-04**（5 页假数据清零；tsc/eslint/prettier 0；16 条测试通过） |
| B3 数据一致性 | 菜单层级结论、状态域纪律、跨 schema 主数据权威表清单 | D3–D4 | **已完成 12-04**（两级菜单确认；主数据权威表清单落文档；不做猜测迁移） |
| B4 功能收口 | 501 逐条决策、portal 归属、ticket/im 收口 | D4–D5 | **已完成 12-04**（36 条路由有决策 + `check:stubs` 门禁；IM 120 条 stub 只登记；portal 定 API-only；回正外部批次引入的 2 条菜单死链，死链 0） |
| B5 导出契约 | 导出类 501 改真实 CSV 流（不落对象存储） | 12-04 | **已完成 12-04**（合并报表导出 / BI 报表中心导出 / finance 单报表导出（资产负债+利润表）直出 CSV；前端改 blob 下载；登记表 27 handler / 34 路由；提交 `27bf0840a5`） |
| B6 财务法人维度 | 凭证写入必填/校验 `company_id`，ledger 从凭证继承 | 12-04 | **已完成 12-05**（新增 `ensure_tenant_company` 校验归属+停用；`CreateVoucherRequest.company_id` 可选、缺省沿用单主体推断；模板冲销/重生成继承原凭证法人；payment 显式 `None`） |
| B8 质量闭环落表 | 质量工单/工单轨迹/数据域/RACI 责任矩阵从内存改库 | 12-05 | **已完成 12-05**（迁移 `20261205000000` 四表 + RLS；9 个工单 handler 走状态机落库并写轨迹；数据域 CRUD、责任矩阵 UPSERT、`loop-stats` 全部查库；内存 `QualityLoopStore` 已删除） |
| B7 质量修复落表 | 7 个 repair 工作流 handler 从 `OnceLock` 改 `erp.repair_workflows` / `repair_steps` | 12-04 | **已完成 12-05**（迁移 `20261204340000` 已应用 dev 库并登记 manifest/checksums；execute/单步执行保持 501 但如实落 `failed`+原因；`loop-stats` 自动修复计数改查库） |
| B9 comm_stub 收口 | 123 条通知/IM 桩端点：能挂真实实现的一律挂上，其余按子域 501 | 12-05 | **已完成 12-05**（32 条 `/notification/*` 改挂真实 handler——真实实现一直在，只是挂在无前缀路径；`/im/health` 改真实标识；90 条按 8 个子域改 501 + 中文阻塞点（60 路径 × 5 方法 = 300 路由）；登记表 35 handler/36 处（降级 16）；前端不再收到 200 空数据。连带修 `tools/route-graph` 两处解析缺陷——见下"工具缺陷"条） |

### 已拍板（2026-12-04，代为决断）

| 议题 | 决定 | 执行口径 |
|---|---|---|
| 导出契约 | **接受**「接口直接返回 CSV 流 + `Content-Disposition`」，不落对象存储 | 已落地（B5）。格式只收 csv，xlsx/pdf 回 400 说明需模板层；不新增文件服务 |
| 财务法人维度（已实现 B6） | **用既有 `company_id` 列**（`finance.core_finance_ledger` / `core_finance_vouchers` 都已存在该列、当前 0 行），**科目表不加**；`core_user_company_scopes` 只作可见性授权，不作归集维度 | 新迁移：`core_finance_vouchers.company_id` 置 NOT NULL、写入路径必填；ledger 行从所属凭证继承；合并取数按 `company_id` 切分；科目表保持全局唯一 COA |
| 质量修复落表（已实现 B7） | **新建 `erp.repair_workflows` / `repair_steps`**，废弃内存 `OnceLock` | 两表带 `tenant_id` + 状态机（pending→executing→completed/failed）+ 审计字段（actor/时间/备注）；`repair_steps` 以 `workflow_id + seq` 排序；工单引用 `pm.defects` 或质量检测问题 ID；服务层读写全部改库 |

理由（一句话）：导出是只读一次性产物，落存储只增加生命周期与清理成本；法人维度必须落在分录层，才能让合并报表按法人切分余额，授权表解决不了「这笔账属于谁的」；修复流程是有状态的业务对象，内存存储在多实例/重启后丢状态且无法审计。

三项已拍板（2026-12-05，代为决断，详见 `docs/data/三议题拍板-2026-12-05.md`）：

| 议题 | 决定 | 执行口径 |
|---|---|---|
| 身份域归属 | **用户/岗位/租户插件属 `iam`，RBAC 属 `public`**，不做翻库迁移 | `iam.users`（212 处引用）为身份权威；`public.core_roles`/`core_permissions`（73 处引用、3+10 行种子）为权限权威；`iam` schema 里 `core_roles`/`core_permissions`/`core_role_permissions` 三张同名表 0 引用 0 行，冻结为 deprecated，禁止新增引用（新增 `check-iam-legacy-rbac` 门禁，基线 0；`iam.resource_permissions`/`tenant_permissions`/`tool_permissions` 是在用的业务工具权限存储，不在此列）；空壳表 DROP 单独建卡 |
| 主数据唯一写入口 | 按域定权威表，非权威侧只读，**禁止双写** | 采纳 `docs/data/主数据与菜单层级治理结论-2026-12-04.md` §3 清单（公司 hrm / 员工 hrm / 客户 crm / 供应商 master-data / 物料 master-data / 仓库 wms / 科目币种期间 finance）；顺序约束：**先跑通物料+供应商同步（`erp_master_data_refs` 出真实行），再停非权威侧写接口**，未跑通前不许关 ERP/MES/SCM 写口 |
| EHS/财务外部数据源 | EHS 只经 `integration`，财务只经 `u8_import` | EHS 外部事件唯一入口 `POST /api/internal/ehs/hazards/integration`（`svc/integration/src/qms_lims_ehs.rs`），EHS 内 `event_handlers` 直写开关保持关闭、不直连外部库不轮询；财务外部数据只经 `u8_import`（`source_system` 默认 U8，落 `finance.finance_u8_import_records`），不直连 U8 库、不开第二条导入链路 |

主数据同步已跑通（2026-12-05，演示数据）：`database/seeds/seed_demo_master_data.sql` 灌权威侧 7 域（5 公司 / 20 员工 / 20 客户 / 20 供应商 / 30 物料 / 8 仓库 / 21 科目，确定性 UUID + 幂等），实测 `erp.erp_master_data_refs` 收敛出 **50 行**（物料 30 + 供应商 20，name 与 source_service 正确）。过程中补了两处真缺口：① `master_data` 的物料/供应商写端点此前**不发** `MasterDataEvent`（新增 `mdm_event_publish`，走 `defer_post_commit` 提交后发布）；② ERP 只订阅 Customer/Material，**供应商域无人消费**（新增 `handle_master_data_supplier_changed` + Supplier 订阅）。详见 `docs/data/演示主数据基线-2026-12-05.md`。停双写已按拍板口径执行（用户确认「执行」）：ERP 物料四写端点、SCM 供应商三写端点一律 409 指向 MDM 权威入口；同时补齐 CRM 客户与 finance 科目的事件生产方（共享 `topems_shared_auth::mdm_publish`）。仓库域因 `MasterDataDomain` 无 Warehouse 变体仍发不出事件，记入下一批次。

理由（一句话）：所有搬表式统一（public RBAC → iam、副本表转正）收益只是 schema 整齐，代价是权限面与交易链路静默失效，因此一律「冻结旧壳 + 单写入口 + 先跑同步再停双写」，不做翻库大迁移；外部数据源统一收在既有编排/导入通道，避免第二套采集逻辑。

遗留门禁：`status-catalog` **全量已对齐**（2026-12-05）。基线库 `topems_status_baseline_verify` 原停在 `20261202000070`（964 条），已用 `ALLOW_ANCHOR_REWIND=1 PROD_CHANGE_TICKET=CHG-LOCAL-BASELINE-REPLAY bash scripts/migration/apply-forward.sh --dsn postgres:///topems_status_baseline_verify --anchor 20261003000000 --only <57 条> --drill-gate-guc-auto` 前向回放至主干 tip：应用 57 条（33 条历史未登记 + 41 条待补，含 `20261204340000`/`20261205000000`），账本 1038 条 / max `20261205000000`。随后 `node scripts/ci/dump-status-checks.mjs` 重生成目录：**476 → 163 条状态 CHECK**（减少的 313 条是 dev 库遗留 `ck_*_standard` 旧约束与 archive/deprecated 表，干净重建库里不存在），158 个约束名中 156 条可在 `database/migrations` 溯源，2 条（`ai_models_status_check`、`sales_invoices_status_check`）来自 prod 基线快照。`status-set-classification` 随之新增 33 条（primitive=null 待判读）、清理 146 条失效；`status-registry.generated.ts` 已重生成；`--check` 全量 PASS。

### 本地测试环境读数（2026-12-05，重要）

**已修（2026-12-05）**：`docs/audit` 批次验收发现的 18 条 DB 测试失败收口。两层根因——① `.env` 的 `TEST_DATABASE_URL` 指向 `.../postgres`（且 `topems_test_runner` 库根本不存在）；② `finance.erp_receivables` 被 4 个 test 模块各写一份**互相冲突的 DDL**，`CREATE TABLE IF NOT EXISTS` 先建者定列集，后跑的一查 `currency`/`description` 就 `42703`，并发建 schema 还会撞 `23505 pg_namespace_nspname_index`。

处置：`CREATE DATABASE topems_test_runner OWNER topems_test_runner` + `.env` 改指该库（本地配置，不入库）；在 `lib/test-support` 新增唯一建表入口 `ensure_schema` / `ensure_finance_tables`（`pg_advisory_lock(hashtext('topems_test_schema'))` 串行化建 schema，表结构取所有测试模块的**超集**并对已存在的窄表逐列 `ADD COLUMN IF NOT EXISTS`，`id` 补 `DEFAULT gen_random_uuid()`）；prepayment / collection（2 处）/ receivable 的私有 DDL 全部改调该入口，`erp_collection_records` 也补到超集列。

读数：`cargo test -p topems-finance --lib` **1243 passed / 0 failed / 1 ignored**（此前 11 failed）。

本批实测：`cargo clippy -p topems-erp -p topems-finance --lib` 0 告警；`cargo test -p topems-finance --lib report_export` 4/4、`fake_data_ratchet` 6/6、`cargo test -p topems-erp --lib master_data_quality` 44/44 通过；`check:stubs` 27 handler/28 处一致；迁移账本 1050 / 磁盘 1026（已应用无文件 24，其中 2 条为外部批次 20261204350000/360000 无文件）。

B8 落地后，`master_data_quality_loop` 已无任何进程内状态（`OnceLock`/`Mutex` 全部删除），质量闭环的工单状态机、轨迹、数据域、RACI、修复工作流均为库内唯一真相。

后续前置（不在审计批次内）：501 的 16 条原「补」复核后全部为硬阻塞。三条先决条件已处置——导出契约已落地（B5，3 个 handler 真实化）、法人维度已拍板用既有 `company_id`、修复工作流已拍板落表；**仍阻塞的只剩**合并/抵消保持 ERP 唯一写入口（5 条，属设计约定不改）；IM 120 条 stub 按「改挂载或下线」逐条收口。

> **2026-12-01**：B392「SCM 权限契约三张皮收口」已合入 main——51 细码入字典（迁移 `20261202000072`（原 070 与主线退货结算、供应商 MDM 撞号后两次顺延）排在账本 anchor 之后才真正生效）+ 运行时 `check_scm_code` 与 utoipa 声明同码 + 8 条棘轮（`cargo test -p topems-scm --lib` 796 通过）+ `permissions.ts` 1243 码 + 门禁真绿。遗留 B393（legacy 兜底断链，已闭环见下条）/ B394（scm 裸事务 418 收敛）/ B415（24 条板式路由缺 spec 声明）见遗留清单 §8.75。

> **2026-12-02**：B393「SCM 模块级兜底断链」**已合入 main（`b80523143a`）**——`check_scm_code(claims, code)` 去掉 `legacy` 分支（只剩超管 / `scm:admin` / 该码本身三条），356 处调用点去第三参（103 个模块文件），13 个粗码端点改细码（`scm:supplier-delivery:read`、`scm:inbound-receipt:read|write`、`scm:purchase-contract:read|write`、`scm:purchase-order:read|approve`、`scm:supplier:read`，均复用已入典码），补 7 处折行漏网的模块级 `check_permission`；迁移 `20261202001000`（原 000900 与主线 status_check 撞号后顺延两次）把隐式兜底固化成显式授予（smoke 实测 +55 条、scm 域授予 298→353；开发库 `topems` 补授 88 条并补登账本）；棘轮 9 条并修掉「只匹配单行」的盲区；`cargo test -p topems-scm --lib` 810 通过、clippy 0 告警、fmt/manifest/迁移状态门禁全绿、drill anchor PASS（369s）。遗留 B394（scm 裸事务 418 收敛）/ B415（24 条板式路由缺 spec 声明）见遗留清单 §8.75。

## 执行纪律




1. **服务锁**：同一服务同一时间只允许一个批次改 `svc/<svc>/src/**`；完成验收后再移交。

2. **门禁先绿**：A 批未完成前，任何 “已验证” 结论都不成立；禁止再用 `strip=none` 之类临时覆盖作为收尾证据。

3. **不跳钩子**：不 `LEFTHOOK=0`；门禁红就修，不写「已知问题」放行。唯一例外是 `sqlx-cache-freshness`（单次 860s 会卡死提交）——此时允许 `--no-verify`，但必须手工单跑对应门禁并在提交信息里注明已跑。

4. **迁移纪律**：不修改已应用迁移字节；新迁移必须同时更新 manifest/checksums；生产只读，窗口外不做 DDL。

5. **权限口径**：模块入口用 `require_module_access("<模块>")`，不得用 `"<模块>:admin"` 顶替模块门。

6. **iam 禁动区**（B43-10）：`unified-core/iam` 的写入路径不得绕过 `iam_write_scope` + `check_role_write_target`；无拍板不入场。

7. **占位不合并**：本文件中每个 ID 对应一件可独立验收的事；执行时可拆批，但不得把两件事合并成一条 “优化”。

8. **每批留证**：提交信息写明批次 ID 与 before/after 读数；涉及数据库的批次附只读核对 SQL 与结果。


## 历史批次

- `docs/archive/TODO-历史批次-2026-11-17至20.md` —— 2026-11-17~11-20 的治理记录、可立即做清单（A–F）、决策建议、生产窗口（P1–P7）、执行次序、已关闭条目索引、仓库卫生记录。原文保留。
- 其中仍成立的生产窗口项与库内 RLS 实测残留，已提炼进遗留清单 §8；已完成项（如 44 条待上生产迁移）已在 §8 标注实测结果。
