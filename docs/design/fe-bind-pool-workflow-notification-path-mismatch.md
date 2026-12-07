# workflow / notification 路径不一致清单（反向 miss 基线 164 条；notification 已收口）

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


## 二·补、notification 已收口（2026-12-08）

用户拍板「通知中心走建」后，65 条按四块补齐并全部合入 main：

| PR | 内容 | 端点 | 新增表 |
|---|---|---|---|
| #567 | 分组 / 话题 | 19 | `core_notification_groups`、`_group_members`、`_topics`、`_topic_subscriptions` |
| #570 | 摘要 / 定时发送 | 16 | `core_notification_digests`、`_digest_history`、`core_notification_scheduled` |
| #574 | Webhook（含真实外呼 + HMAC 签名测试） | 11 | `core_notification_webhooks`、`_webhook_events`、`_webhook_deliveries` |
| #576 | 渠道服务商 providers / provider-types | 6 | `core_notification_providers` |
| #577 | 模板 test / versions / clone / variables / status | 5 | `core_notification_template_versions`（并给模板表加 status/variables） |
| #578 | 推送偏好 / 免打扰 / 渠道开关 | 6 | 复用 `core_notification_preferences`、`communication.notification_channels` |
| #579 | 批量模板群发 / 批量进度 / 健康检查 | 3 | `core_notification_bulk_tasks` |

反向核对从 **229 降到 164**，notification 项已归零（`v77-reverse-audit.csv` 无 notification 条目）。剩余 164 分布：workflow 63、hrm 28、scm 12、master-data 9、rd 9、lims 6、ai 5、automation 5、file 4、unified-core 4 等。

补充两条落地时发现的契约事实，后续别再踩：

- `core_users` 表在库里不存在，租户用户表是 `core_tenant_users`（`user_id` + `tenant_id`）；摘要发送按租户取人要用它。
- `communication.core_notification_preferences.global_mute` 是 **jsonb** 而不是 boolean，且该表没有 `created_at` 列，写 UPSERT 时按 JSON 绑定、只写 `updated_at`。
- `broadcast-with-template` 目前只接受 `target_user_ids`；按角色/部门定向需要组织架构表稳定契约，暂返回 400 而不是误发全租户。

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

## 三、workflow 域收口与反向核对口径修正（2026-12-08）

### 3.1 workflow 域剩余全部补齐（5 个实现 PR）

| PR | 内容 | 端点数 |
| --- | --- | --- |
| #581 | form-definitions（表单定义 + 版本 + 发布/复制/回滚/校验/导入导出） | 19 |
| #583 | form-instances（实例 CRUD + 数据读写 + 草稿/提交 + 历史） | 14 |
| #584 | tasks 扩展动作（加签/会签/转派/转交/撤回/退回/跳转/任务表单） | 9 |
| #586 | instances 扩展（激活/终止/变量/任务/轨迹/日志/流程图）+ monitor 4 条复用 | 12 |
| #588 | definition compare/copy/export + runtime health/performance/reset + rules test | 7 |

设计取舍（已写进各 PR 描述）：加签/会签/退回/跳转只生成同实例的任务行，不伪造流程引擎的节点流转；轨迹与日志由 `core_workflow_instances` + `core_workflow_tasks` 派生，响应体显式标注数据来源，不新造审计表；`withdraw` 复用 `rejected` 状态并在备注里记「撤回 by uid」；`performance` 全部实时聚合，`reset` 因此只返回新的统计基准时间。

### 3.2 反向核对口径的三类假 miss（这次修到脚本里）

1. **链式路由未解析**：`axum` 允许 `.route("/x/{id}", put(h1).delete(h2))`，`ROUTE_RE` 只抓首个方法包装，PUT/DELETE 成对注册被记成「全仓零定义」。修法：新增 `ROUTE_TAG_RE`，在 route 表达式内补齐链上其余方法；`seen` 键从 `(svc, path)` 改为 `(svc, path, method)`，让同一路径的多方法共存。
2. **变量名被当成路径**：`apiClient.workflow.get(endpoint, …)` 与 `${endpoint}/${id}` 是工厂函数内部实现，没有静态段。原逻辑一是把形参名拼成 `/api/core/flow/endpoint`，二是归一成 `{}/{}`。修法：`add()` 丢弃非 `/`、非 `${` 开头的 path；常量还原后仍以 `${` 开头的整段变量模板也丢弃；`base` 补全只对 `/` 开头的真实相对路径生效。
3. **归一化剥段两侧不等**：`normalize()` 会把长路径剥到只剩固定段数，前端 `/categories/${id}` → `categories/{}`，后端 `/api/core/flow/categories/{id}` → `flow/categories/{}`，字面不相等。修法：命中判定改为「后缀整段匹配」（`key == path` 或 `path.endswith("/" + key)`），既消除假 miss，又不会因为同尾两段跨模块而误判命中。

