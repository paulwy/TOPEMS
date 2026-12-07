# workflow / notification 路径不一致清单（全仓 229 条反向 miss 的最大两块）

> 数据：`python3 scripts/rebuild-to-bind-pool.py --tag v76 --reverse-audit` → `artifacts/audit/orphan-review/v76-reverse-audit.csv`。
> 口径：一条前端调用只要任一变体（含 baseURL 补全后的完整路径）在后端键集里存在就算已绑定；判据用全仓联合；同一次调用的「相对路径 / 补全路径」两种 raw 按（文件、方法、尾两段）合并判定。

## 一、总量

全仓反向 miss **229 条**（前端调了、后端全仓找不到）。前两块占 128：

| 域 | 条数 | 前端 base | 后端承载 | 性质 |
| --- | --- | --- | --- | --- |
| notification | 65 | `/api/communication/notification` | `svc/communication`（只做了 push-config / notifications） | 全部「真缺」 |
| workflow | 63 | `/api/core/flow` | `svc/unified-core` 的 flow 模块 | 58 真缺 + 5 变量模板 |

其余分布：`hrm` 28、`scm` 12、`master-data` 9、`rd` 9、`lims` 6、`ai` 5、`automation` 5、`unified-core` 4、`file` 4、`qms` 2、`crm` 2、`plugin` 2。

> 此前一版报 547 条是脚本缺陷：同一次调用在 refs 里以「相对路径」和「baseURL 补全后的完整路径」两种 raw 登记，被当成两条独立调用，各自判定，于是每条调用都多出一条假 miss。按（文件、方法、尾两段）合并后是 229，这才是可信数。

## 一·补、notification 还有一层更基础的错：前端多带一段

`apiClient.notification` 的 baseURL 已经是 `/api/communication/notification`（`apps/web/src/config/runtime.ts:79`），而 `apps/web/src/api/notification/*.ts` 里大量调用又写了 `/notification/xxx`，拼出来是 `/api/communication/notification/notification/xxx`——**双段，必 404**。共 100 处，分布在 `channel.ts`、`delivery.ts`、`digest.ts`、`group.ts`、`preference.ts`、`subscription.ts`、`webhook.ts`。

其中 `channels`、`preferences`、`subscriptions`、`notification-templates`、`push-config` 后端早就实现了（`svc/communication/src/main.rs`），只是前端路径写错，**改前端就能立刻恢复**。这也是反向核对差点漏掉它的原因：归一化会连续剥服务段，`notification/notification/preferences` 剥两次后正好等于后端的 `preferences`，被判成「已绑定」。

## 二、notification（65 条，全是真缺）

前端 `apps/web/src/api/notification/**` 按文件拆：

| 文件 | 条数 | 缺的能力 |
| --- | --- | --- |
| `group.ts` | 19 | `groups` 的增删改查、`groups/{id}/members`（增删改）、`groups/{id}/topics`、`groups/{id}/broadcast`、`topics/{id}` 订阅 |
| `digest.ts` | 15 | `digests` 增删改查、`digests/{id}/history`、`digests/{id}/send`、`digests/summary` |
| `webhook.ts` | 11 | `webhooks` 增删改查、`webhooks/{id}/test`、`webhooks/{id}/deliveries` |
| `channel.ts` | 6 | `providers` 增删改查 |
| `pushConfig.ts` | 6 | 订阅的增删查（`push-config` 本体存在，`/subscriptions` 这组不存在） |
| `template.ts` | 5 | `templates/{id}/test`、`/clone`、`/versions`、`/variables`、`/status` |
| `batch.ts` / `index.ts` | 3 | 批量操作与聚合入口 |

后端实证：`grep '"/notification/groups"|"/notification/topics"' svc/communication` 无结果；而 `/notification/push-config`（`svc/communication/src/main.rs:58`）、`/notification/notifications`（`main.rs:54`）是有的。**通知中心前端是一半接上、一半没有后端**，用户点「新建分组」「发摘要」就会 404。

## 三、workflow（63 条）

| 文件 | 条数 | 情况 |
| --- | --- | --- |
| `form.ts` | 26 | `flow/form-definitions/*`：类别、导入、activate/deactivate、copy、publish、validate、versions、export、preview。后端 `svc/unified-core` 零定义，属 **B 真缺** |
| `task.ts` | 9 | 任务动作里后端没有的几条（转办、批量、统计类） |
| `instance.ts` | 8 | 实例操作缺项 |
| `monitor.ts` | 4 | 4 条真缺；此前报的「`/analysis/*` 少 `monitor` 段」是误判——`monitor.ts` 本身写的就是 `/monitor/analysis/...`，路径是对的 |
| `utils.ts` | 5 | `${endpoint}/${id}` 变量模板，判不了，属扫描盲区（不是缺口） |
| `category.ts` / `delegate.ts` / `definition.ts` / `rule.ts` / `index.ts` | 11 | `categories/{id}`、`delegates/{id}` 等单条 CRUD |

## 四、建议顺序

1. **notification 先定「建或下线」**：65 条全真缺、用户可感知。产品要么补后端（分组/摘要/Webhook/渠道四块），要么把对应前端页面入口去掉。这是唯一一处「点一下就报错」的区域。
2. **workflow `form-definitions`**（26 条）：表单设计器是核心功能，`form.ts` 也有页面引用；需要 flow 模块负责人确认这套 API 是否计划实现，否则前端表单页是空壳。
3. 其余 101 条（hrm 28、scm 12、master-data 9、rd 9 …）逐域排，量已不大。

## 五、复现

```bash
python3 scripts/rebuild-to-bind-pool.py --tag v76 --reverse-audit
python3 - <<'PY'
import csv
rows=[r for r in csv.DictReader(open('artifacts/audit/orphan-review/v76-reverse-audit.csv'))]
for r in rows:
    if r['svc'] in ('workflow','notification'): print(r['method'], r['path'], r['file'])
PY
```
