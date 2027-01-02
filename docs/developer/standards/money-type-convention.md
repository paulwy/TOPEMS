# 金额与数值类型统一契约（TOPEMS）

> 目标：消灭金额在数据库、Rust 实体、DTO/API 三层之间的类型漂移，让"钱"在整个系统里有唯一语义：金额用 `Decimal`，比率/分数/阈值用 `f64`，互不串用。
> 依据：2026-12-26 对 hardening 迁移 `20261221205000_data_layer_hardening_tx.sql`（111 个金额列 / 62 表改 `numeric(18,4)`）与 Rust 模型字段的对照复核。
> 同类约定：日期时间见 `date-type-convention.md`。
> 出参口径：2026-12-26 owner 拍板——金额出参为 **JSON 字符串**（`Decimal` 默认序列化，详见 §3.3），入参 number/字符串双收。

## 1. 分层契约（一句话版）

```
数据库列            Rust 实体                  Rust DTO / API
─────────          ─────────                ─────────────
numeric(18,4)  →   Decimal / Option<Decimal> → Decimal / Option<Decimal>（serde 输出 JSON string）
double precision → f64                       → f64（仅限比率/分数/阈值，非金额）
（禁止）金额列用 float8/double/real            （禁止）实体金额用 f64
```

**金额字段在实体层与 DTO/API 层全链 `Decimal` 透传，不在边界 `.to_f64()` 转回浮点。** 比率、分数、概率、权重、阈值等非金额数值保持 `f64`，不跟随金额一起改 `Decimal`；但它们里**列已被迁移改成 `numeric(18,4)` 的那部分**按 §2「列类型优先」读 `Decimal`，不得为"保持 f64"回退成 `::float8`。

## 2. 语义分类（先判语义，再选类型）

| 语义 | 典型字段 | DB 列 | Rust 类型 |
|---|---|---|---|
| 金额 / 计价 | 单价 `unit_price`、金额 `amount`、税额 `tax_amount`、余额 `balance`、预算 `budget`、成本 `cost`、分配额 `allocation`、转账额 `transfer`、差额 `difference_amount`、额度 `limit` | `numeric(18,4)` | `Decimal` / `Option<Decimal>` |
| 比率 / 税率 / 折扣率 | `rate`、`tax_rate`、`discount`、`percentage`、`compliance_rate` | 按列既有类型：`double precision` 或 `numeric(18,4)` | 按列类型：`double precision` ⇒ `f64`；`numeric(18,4)` ⇒ `Decimal`（见下方「列类型优先」条款） |
| 分数 / 概率 / 置信度 / 权重 | `score`、`confidence`、`probability`、`weight`、`accuracy`、`trust_score` | `double precision` | `f64` |
| 阈值 / 比率型指标 | `threshold`、`current_value`（指标）、`capital_adequacy`、`liquidity_ratio` | 按列既有类型 | 按列类型：`numeric(18,4)` ⇒ `Decimal`，其余 ⇒ `f64` |
| 数量 / 工时 / 件数 | `quantity`、`hours` | 按业务语义 | 不在本契约强制；改动前先核列类型 |

> 判不准时回迁移文件看列类型、回 SQL `FROM/INTO` 核对实体归属；**字段名静态匹配会跨表误配**（同名金额列分属不同实体），不得只凭字段名选类型。

**列类型优先于语义分类**：比率 / 指标列若已被迁移改成 `numeric(18,4)`（如 hardening 迁移 `20261221205000_data_layer_hardening_tx.sql` 已迁的 `tax_rate`、`rate`、`compliance_rate`、`current_value`、`impact_value` 等），该字段必须按列类型读 **`Decimal`**，**禁止再走 `::float8` / `row.get::<f64>` 过渡**；这类比率只在 `Decimal` 域算完、展示前最后一步才转 `f64`。上表「比率 → `f64`」仅适用于列仍为 `double precision` 的字段。