### 3.3 修正后的真实基线

- 修正前（v80）：112 条，其中 workflow 13 条**全部**是假条目（链式路由 8 条 + 变量模板 5 条）。
- 修正后（v82）：**66 条真实缺口，workflow 归零**。
- 分布：hrm 18、scm 12、master-data 9、`-`（无归属）5、ai 5、automation 5、erp 2、mes 2、plugin 2、unified-core 2、crm 1、file 1、iam 1、pdm 1。

结论：之前「164 → 131 → 112」的下降里混着假条目，口径修正后当前真实缺口是 66；后续按域推进时以 v82 为基线，不再拿包含假条目的数字对外。

下一批：**hrm 18 条**。

### 3.4 第二轮口径修正：模板拼接与三目（66 → 14）

修完前三类后基线落到 66，hrm 18 条核对下来全是「列表 + 查询串」的模板拼接，又补了三类：

1. **尾部拼查询串**：`` `\`/attendance${queryString}\`` ``、`` `${suffix}` ``、`` `${qs}` `` 归一成 `attendance{}`，与后端 `/attendance` 对不上。修法：逐个解析 `${name}` —— 常量表命中就还原，变量名含 query/qs/search/param/suffix 或就是 `q`/`s` 时直接删除。
2. **三目模板**：`` `${stage}${s ? \`?${s}\` : ''}` ``，`${` 后不闭合被正则截成残片 `${s`。修法：`${...?....}` 从首个 `${` 起剥到行尾，再补一条剥离截断的 `${name`。
3. **注释/正则字面量**：`client.ts` 里 `/notifications/...` 是匹配模式字符串，不是调用。这类目前仍会进清单（1 条），属已知噪声。

第二轮后基线：**14 条**。逐条核实判读：

| 判定 | 条目 |
| --- | --- |
| 真实缺口（11） | `POST feature-flags/check`；`GET/POST mf/registry`；`GET/POST/PUT automation/designer/canvas`（后端只有带 `{rule_id}` 版本）；`GET automation/rules/by-code`；`GET file/attachments`（unified-core 与 file 同源）；`GET mdm/approvals/history`（后端只有带 id 版本）；`POST reports/{}/refresh` |
| 假条目（3） | `plugin-health/{}/api/plugins/health`、`.../info`（前缀是变量，实际命中 ai 的 `/api/plugins/health`、`/api/plugins/info`）；`notifications/...`（注释里的匹配正则） |

下一批：**这 11 条真实缺口**（automation 4、file 2、mf 2、feature-flags 1、mdm 1、reports 1）。

## 四、反向核对归零（v91）

三批实现（#597 `feature-flags/check` + mdm 全量审批历史、#600 file 附件层、#605 注册表与报表、#608 网关别名）之后，
反向核对从 14 条降到 7 条；剩余 7 条逐条核实全部是**统计口径假 miss**，不是真实缺口。第三轮脚本修缮把三类成因修掉，基线归零。

| 成因 | 条目 | 修法 |
|---|---|---|
| 注释里的省略号占位 | `notifications/...`（`client.ts` 匹配正则的注释示例） | `add()` 遇到含 `...` 的路径直接丢弃——省略号不是合法路径段 |
| 前端尾段是函数调用被截断 | `automation/designer/canvas` GET/POST/PUT、`automation/rules/by-code` | 命中判定额外接受 `key + "/{}"`，只放行「恰好一段占位」，不放行 `/key/{}/validate`（那类前端另有条目）；后端确有 `{rule_id}`/`{code}` 路由 |
| 网关直挂路由不在后端池 | `plugin-health/{}/api/plugins/{info,health}` | `extract_router_routes` 不再无条件跳过 `svc/server`，只收 `registry.rs`；并用宽松正则补扫内联闭包 handler（`get(\|Path(code)\| ...)` 不满足 `ROUTE_RE` 的函数名组） |

修正后 `--reverse-audit` = **0 条**（v91）；正向主池 to_bind 697，与此前同一量级，未因放宽命中判定而缩水
（放宽只作用于 `reverse_audit` 内部的 `_hit`，不改主池口径）。

一处实现顺序教训：补扫分支若插在 `text` 读取之前，会复用上一个文件的 `text` 变量、静默扫错文件（v90 仍报 2 条即此因），
必须放在读取之后。

## 五、`PUT /notification/preferences`（主池 P0 单点判读）

主池 v91 里 P0 只剩这一条（写端点、前端标 `weak`）。逐项取证后结论是**统计标签问题，不是缺口**：

