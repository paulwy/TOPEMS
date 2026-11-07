# Docs 盘点清单（2026-11-07）

> 范围：`docs/**` 只读盘点 + W6-A/B 批次 1 治理结果
> 统计口径：`find docs -name '*.md'`，不含图片、YAML、JSON、SQL、CSV

## 1. 总量与一级目录

| 指标 | 治理前 | 治理后 |
|---|---|---|
| Markdown 篇数 | 585 | **590**（+3 模块文档 +2 质量文档；归档移动不改变总数） |
| 一级目录 | 25（含空壳 `docs-center`） | **24**（删除 `docs-center`） |
| archive 文件数 / 其中 md | 149 / 117 | **162 / 129** |
| `docs/modules` 篇数 | 21 | **24**（business 17 + core 6 + 索引） |

### 一级目录明细

| 目录 | md 篇数 | 最近更新 | 状态与说明 |
|---|---:|---|---|
| admin | 23 | 2026-10-20 | 运维文档，低频更新但内容仍有效 |
| api | 35 | 2026-11-07 | 活跃；`openapi-aggregated.*` 为生成物，归 W6-C |
| architecture | 36 | 2026-11-07 | 已归档 7 篇旧规划/快照 |
| archive | 129 | 2026-11-07 | 归档区，保留可追溯 |
| assets | 1 | 2026-10-12 | 图片/附件说明 |
| audit | 58 | 2026-11-07 | 审计记录；带日期的一次性报告较多 |
| changelog | 4 | 2026-10-15 | 版本变更记录 |
| database | 19 | 2026-11-06 | 活跃；迁移口径与 RLS 文档 |
| deploy | 11 | 2026-11-06 | 活跃 |
| design | 13 | 2026-10-29 | UI/导航设计 |
| developer | 31 | 2026-11-07 | 活跃 |
| frontend-engine | 1 | 2026-11-02 | 单篇 backlog |
| getting-started | 5 | 2026-10-23 | 入门 |
| modules | 24 | 2026-11-07 | 本批新增 3 篇 |
| onboarding | 1 | 2026-10-29 | 活文档 |
| performance | 7 | 2026-10-12 | 低频 |
| project | 8 | 2026-10-26 | `project/TODO.md` 为旧版真相源（已标注归档） |
| quality | 31 | 2026-11-07 | 活跃；本盘点与 W5-A 落盘于此 |
| reports | 101 | 2026-10-29 | 含 archive/audit/e2e/registries 子目录 |
| sales | 5 | 2026-10-12 | 低频 |
| security | 9 | 2026-11-02 | 活跃 |
| testing | 5 | 2026-10-12 | 低频 |
| training | 3 | 2026-10-12 | 低频 |
| user-guide | 23 | 2026-10-12 | 用户手册，随功能迭代需更新 |

## 2. 过时文档结论

判定标准：内容与当前代码/架构/迁移口径明显脱节，或为一次性阶段快照且已被后续文档取代。

### 2.1 已归档（本批，移至 `docs/archive/`）

| 原路径 | 归档位置 | 依据 |
|---|---|---|
| `architecture/database.md` | `archive/misc/database-architecture-spec-v2.md` | v2.0 旧规范，仍写 `plugin_erp`/`plugin_hrm` schema；实际代码已统一为 `erp`/`hrm`（W2 审计已确认） |
| `architecture/implementation-overview-2026-10-03.md` | `archive/misc/` | 2026-10 阶段实施快照，已被 architecture/overview 与 quality 审计取代 |
| `architecture/regression-baseline-r1.md` | `archive/misc/` | 2026-10-03 回归基线，后续 R2 与现行门禁已覆盖 |
| `architecture/regression-baseline-r2.md` | `archive/misc/` | 同上 |
| `architecture/next-work-plan-20261029.md` | `archive/misc/` | 计划已被仓库根 `TODO.md`（并行工作流 W1–W6）取代 |
| `architecture/contract-gap-63-diagnosis-20261029.md` | `archive/misc/` | 一次性缺口诊断；`web_contract_gap_list.md` 已全部核销 |
| `architecture/local-ci-equivalent-report-2026-10-08.md` | `archive/reports-2026-10/` | 一次性 CI 复跑报告 |
| `database/Phase D DB 兜底登记-2026-10-23.md` | `archive/misc/` | 一次性兜底登记，处置已完成 |
| `database/P2-迁移草稿登记-2026-10-24.md` | `archive/misc/` | 迁移草稿登记，草稿已落地/废弃 |
| `TOPEMS-20261028-B类清单更正说明-供主开发.md` | `archive/misc/` | 一次性口径更正说明，结论已并入审计文档 |
| `plugin.yaml-schema-合一登记-2026-10-23.md` | `archive/misc/` | 一次性 schema 合一登记 |
| `契约缺口阶段二核销处置记录-2026-10-30.md` | `archive/misc/` | 核销已完成，`web_contract_gap_list.md` 保留为唯一豁免清单 |

