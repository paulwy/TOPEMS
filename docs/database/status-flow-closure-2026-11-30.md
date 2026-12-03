# 流转边值集闭合性（2026-11-30）

对 `status-flow-design` 里有值集的 12 列，扫一遍该服务内所有 `列 = '字面量'`（上下文须提到表名），检查是否全部落在迁移边值集内。生产代码与 `tests/` 分开算——测试里的字面量只是用例数据，不能当值域证据。

- 闭合 **5 列**：生产代码里出现的每个值都在集合里，且值集不是纯测试来的，可当闸门用
- 枚举兜底 **1 列**：流转边只有测试值，但列上有同义 PG enum，值域由类型定
- 值集只来自测试 **2 列**：集合本身不可信，先别签
- 生产泄漏 **0 列**：生产代码在用集合外的值，签下去就是拒绝合法写入
- 读值越界 **1 列**：只有 `WHERE 列 = 'x'` 读到集合外的值，说明写集推得比真实值域窄，同样不能当闸门
- 有参数化写入口 **3 列**：值在运行期才定（`SET col = $1`），闭合证不了
- 只读过滤值 **10 处**：`WHERE 列 = 'x'` 是读不是写，不算泄漏

## 闭合（可进候选）

| 列 | 值集 | 依据服务 | 测试里出现集合外值 |
| --- | --- | --- | --- |
| `bi.analytics_comparison_analyses.status` | `completed`, `draft`, `failed`, `running` | `analytics` | — |
| `communication.core_notification_deliveries.status` | `failed`, `pending` | `communication` | — |
| `communication.core_notification_subscriptions.status` | `active`, `paused` | `communication` | — |
| `lims.qa_lims_pt_plans.status` | `evaluated`, `planning`, `sample_received`, `testing` | `lims` | — |
| `lims.qa_lims_rfid_tags.status` | `assigned`, `unused` | `lims` | — |

## 枚举兜底（值域由 PG enum 定，不靠流转边）

这几列的流转边全抽自 `tests/`，单看流转边不可信；但列上有同义的 PG enum 类型，写入端还做过 `::<enum>::text` 转换 —— 值域在库里有定义，比任何静态扫描权威。

| 列 | 枚举类型 | 值集 |
| --- | --- | --- |
| `bi.reports.status` | `report_status` | `draft`, `published`, `archived`, `pending`, `scheduled`, `cancelled` |

## 值集只来自测试（不可信）

流转边全部抽自 `tests/`，说明这几个值只是用例里写过的，不代表生产口径。这里没有「泄漏」可言——集合本身就没依据。

| 列 | 测试里抽到的值集 | 依据服务 | 生产代码里实际出现的值 |
| --- | --- | --- | --- |
| `mes.equipment_inspection_records.overall_status` | `abnormal`, `normal` | `mes` | — |
| `mes.quality_records.quality_status` | `fail`, `pass` | `mes` | — |

## 读值越界（写集偏窄，不能当闸门）

这些列的写入值都落在集合内，但生产代码有 `WHERE 列 = 'x'` 读到了集合外的值。读不需要通过 CHECK，所以运行时不会报错——可一旦把写集当 CHECK 签下去，界面按这些值过滤就再也查不到数据。先把读值并进值集，再谈闭合。

| 列 | 现有写集 | 读到的集合外值 |
| --- | --- | --- |
| `lims.qa_lab_instruments.status` | `calibrated`, `normal` | `calibration`<br>`maintenance`<br>`disabled`<br>`calibration`<br>`maintenance`<br>`disabled` |

## 有参数化写入口（闭合不可证）

这些列的写入是 `SET col = $1`，静态扫不到实际值。同表若有 `let x = if .. {"a"} else {"b"}` 这类分支，实际可能写入集合外的值——`bi.analytics_datasources` 的 `error` 就是这么漏的。

| 列 | 已知值集 | 参数化写入 |
| --- | --- | --- |
| `bi.analytics_datasources.status` | `active`, `running` | `svc/analytics/src/modules/bi/datasource.rs:939 SET status = <运行期值>` |
| `core.core_plugin_instances.runtime_status` | `offline`, `running`, `stopped` | `svc/plugin-registry/src/modules/plugin/handlers/runtime.rs:271 SET runtime_status = <运行期值>` |
| `lims.qa_lims_instrument_data.status` | `collected`, `pending` | `svc/lims/src/modules/instrument_data/instrument_data_crud.rs:380 SET status = <运行期值>` |

**这 2 列的实参都直接来自请求体，不是内部分支**，所以不是「再扫一遍」能定的：

- `bi.analytics_datasources`：INSERT 走 `req.status.unwrap_or("inactive")`（`datasource.rs:383`），探测更新走 `if ok {"active"} else {"error"}`；外部传什么都进库。
- `core.core_plugin_instances`：心跳 `SET runtime_status = $2` 绑 `&req.status`（`runtime.rs:271`），平台级接口、无租户上下文，同样原样落库。

动作顺序反了：这 2 列要先在代码里加**入参白名单**（枚举或 `match` 校验），再谈约束——先加约束是把一个裸奔接口的脏值变成 500。

## 复跑

```bash
python3 scripts/audit-status-flow-closure.py --write
python3 scripts/audit-status-flow-closure.py --check
```