| 环节 | 事实 | 位置 |
|---|---|---|
| 后端实现 | `update_preferences`，`PUT /notification/preferences`，读写 `core_notification_preferences`，读失败失败关闭不覆盖用户设置 | `svc/communication/src/notification.rs:4301` |
| 请求体 | `PreferencesUpdate { categories, quiet_hours, default_channels, language, timezone }`，全部 `Option` | `svc/communication/src/models.rs:103` |
| 前端调用 | `preferenceApi.updatePreferences` → `apiClient.notification.put('preferences', data)` | `apps/web/src/api/notification/preference.ts:87` |
| 实际 URL | notification 子客户端 baseURL = `/api/communication/notification`，axios `combineURLs` 拼成 `/api/communication/notification/preferences` | `apps/web/src/config/runtime.ts:79` |
| 字段对齐 | `UpdatePreferenceRequest` 与 `PreferencesUpdate` 字段与可选性一一对应 | `preference.ts:67` vs `models.rs:103` |

`weak` 的成因：脚本 `add()` 丢弃「无前导 `/`」的路径，而 `preference.ts` 里 20 处偏好调用全用相对写法
（`'preferences'`、`'preferences/categories/${category}'` 等），只能靠文件头注释里的字符串计入，因此标 `weak`。

**不打算在 `add()` 阶段盲拼 baseURL**：历史上 `apiClient.workflow.get(endpoint, ...)` 的形参名就被拼成
`/api/core/flow/endpoint` 假端点。要提升为强绑定，只能在「后端池已知」之后再拼接匹配，且要能区分形参名与
真实相对路径——这属于下一轮的口径优化，本轮不动，避免重新引入假端点。

## 六、相对路径补登记（v92）：to_bind 697 → 620

**问题**：`apiClient.<svc>.<verb>('preferences', data)` 这类不带前导 `/` 的调用，axios 会用子客户端
baseURL（`/api/communication/notification`）拼接，静态扫描阶段 `add()` 直接丢弃。后果不只是标签不准：
`to_bind` 候选会把「前端在用、只是写法不同」的端点算成 `fe=none`，**若按 fe=none 下线就会删掉在用的端点**
（`preference.ts` 20 处偏好调用全属此类，`global-mute`/`quiet-hours`/`reset` 全被误列）。

**修法**：新增 `augment_refs_with_rel(refs, routes)`，在**后端池构建之后**做拼接补登记：

- 用 `_fe_service_base()` 的真实 baseURL（不是 `svc` 目录名，避免拼成 `/api/communication/preferences`）
- **只有拼出来的归一化路径确实在池中存在才登记** —— 这是不做 `add()` 阶段盲拼的理由：
  形参名 `apiClient.workflow.get(endpoint)` 拼出的 `/api/core/flow/endpoint` 不存在，自然被过滤
- 沿用同一套 `${...}` 与三目模板剥离规则

**效果**（v92）：

| 指标 | v91 | v92 |
|---|---|---|
| 相对路径补登记 | — | 187 |
| to_bind 候选 | 697 | 620 |
| P0 / P1 / P2 | 1 / 140 / 98→ | 0 / 98 / 9 |
| communication P1 | 38 | 2 |

communication 只剩两条真无前端调用：`POST /notification/notifications/{id}/unarchive`、
`POST /im/locations/message`。反向核对不受影响（仍 0，`augment` 只接主池）。

## 七、模板函数调用与泛型写法（v95）：to_bind 620 → 606

v92 之后仍有前端调用统计不到，原因不在 URL 上，而在**调用表达式语法**上：

1. `` apiClient.automation.put(`/designer/canvas/${encodeURIComponent(ruleId)}`, data) ``：模板里含 `)`，
   而路径正则 `[^`'\"),>\s]+` 排除 `)`，在 `encodeURIComponent(ruleId` 处截断，只剩 `/designer/canvas`，
   `/validate`、`/sync-to-rule` 这些尾段全丢。
   修法：扫描前把 `${f(args)}` 压成 `${args}` —— 归一化后都是 `{}`，结果等价但不再截断。
2. `` apiClient.automation.post<{ valid: boolean; errors: Array<{ severity: 'error' | 'warning' }> }>(...) ``：
   泛型参数里含单引号，而「verb 与 `(` 之间」的间隙正则 `[^`'\"(]*` 排除单引号，整条调用匹配不上。
   修法：间隙只排除 `` ` ``、`"`、`(`（字符串实参照样拒绝，因为 `'a'` 后面跟的是 `)` 不是 `(`）。

**效果**：v92 620 → v93 607（模板压平）→ v95 606（泛型），P1 98 → 92，
前端调用路径 6817 → 6856（多识别 39 条被截断/漏掉的调用）；
automation 设计器 `PUT canvas`、`validate`、`sync-to-rule` 三组调用全部由 `fe=none` 变已绑定
（`sync-from-rule` 本就对不上后端，后端无该路由，保持为缺口候选）。

**失败的尝试（已回退）**：把间隙放宽为 `[^(`]{0,120}?` 强行跨过 `(`，非贪婪跨调用导致丢 8 条调用、
to_bind 反而回升到 612，已还原。反核对仍 0。
