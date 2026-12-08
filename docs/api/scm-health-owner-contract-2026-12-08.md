# SCM 健康看板：责任人字段契约（2026-12-08）

## 问题

`/api/scm/purchase-orders/health-actions/*` 这一族的聚合接口，以前把「没有责任人」当成一个值来处理：库里写空串，聚合 SQL 用 `COALESCE(owner,'unassigned')` 补一个英文哨兵，前端再把 `unassigned` 渲染到界面上。7 个接口暴露这个哨兵：`owners`、`sla`、`commitment`、`followups/escalations`、`followups`、`playbooks`、`recurrence`。

把「缺失」塞进值里有三个后果：界面出现英文 `unassigned`；消费方无法区分「没填」和「有人叫 unassigned」；下半年想改文案必须动后端。

## 现行契约

- `owner`（或 `ownerName`）：**可为 null**。没有责任人就是 null，不再出现 `unassigned` 字符串。
- `ownerKey`：**必有值**，是聚合/排序/去重的桶键。有责任人时等于责任人名字，没有时是 `unassigned`。前端分组、React key 一律用它，不要用 `owner`。
- 归一规则同时覆盖三种「没有」：空串、纯空格、历史数据里直接写进业务表的字面量 `unassigned`（大小写不敏感）。实现集中在 `po_health_owner_closure::owner_name_of()`，SQL 侧用 `NULLIF(NULLIF(owner_name,''),'unassigned')`。
- 展示层：`apps/web/src/components/scm/poHealthOwner.ts` 的 `ownerLabel()` 把 null / `unassigned` 都翻成译名（zh 未指派 / en Unassigned），词条 `scm.po_health_owner.unassigned_label`。
- 派生待办：承诺兑现看板与复发雷达派生整改待办时，无责任人桶不再写入 `owner_name='unassigned'`，直接跳过——与「没指派就不催办」一致。

## 业务枚举

同一批改动把散在各处的业务码值收进了 `packages/shared-types/src/business-enums.ts`：`INVOICE_TYPE_CODES`（tax / vat_general / vat_special）与 `SCM_OWNER_UNASSIGNED`，前端 schema、页面和渲染函数都从这里取，i18n key 也挂在同一处，避免后端码值和前端词条各写一遍。

## 门禁

- 硬编码中文扫描的 allowlist 不再只是手工台账：`scripts/i18n/scan-hardcoded-precise.cjs --strict` 会把「一条都没命中」的名单条目判为僵尸条目并失败，删掉对应中文就必须同步删名单。
- `check-nullable-mapping`、`regen-derived --with-openapi`、`check-destructive-sql`、`check-openapi-coverage`、`check-i18n` 全部在主干通过（2026-12-08）。

## 消费方

仓库内消费方只有 `apps/web` 与 `packages/shared-types` 生成的 openapi 类型，已同步。仓库外的脚本或报表如果直接读这几个接口的 `owner` 字段，需要按「null = 未指派」处理；`ownerKey` 是新增字段，不读也不影响既有逻辑。
