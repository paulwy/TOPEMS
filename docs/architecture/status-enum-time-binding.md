# 状态枚举与时间类型绑定（P3-15）

> 目标：把"靠清单维护"的两件事变成"靠约束维护"——库里改了，代码侧门禁立刻知道。
> 起点：`docs/database/status-check-catalog.json`（库实测）、`docs/audit/2026-11/时间类型绑定缺陷清单-2026-11-14.md`（一次性扫描）。

## 一、状态：三层，一个真源

```
PostgreSQL CHECK / enum          ← 真源（DDL）
        │  扫描
        ▼
docs/database/status-check-catalog.json         61 条 CHECK · 5 个 enum 类型 · 59 个 status 列
        │                                         665 个 status 类列无约束（UNCONSTRAINED 清单）
        ├──► packages/shared-types/src/status-registry.generated.ts   ← 生成物，勿手改
        │        STATUS_CONSTRAINTS['mes.work_orders.status'] = ['cancelled','completed','in_progress','paused','pending']
        │        StatusValueOf<'mes.work_orders.status'>              ← 类型级取用
        │
        └──► scripts/ci/status-set-classification.json                ← 值集 → 基元 的映射
                 │
                 ▼
            packages/shared-types/src/status-vocabulary.ts            ← 5 个基元（跨表复用）
                ACTIVE_INACTIVE      active|inactive                  （5 表）
                LIFECYCLE            pending|active|archived|inactive （2 表）
                LIFECYCLE_STATE      draft|active|archived|inactive   （1 表）
                APPROVAL             pending|approved|rejected         （2 表）
                TASK_PROGRESS        pending|in_progress|completed     （3 表）
```

**为什么只有 5 个基元**：53 个值集里，真正跨表复用的只有这 5 组；其余 48 个是业务专用（`qa_eightd_reports` 的 `containment/root_cause/permanent_action`、`finance.sales_invoices` 的 `issued/overdue/paid`）。给每个都造一个枚举只会重蹈 `business-status.ts` 的覆辙——那份 200+ 值平铺枚举全仓 0 引用，正是因为"大而全"没有使用场景。

**`business-status.ts` 的处理**：保留（少量老页面当常量表用），但加 `@deprecated` 指向基元与 `StatusValueOf`；同时补齐了 47 个库里有、枚举里没有的值（`DB_` 前缀），由门禁第 5 条长期盯住覆盖率，不再靠人发现。

### 门禁 `scripts/check-status-enums.mjs`

| 规则 | 拦什么                                      | 严重度                                         |
| ---- | ------------------------------------------- | ---------------------------------------------- |
| 1    | 生成物与 catalog 不一致（改了库忘了重生成） | FAIL                                           |
| 2    | catalog 出现新值集但分类表没登记            | FAIL（逼人做一次"这是业务专用还是基元"的判断） |
| 3    | 分类表引用了不存在的基元                    | FAIL                                           |
| 4    | 基元里含库里不允许的值（前端可能写出脏值）  | FAIL                                           |
| 5    | `BusinessStatusCode` 未覆盖库内值           | WARN                                           |

```bash
node scripts/gen-status-registry.mjs --write   # 刷新生成物
node scripts/check-status-enums.mjs --gate     # pre-commit 钩子 status-enum
```

## 二、时间：把 65 条清单变成"只许降"的下界

清单记录的 65 条缺陷同源：请求体用 `String` 承接时间，SQL 里 `issued_date = $1` 没有 `::date`，PG 报 `column ... is of type date but expression is of type text`。

一次性清单的问题不是不准，是**修一条少一条、但没人能证明没有新增**。`scripts/check-time-binding.mjs` 把它变成可复跑的护栏：

**判据（三重同时满足才报，避免把 `DateTime<Utc>`/`Uuid` 的正确绑定也算进来）**

1. SQL 里出现 `<时间语义列> = $n`（或 `INSERT` 的列清单与 `VALUES` 位置对应），且该 `$n` 没有 `::date|::timestamptz|::timestamp` 或 `CAST($n AS ...)`；
2. 同文件的 struct 里该字段声明为 `String` / `Option<String>`（若已是 `DateTime`/`NaiveDate`/`Uuid` 则跳过）；
3. bind 顺序按 sqlx 约定与 `$n` 对应，实参形如 `&req.<field>`。

**当前结果**：扫 1830 个 `.rs`，高置信命中 **12 条**，已冻结为 `scripts/ci/time-binding-baseline.json`；`--gate` 只报 baseline 之外的新增，`--update` 允许条目减少、拒绝抬高。

**边界（不夸大）**：这是**下界**不是全量——动态拼 SQL、`query_as!` 宏、跨函数传参都会漏（清单 65 条里约 50 条被判据放过，因为 bind 实参是局部变量而非 `req.` 字段）。真正的根治是把热路径逐步换成 `query!` 宏（编译期校验类型），这件事没做，也不在本轮的范围内。

```bash
node scripts/check-time-binding.mjs            # 报告 + 修复进度
node scripts/check-time-binding.mjs --gate     # pre-commit 钩子 time-binding
node scripts/check-time-binding.mjs --update   # 修复后收敛 baseline（只许降）
```

## 三、与既有机制的关系（避免又造一条源）

仓库里已有一道 `status-enum-contract`（`docs/database/status-enum-db-contract.json` + `scripts/ci/check-status-enum-contract.mjs`），管的是**后端 Rust `DB_VALUES` 常量 ↔ DB CHECK**，11 条已收口条目。

两者不重叠、不冲突：

| 机制                                                    | 管什么                         | 侧   |
| ------------------------------------------------------- | ------------------------------ | ---- |
| `status-enum-contract`                                  | Rust 常量 ↔ DB 约束 逐条绑定   | 后端 |
| `status-registry.generated.ts` + `status-vocabulary.ts` | DB 约束 → 前端可 import 的类型 | 前端 |
| 本文件的 catalog                                        | 两者共同的库实测快照           | 真源 |

输出链路：DDL → catalog → （后端）DB_VALUES 契约 / （前端）StatusValueOf。改库只改一处，两端各自门禁。

## 四、复跑清单

```bash
node scripts/gen-status-registry.mjs --check          # 生成物是否最新
node scripts/check-status-enums.mjs --gate            # 状态词表契约
node scripts/check-time-binding.mjs --gate            # 时间绑定只许降
node scripts/ci/check-status-enum-contract.mjs        # 后端 DB_VALUES ↔ DB（既有）
```

## 五、已知未收口

- 665 个 status 类列**没有 CHECK 约束**（`UNCONSTRAINED_STATUS_COLUMNS`），当前只能靠应用层校验；补约束是数据治理专项，不在本轮。
- 时间绑定：清单 65 条中约 50 条未被判据覆盖；EHS/LIMS/master-data 为历史重灾区（`CREATE` 接口调用即 500），逐条修复需要连库回归，未在本轮做。
- 前端页面仍大量直接写字面量（`status === 'completed'`），未强制走 `StatusValueOf`；强制化需要一次批量替换 + 视觉回归。
