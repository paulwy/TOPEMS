# 前端缺口双机并行实施方案（2026-12-08）

> 背景：`docs/architecture/inventory.md` 为 29 个后端服务 / 35 个前端模块；P6 实测 1111 个调用点、RED 0。
> 缺口不在“整块模块”，而在“后端端点已上线、前端无页面/入口”的子模块，以及 42 处页面空处理器。
> 本方案把剩余工作拆成两条互不冲突的线，分别在两台 Mac 上并行推进。

## 1. 线路定义

| 线路 | 机器 | 角色 | 分支 | worktree |
|---|---|---|---|---|
| A 线 | 星斋的 Mac mini | 全栈 / 生产发布机 | `feat/fe-gap-a-fin-file` | `~/TOPEMS-fe-a` |
| B 线 | air MacBook Air | 前端开发机 | `feat/fe-gap-b-biz` | `~/TOPEMS-fe-b` |

- A 线可跑 Rust 服务、数据库、API contract、构建与发布。
- B 线只做前端；接口以 OpenAPI 契约和 A 线联调结果为准，不连生产库。
- 当前阶段分支：`chore/fe-gap-phase0`（只含本方案与进度文件，先合入 main）。

## 2. 铁律

1. **一个模块只归一条线**：`module-configs/<模块>`、`components/<模块>`、`api/<模块>`、`locales/{zh,en}/<模块>.json` 同属一个 owner，另一条线不碰。
2. **共享文件单点改**：`config/permissions.ts`、`routes/v2/index.ts`、`lib/navigation/moduleMapping.ts` 在 Phase 0 之后不再由两条线分别修改。
3. **不新增权限码**：数据库 `core_permissions` 没有的码一律不加（否则 `check-menu-permission-codes` 会红）。新页面复用既有码：
   - 司库 → `finance:treasury:read/write`
   - 结算 → `finance:settlement:read/write`
   - 风控 → `finance:risk:read/write`
   - 预测 → `finance:budget:read`
   - 报表 → `finance:report:read`
   - 决策 → `finance:decision:read`
   - 审计 → `finance:audit:read`
   - 税务 → `finance:tax:read`
   - 文件中心 → `file:read` / `file:admin`
   - EHS 同步 → `ehs:data_sync:read`
   - IM 位置共享 → `im:read` / `im:write`
   - 工单知识库 → `ticket:knowledge:read`
   - 合同草拟 → `scm:contract:create`
4. **不造假**：无数据用 `EmptyState`，失败用 `ErrorState + 重试`，禁止 mock、`?? 0` 冒充指标、`Math.random` 填充。
5. **基线不在分支改**：`scripts/ci/empty-handlers-baseline.json` 只在全部合入后在 `main` 上由 A 线统一重写。

## 3. 分工矩阵

| 项 | A 线（mini） | B 线（air） |
|---|---|---|
| 模块 | finance、doc（文件中心）、`svc/unified-core/src/modules/file` | im、ticket、ehs（仅同步页）、scm（仅草拟合同入口）、rd/tms/pm/qms/mobile 空实现清理 |
| 前端目录 | `components/finance/**`、`api/finance/**`、`locales/*/finance.json`；`components/doc/**`、`api/file/**`、`locales/*/doc.json` | `components/im/**`、`api/im/**`、`locales/*/im.json`；`components/ticket/**`、`api/ticket/**`、`locales/*/ticket.json`；`components/ehs/Sync*`、`locales/*/ehs.json`；`components/scm/ContractCoverage*`、`locales/*/scm.json`；rd/tms/pm/qms 指定页面 |
| 后端目录 | `svc/unified-core/src/modules/file/**` | 无（只读后端契约） |
| 发布 | 唯一发布方 | 不发布 |

互不重叠校验：以上目录无交集；i18n 只改各自模块 JSON，不碰 `locales/zh.json`、`locales/en.json` 聚合。

## 4. Phase 0（A 线，0.5 天）

1. 从 `origin/main` 拉 worktree，分支 `chore/fe-gap-phase0`。
2. 提交本文件 + `fe-gap-progress-a.md` + `fe-gap-progress-b.md`。
3. 确认现有权限码足够（见 §2.3），本阶段**不修改** `permissions.ts`。
4. PR 合入 main 后，两条线从新 main 拉各自分支。

## 5. A 线批次