引用修复：`docs/architecture/README.md`、`docs/architecture/overview.md`、`docs/api/README.md`、仓库根 `README.md`、`docs/web_contract_gap_list.md`。

### 2.2 确认过时但本批不移动（避免高密度引用断链）

| 文档 | 问题 | 建议 |
|---|---|---|
| `docs/project/TODO.md` | V516 旧版任务源，已被根 `TODO.md` 取代；9 处引用 | 保留归档横幅；W6-E 收敛时统一改指向根 `TODO.md` 后再移动 |
| `docs/database/postgres-native-migration-20261008.md` | 文档顶部已自标「迁移体系已改为 flyway 结构」并引用归档方案 | 作为历史迁移记录保留；W6-C 迁移文档收敛时再归档 |
| `docs/quality/TOPEMS-架构分析报告-2026-10-02.md` | 被 2026-11-07 架构/目录审计细化取代，但决策文档仍引用其证据 | 保留，等待决策文档回链后再归档 |
| `docs/modules/business/pm-module.md` | 头部「实施状态：2026-06-23 已完成」与当前 PM/工单路由不完全一致 | 内容更新而非归档（W6-B 后续批次） |
| `docs/api/openapi-aggregated.yaml|json`、`docs/api/openapi.yaml|json` | 生成物，时间戳与各服务路由不同步 | 归 W6-C 改为按服务生成 |

## 3. 重复文档结论

| 主题 | 并存文档 | 处理 |
|---|---|---|
| 数据库设计 | `architecture/database.md` vs `database/database-design.md` | 前者已归档；后者为唯一权威（本批已统一引用） |
| 任务真相源 | 根 `TODO.md` vs `docs/project/TODO.md` | 根为唯一真相源；project 版保留归档横幅 |
| 架构分析 | `quality/TOPEMS-架构分析报告-2026-10-02.md` vs `quality/architecture-directory-shared-ui-docs-data-audit-2026-11-07.md` | 后者覆盖前者结论；保留前者作历史证据 |
| OpenAPI 聚合 | `openapi-aggregated.*` vs `openapi.*` | 生成物重复，W6-C 收敛 |
| 模块权限口径 | `memory` 中的会话结论 vs `quality/module-permission-unification-2026-11-07.md` | 以落盘文档为准 |

## 4. 模块文档覆盖缺口

见 [docs/modules/README.md](../modules/README.md#覆盖缺口2026-11-07-盘点)：28 个服务中，盘点前 20 篇文档覆盖 17 个、缺 11 个；本批补齐 3 个后为 **20/28 覆盖、缺 8 个**
（communication、integration、master-data、monitor、plugin-registry、search、ticket、tms）。

本批补齐 3 个：portal、mobile、unified-core。

## 5. 后续批次建议

1. W6-B 后续：补 8 个模块文档（优先 communication、integration、monitor）。
2. W6-C：OpenAPI 聚合产物按服务拆分生成，`openapi-aggregated.*` 标记 deprecated。
3. W6-E：目录收敛——`reports/` 下一次性报告按年份归档，`audit/` 保留索引 + 归档，移动前统一回链。
4. 文档统计脚本化：把本清单第 1 节表格改为 `scripts/docs-stats` 生成（W6 接线时落地）。