**刻度由字段名决定（0–100 vs 0–1）**：比率类字段名同时承担刻度声明，避免同一值被前端乘两次 100。

| 字段名后缀 | 刻度 | 典型 | 前端处理 |
|---|---|---|---|
| `_rate` / `_pct` / `*_percentage` | **0–100 百分数** | `on_time_delivery_rate`、`budget_adherence_rate`、`resource_utilization_rate`、`utilization_rate`、`budget_utilization_rate` | 直接拼 `%`，**不得再 `* 100`** |
| `_ratio`（无 rate 后缀的分数） | **0–1 分数** | `calc_budget_usage_ratio`、`completion_ratio` | 展示时 `* 100` 或交格式化函数 |

- 计算型分数若下游字段名以 `_rate` 结尾，必须在 DTO 边界乘 100 换成百分数，**不要**把 0–1 值直接塞进 `_rate` 字段；反之亦然。
- 存量核对结论（2026-12-30 更新）：`rd` 的 `project_report` 三个 `_rate` 已按 0–100 出网并 `round_dp(4)`；`rd` 内部工具函数按 0–1 命名 `calc_budget_usage_ratio`；`mes.capacities.utilization_rate`（`numeric(5,2)`，0–100）已按列类型改 `Decimal` 读、出网字符串，`capacity.rs` 的 `::float8` 已清到 0，`ProcessFlowPage.tsx` 的 100 倍刻度错配同步修正（后端 `process_flow.rs` 本就按 0–100 算）。

## 3. 各层细则

### 3.1 数据库层（`database/migrations/*.sql`）

| 语义 | 唯一允许类型 | 禁止 |
|---|---|---|
| 金额 / 计价 | `numeric(18,4)` | `double precision`、`real`、`float`、`int/bigint` 直接存金额 |
| 比率 / 分数 / 阈值 | `double precision`（或既有约定） | 为"存金额"才建的浮点列 |

- 新建金额列一律 `numeric(18,4)`；金额换算、四舍五入在数据库侧用 `round(...::numeric, 4)`。
- 存量浮点金额列属待清理债，按批次迁移，不在本契约内强行整表改写。

### 3.2 Rust 实体层（`#[derive(FromRow)]` / DB 映射 struct）

| 语义 | 唯一允许类型 | 禁止 |
|---|---|---|
| 金额 | `Decimal` / `Option<Decimal>` | `f64`、`f32`、`String`、`bigdecimal::BigDecimal`（除非 crate 内已统一） |
| 比率 / 分数 / 阈值 | `f64` / `Option<f64>`（列已迁 `numeric(18,4)` 者按 §2「列类型优先」读 `Decimal`） | 把列仍为 `double precision` 的比率一起改 `Decimal` |

- 实体金额字段用 `f64` = **违规**，按本契约清单逐批改。
- 聚合路径（`SUM(col)` / `AVG(col)`）返回 `numeric`，解码必须用 `Decimal`；**禁止** `row.get::<Option<f64>>("sum_col")` 这类绕过 `FromRow` 的浮点解码。
- 同 struct 内金额字段与比率字段可并存（如 `amount: Decimal` + `percentage: f64`），逐字段判定，不要整 struct 改 `Decimal`。

### 3.3 Rust DTO / API 层