| 批次 | 内容 | 页面 | 端点 | 预估 |
|---|---|---|---:|---:|
| A1 | 司库 V58：现金池、调拨、流动性、预测场景 | 现金池、流动性看板 2 页 | 22 | 4d |
| A2 | 结算 V55：发票匹配、过账、异常 | 结算中心 1 页 | 19 | 4d |
| A3 | 风控 V59 + V54/V56 已有 API | 信用风险、反欺诈、税务申报 3 页 | 56 | 6d |
| A4 | 预测 V53 / 报表 V57 / 决策 V60 / 审计 V52 | 4 页 | 69 | 7d |
| A5 | 文件中心：分享、统计、导出、权限（先修 3 处 501） | 文件中心 1 页 | 6 | 3d |
| A6 | 全量门禁 + 构建 + 发布 | — | — | 2d |

要点：
- 每批先落 `api/finance/<子模块>.ts` + 类型（以 Rust struct 为准；OpenAPI 这些路径是 Auto-Backfill，没有 body schema），再建页面，最后加菜单。
- 菜单权限默认不绑角色，业务未启用时页面不可见。
- 文件中心 501：`svc/unified-core/src/modules/file/manage.rs` 的 `files/shared`、`files/stats`、`files/export`（及权限批量），先补后端再上页面。

## 6. B 线批次

| 批次 | 内容 | 预估 |
|---|---|---:|
| B1 | 工单知识库 + 反馈页：接 `api/ticket/knowledgeArticle.ts`、`readOps3.ts`（当前两条封装零引用） | 4d |
| B2 | IM 位置共享：地理围栏、POI、位置消息（8 端点），复用 `components/gis/AmapLayer` | 5d |
| B3 | EHS 数据同步页（12 端点，`api/ehs/sync.ts` 已就绪）+ SCM 合同覆盖页“一键草拟合同”（2 端点） | 4d |
| B4 | 空实现清理：rd 8、tms 6、mobile 3、pm 3、qms 3 等 42 处基线逐条接真实方法 | 5d |
| B5（可选） | 原生 App 补页：巡检 patrol、扫码 scan、质量 quality（需产品确认） | 5d |

## 7. 排期（4 周并行）

| 周 | A 线 | B 线 |
|---|---|---|
| W0 | Phase 0 + A1 开工 | 拉分支、读方案、B1 开工 |
| W1 | A1 司库、A2 结算 | B1 工单、B2 IM |
| W2 | A3 风控/税务 | B2 收尾、B3 EHS+SCM |
| W3 | A4 预测/报表/决策/审计 | B4 空实现清理 |
| W4 | A5 文件中心 + A6 全量门禁 | B5（可选）+ 交叉验收 A 线页面 |

## 8. 每批 DoD

```bash
pnpm --filter topems-portal typecheck
pnpm --filter topems-portal exec eslint <改动文件>
pnpm --filter topems-portal test:unit
node scripts/ci/check-empty-handlers.mjs --changed-only
node scripts/ci/check-i18n.cjs --mode=quality --strict
node scripts/ci/check-nav-route.cjs --strict
pnpm --filter topems-portal build
```

页面级：
- 路由 + 权限码 + 中英文 key 三件齐；
- Loading / Error(重试) / Empty 三态；
- 无 mock、无假 KPI；
- 至少 1 个 api 单测 + 1 个页面渲染测试；
- 后端 501/空表时显示“功能未启用/暂无数据”。

## 9. 合并与发布

- PR 粒度：A1–A5、B1–B4 各一个 PR，不做巨型 PR。
- 合并顺序：Phase 0 → B 线小 PR → A 线 A1→A5。文件不重叠，无需互等。
- 基线：全部合并后由 A 线在 main 上 `--write-baseline`，单独提交。
- 发布只走 A 线：mini 构建 `dist`、切 `current` 软链、保留上一版回滚；air 永不发布。
- 生产安全：A 线开发只在 `~/TOPEMS-fe-a` + dev 端口，不重启 mini 上 prod 进程；发布窗口再构建切换。

## 10. 风险与对策

| 风险 | 对策 |
|---|---|
| 财务高级模块 `Reserved: 待业务接入`，页面只能空态 | 先验收页面与交互；种子/权限绑定随业务启用补，不为好看造假数据 |
| A 线 166 端点体量大 | 子模块分批合并；A1/A2 先上线，V57/V60 可顺延，不阻塞发布 |
| 两条线改 i18n 聚合文件 | 只改 `locales/{zh,en}/<模块>.json` |
| 空实现基线冲突 | 分支内不更新基线，合并后统一重写 |
| mini 生产/开发混跑 | worktree + 独立端口；发布前工作区必须干净，只从 tag 构建 |
