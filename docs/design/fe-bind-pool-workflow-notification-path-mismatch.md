# workflow / notification 路径不一致清单（547 条反向 miss 里最大的两块）

> 数据：`python3 scripts/rebuild-to-bind-pool.py --tag v76 --reverse-audit` → `artifacts/audit/orphan-review/v76-reverse-audit.csv`。
> 口径：一条前端调用只要任一变体（含 baseURL 补全后的全路径）在后端键集里存在就算已绑定；判据用全仓联合，避免服务名与前端目录名不一致造成的假 miss。

## 一、总量与分布

全仓反向 miss **547 条**（前端调了、后端全仓没有）。前两块占 371：

| 域 | 条数 | 前端 base | 后端承载 |
| --- | --- | --- | --- |
| workflow | 234 | `/api/core/flow` | `svc/unified-core/src/routes/flow.rs` + `modules/flow/**` |
| notification | 137 | `/api/communication/notification` | `svc/communication/src/notification.rs`（部分实现） |

workflow 按文件：`form.ts` 50、`task.ts` 49、`monitor.ts` 36、`instance.ts` 21、`definition.ts` 16、`variable.ts` 11、`delegate.ts` 9、`approval.ts` 8、`utils.ts` 8、`rule.ts` 8、`category.ts` 6、`index.ts` 4、`history.ts` 3、`setting.ts` 3、`template.ts` 2。

notification 按文件：`group.ts` 38、`digest.ts` 32、`webhook.ts` 22、`channel.ts` 14、`pushConfig.ts` 12、`template.ts` 10、`batch.ts` 4、`mail.ts` 3、`index.ts` 2。

两个目录都被真实页面引用（`WorkflowApprovalsPage`、`MobileApprovalPage`、`HybridDashboard`、通知中心的模板/渠道页），不是死代码。

## 二、两类问题要分开处理

**A 类：路径少一段/多一段（改路径就能通）**

抽查 workflow 的 `/analysis/*`：前端拼出 `/api/core/flow/analysis/departments`，后端实际注册在 `/monitor/analysis/departments`（`svc/unified-core/src/routes/flow.rs:308`，handler 在 `modules/flow/monitor.rs:928`）。前端少了 `monitor` 这一段，线上必 404。这一族（`monitor.ts` 36 条为主）属改前端路径即可。

**B 类：后端根本没有这组能力（要补实现或下线前端页）**

- workflow：`/approval-tasks/*`（list / approve / claim / delegate / reassign …）全仓零定义。后端 flow 用的是 `approvals`、`tasks` 另一套表结构与路径，前端 `approval.ts`（8 条）与 `task.ts`（49 条）打的这套接口不存在。
- notification：`groups`、`topics`、`providers`、`digest`、`webhook` 在 `svc/communication` 零定义（`grep '"/notification/groups"|"/notification/topics"' svc/communication` 无结果）；但 `push-config`、`notifications` 是有的（`svc/communication/src/main.rs:58`、`54`）。也就是说通知中心前端是「一半接上了、一半没有后端」。

## 三、建议顺序

1. **notification 优先**（137 条，后端最薄）：先确认 `groups/topics/providers` 是「要建」还是「要从页面下线」。这是纯 404，页面点了就报错，用户可感知。
2. **workflow 的 A 类**（monitor 段为主，约 36 条）：前端补 `monitor` 前缀，改动集中在一两个文件，风险低。
3. **workflow 的 B 类**（`approval-tasks` / `task` 共 57 条）：需要和 flow 模块负责人定「后端补别名」还是「前端改用 approvals/tasks 族」。不能只改前端路径，因为语义也不同（claim/delegate/reassign 在后端没有对应动作）。
4. 剩余 176 条（hrm 35、scm 24、automation 18、im 14、master-data/ai 各 10、lims/rd 各 9 等）逐域排。

## 四、复现

```bash
python3 scripts/rebuild-to-bind-pool.py --tag v76 --reverse-audit
# 按域取
python3 - <<'PY'
import csv
rows=[r for r in csv.DictReader(open('artifacts/audit/orphan-review/v76-reverse-audit.csv'))]
for r in rows:
    if r['svc'] in ('workflow','notification'): print(r['method'], r['path'], r['file'])
PY
```
