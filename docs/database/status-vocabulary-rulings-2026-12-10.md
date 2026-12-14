# 状态词汇裁决（STATUS-PROVENANCE backend_gap 33 条）

- 日期：2026-12-10
- 范围：`scripts/ci/status-provenance-allowlist.json` 中 `category=backend_gap` 的 33 条
- 性质：口径裁决 + 落地顺序。本文不改白名单、不改基线，只回答「每条按什么规矩处置」

## 一、总规矩（先定原则，再逐条落）

1. **单一事实来源**：状态值只能由后端定义并在写入路径产出。前端不得自造字符串提交，
   也不得把 i18n 译名当值（`20261208480000` 的 `公路运输 → road` 就是这类事故）。
2. **一值一义**：同一业务语义只允许一个值、一个枚举、一处库约束。同义值（`denied`/`rejected`、
   `hrm.leave`/`tms.on_leave`）一律归一，保留后端已有或最先成型的那个。
3. **派生不占位**：能从既有字段推导的瞬时态（打印、扫码、签到、超时、健康档）用派生函数或视图算，
   不往 status 枚举里塞新值 —— 否则状态机会被展示需求污染，回填与统计全部失真。
4. **白名单只减不增**：`status-provenance-allowlist.json` 的条目是欠账，不是许可。
   每条补完后立刻删除对应条目；新增条目必须先回答「前端凭什么判它」。
5. **补后端三件套**：枚举（Rust `enum`）+ 写入路径（状态机迁移）+ 库约束（`CHECK`/状态机校验），
   三者缺一不算补完；只加枚举不改写入路径等于制造新的幽灵值。

## 二、处置类别

- **A 补后端**：真业务状态，无法派生 → 补枚举 + 写入 + CHECK。
- **B 归一/去重**：与已有值同义，或属共享组件的重复登记 → 前端改映射，删除该值。
- **C 派生**：事件类/可推导态 → 落时间戳或由关联表派生，不新增枚举。

## 三、逐条裁决

| # | 域 | 值 | 类别 | 裁决与落点 |
|---|---|---|---|---|
| 1 | admin | denied | B | 后端唯一拒绝态是 `rejected`；前端把 `denied` 映射为显示「拒绝」，禁止提交 `denied` |
| 2 | automation | timeout | C | 执行超时由 `started_at`/`finished_at` 与超时配置派生；结果记 `failed` + `error_code='timeout'`，不新增 status 值 |
| 3 | ehs | effective | A | 整改措施状态机缺「生效」档，补 ehs 枚举 + 写入 + CHECK |
| 4 | erp | ordered | A | 采购订单进度档，补 erp 采购状态机（与 scm 收货口径共用词表） |
| 5 | erp | partially_received | A | 同上，作 `ordered` 的中间档，一并落 CHECK |
| 6 | finance | partial_received | B | 与 erp 同义复用；财务侧应读采购进度或用自己的 `settlement_status`，不重复定义 |
| 7 | finance | repaying | A | 贷款/应付还款流程态，补 finance 还款状态机 |
| 8 | hrm | in_review | A | 人事流程复核档，补 hrm 流程枚举 + 写入 |
| 9 | hrm | leave | B | 与 `tms.on_leave` 归一为一个 `on_leave`，hrm 为唯一 owner，tms 只读 |
| 10 | hrm | probation | A | 员工状态枚举必含档，补 `employment_status` 并回填存量 |
| 11 | hrm | resigned | A | 同上，与 `probation` 同批；同时补离职时间戳字段 |
| 12 | im | already_friends | A | `friendship_status` 枚举 + 关系表 CHECK，由好友申请通过事务写入 |
| 13 | lims | printed | C | 打印是事件：落 `printed_at`/`printed_by`，前端派生「已打印」 |
| 14 | lims | scanned | C | 同上，落 `scanned_at`/`scanned_by` |
| 15 | master | proposed | A | 主数据变更流程待提议档，补 master 流程状态机 |
| 16 | mobile | checked_in | C | 由考勤打卡记录派生，不写 status |
| 17 | mobile | checked_out | C | 同上 |
| 18 | mobile | not_checked_in | C | 「无当日记录」派生，天然不该是状态值 |
| 19 | monitor | unhealthy | A | 健康档枚举补 `unhealthy`，分级阈值在后端算，前端只读档位 |
| 20 | qms | contained | A | 8D 遏制档，补 qms 流程枚举 + 写入 |
| 21 | scm | caution | A | 供应商风险档位枚举（caution/warn/…）补齐并落 CHECK |
| 22 | scm | decided | A | 询价/比价决策完成档，补 scm 询价状态机 |
| 23 | scm | negotiating | A | 议价中，同上同一状态机 |
| 24 | srm | bidding | A | 寻源招标阶段，补 srm 寻源状态机（与 scm 询价词表统一） |
| 25 | srm | evaluating | A | 评标中，同上 |
| 26 | tms | on_leave | B | 归一到 hrm 的 `on_leave`（见 #9），tms 删除自有值 |
| 27 | web-shared | compliant | A | 合规评价档由后端算；注意 `non_compliant` 尚未登记，补枚举时一并纳入，避免下一轮再欠账 |
| 28 | web-shared | escalated | A | 工单升级态，补 admin/ticket 状态机 |
| 29 | web-shared | not_checked_in | B | 与 #18 同源，共享组件重复登记，删 |
| 30 | web-shared | proposed | B | 与 #15 同源，删 |
| 31 | web-shared | timeout | B | 与 #2 同源，删 |
| 32 | web-shared | unhealthy | B | 与 #19 同源，删 |
| 33 | wms | quality_check | A | 质检中档，补 wms 质检状态机（其余 wms 值均已有据） |

合计：A 19 条、B 8 条、C 6 条。

## 四、落地顺序（按返工成本从低到高）

1. **先做 B（8 条）**：纯前端映射与白名单删除，零迁移风险，一次 PR 即可消掉 8 条欠账。
2. **再做 C（6 条）**：加时间戳列属加列迁移 + 派生函数，需一个窗口；不加任何 status 值。
3. **最后做 A（19 条）**：按模块分批（hrm 3 条、erp/scm/srm 6 条、qms/ehs/wms 3 条、
   finance 1 条、master 1 条、im 1 条、monitor 1 条、admin/ticket 1 条、合规 1 条），
   每批一个小 PR：枚举 + 写入路径 + CHECK + 白名单删除，四件套同批提交。

## 五、门禁策略（与本次裁决配套）

- `check-status-provenance.mjs --gate` 建议纳入每小时守望（已登记为待办）。
- 白名单条目数只允许下降；任何 PR 增加 `backend_gap` 条目，必须在 PR 描述里给出
  「前端凭什么判它」+ 本条属于 A/B/C 哪一类，否则评审直接打回。
- A 类补完后，对应域的库约束必须能在 `check-status-enums` 里看到；看不到即视为没补完。