- 入参、出参的金额字段直接声明 `Decimal` / `Option<Decimal>`，与实体同类型，全链透传；**不在出参边界 `.to_f64()`、`.to_f64_retain()` 转回浮点**。
- 序列化（出参）：金额以 JSON **字符串** 出网。workspace 只开 `rust_decimal` 的 `serde`、未开 `serde-float`，该组合下的默认实现就是 `serialize_str`（`rust_decimal/src/serde.rs` 的 `#[cfg(not(feature = "serde-float"))] impl Serialize for Decimal`），无需逐字段加 `serialize_with`。
- **禁止开启 `serde-float`，禁止用 `serde_with` 变体或 DTO 边界 `.to_f64()` 把金额出参改成 number**：`serde-float` 的实现是 `to_f64().unwrap()`，值超 f64 范围会 panic；且 `numeric(18,4)` 的 18 位总精度本就超出 f64 的 15–17 位有效十进制位，改回 number 等于把精度收口的收益在最后一步丢掉。
- openapi 侧同口径：`utoipa` 只开 `decimal`，该 feature 把 `Decimal` 映射为 schema `String`；`decimal_float` 与之互斥且映射 `Number`，不得启用，也不得用 `value_type = "number"` 逐字段覆盖。前端 `apps/web/src/api/**` 的金额字段类型写 `number | string`，读值一律先经 `parseMoney()` 解析再参与运算（字符串直接做 `+` 会变成拼接）。
- 入参：`Decimal` 的 `Deserialize` 走 `deserialize_any`，number 与字符串都接受，前端传十进制字面量即可；入参不强制改成字符串。
- OpenAPI 表达：字段类型是 `Decimal`，utoipa 的 `decimal` feature 恒把 schema 标成 `string`；而入参实际 number/字符串双收，OpenAPI 表达不出这种联合类型。按 spec 生成客户端时一律按 `string` 处理，调用侧再按「入参双收」传值即可，不要据此把后端改成只能收字符串。
- 比率/分数/阈值字段保持 `f64` 出参（列已迁 `numeric(18,4)` 的比率按 §2「列类型优先」以 `Decimal` 出参，序列化同金额走字符串）；增长率等派生比率在 `Decimal` 域算完，**最后一步**才转 `f64` 用于展示（参照 `financial_reports` 的 `decimal_growth_rate`）。
- **派生比率/分数不得字符串化出网**：0–1 分数与 0–100 百分数一律保持 number。理由：比率的精度需求是 4 位小数级，用不上 `numeric(18,4)` 的 18 位；一旦改成字符串，进度条、图表（recharts）、`Math.min`、排序、阈值判断全都要先 `parseFloat`，且与 `formatNumber` 的格式化路径割裂。金额走字符串、比率走 number 是两条并列口径，不要相互套用。
- 刻度按 §2 刻度表：`_rate` 出 0–100、`_ratio` 出 0–1；字段改名时若同时改刻度，必须在 PR 正文列为破坏性变更并同步前端。

### 3.4 计算与边界

- 金额的比较、求和、分摊、税额计算一律在 `Decimal` 域完成（`Decimal::ZERO`、`Decimal::from`、`sum()`），不在中间步骤落 `f64`。
- 比率出网前统一保留 **4 位小数**：`Decimal` 域用 `round_dp(4)` 后再 `to_f64()`（如 `calc_budget_usage_ratio`），`f64` 域用 `(v * 10_000.0).round() / 10_000.0`（如 `project_report::round_ratio_to_4dp`）。否则 `1/3` 会把 `0.3333333333333333` 的浮点长尾带进响应体，前端表格与导出都得再截一次。
- `Decimal` 仅用于进程内与 DB/API 边界；不写进日志、不拼进业务编号字符串（业务派生串豁免）。
- 既有豁免需在 struct 旁注释 `// money-type-convention: exempt <理由>`；新增代码不得再引入豁免型 f64 金额字段。

## 4. 审计与验收

- 当前隐患清单为 2026-12-26 复核台账（运行期解码路径，按 erp / rd / pdm / scm / finance 分批），离线 `query!` 缓存与单测段拦不住运行期解码，改完必须补跑对应 `*_db_tests` 连库用例。
- 静态审计脚本已落地：`scripts/money-type-audit.py`（类比 `scripts/date-type-audit.py`，纯静态、不连库、8 秒级）。五条判据：**M1** 实体层金额字段 `f64/f32`；**M2** SQL 内金额列 `::float8/::float4/::real`（含 `sum(...)::float8`）；**M3** 聚合路径 `get::<f64>("sum_/avg_/金额词")` 绕过实体解码；**M4** 出参边界 `<金额字段>.to_f64()`；**M5** 前端 `apps/web` 对 `*_rate` 字段再 `* 100`（§2 刻度表）。
  - 判定按「下划线分词后整词命中」：`tax_rate` 含 `tax` 但带比率词 `rate`，不判金额；`total_amount` 判金额。字段级豁免写 `// money-type-convention: exempt <理由>`（沿用 §3.4）。
  - 口径是**棘轮**：存量登记在 `scripts/money-type-baseline.json`，`--check`（默认）判两类增量——① 基线外**新 key**；② 已登记 key 的**出现次数**超出基线（只比 key 集合会漏掉「在已登记文件里对已登记列再加一处 `::float8`」）。收口一批后用 `--write-baseline` 下调。
  - key 刻意不带行号（`M2|<标识符>@<文件>`）：带行号会让上方任何编辑都把下面判成新增，棘轮立刻失效；代价是「同文件同类新增」只能靠次数上限拦，这正是上面②存在的原因。
  - 基线 JSON 口径固定：`total`、`by_rule` 按**去重 key** 计（`sum(by_rule) == total`），`occurrences`、`occurrences_by_rule` 记原始出现次数，两套不混写；`by_rule` 保留 `M3: 0` 便于按规则对读。
  - `--selftest` 自证四态：命中且比率不误报 / 豁免注释生效 / M2–M5 各命中一处 / 棘轮对「新增 key」与「次数增长」分别判红（用生产同一套 `gate()` 判定，不是拿结果自证结果）；`--json` 出报告，`--service` 单服务。
  - 已纳入 CI：`.github/workflows/ci.yml` 的静态检查组（step `id: money_type`），并在 `ci-fast` 汇总里按「该跑却 skipped」判红。
- 取值分布型判据（`_rate` 实际取值超出 `[0, 100]`、`_ratio` 超出 `[0, 1]`）**静态扫不出来**，仍须运行期采样：`clamp` 会掩盖刻度错配，只能靠真实读数的分布发现。这类检查留在 §4 首条的运行期复核里，不塞进静态门禁（否则只能靠猜字面量）。
- 验收口径：新增提交不得引入实体层 f64 金额字段、不得给金额列新建浮点类型；存量债按批次归零。

## 5. 当前基线（2026-12-26 首次复核）

| 层 | 基线 | 状态 |
|---|---|---|
| DB 金额列 | hardening 迁移 111 列 / 62 表改为 `numeric(18,4)` | 迁移已落地 |
| Rust 模型 | 复核确认 34 处运行期解码路径类型滞后于迁移（finance 24，其余 erp / rd / pdm / scm） | 按文件分批迁移中 |
| 既有先例 | `svc/pm` 的 `Budget` / `BudgetItem` 实体 + Request 全链 `Decimal`；finance 事件入站金额已全链 `Decimal` | 作为新代码参照 |
| 比率列已收口 | `mes.capacities.utilization_rate`（`numeric(5,2)`）→ `Decimal`，`calc_utilization` 在 `Decimal` 域算、`round_dp(2)` 对齐列精度，`analytics` 热力图与均值同口径 | 2026-12-30 落地 |
| 静态审计门禁 | `scripts/money-type-audit.py` + `scripts/money-type-baseline.json`：基线 182 条 key（M1 64 / M2 100 / M4 12 / M5 6，M3 已归零），另记 281 次原始出现（M1 64 / M2 191 / M4 20 / M5 6）作次数上限；只降不升 | 2026-12-31 落地，2027-01-02 收 scm 订单体检、请购体检、价格异常三处，2027-01-03 收 scm 供应商物料（`supplier_products.unit_price`） |
| 序列化契约 | `Decimal` 默认序列化为 JSON 字符串（未开 `serde-float`）；utoipa `decimal` ⇒ schema `String`；前端金额类型写 `number \| string` | 后端无需改动；前端需配套 `parseMoney()` 解析 |
