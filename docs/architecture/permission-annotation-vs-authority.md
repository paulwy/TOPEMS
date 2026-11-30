# OpenAPI 注解里的权限码 ≠ 鉴权码

> A4 闭环说明（2026-11-30）。结论先行：**注解是文档，鉴权只认 `require_permission` / `check_permission` / `has_permission` 的实参**。

## 1. 为什么要专门写这一页

审计脚本 `scripts/audit_permission_consistency.py` 会把三类东西放进同一个对账里：

| 落点                                   | 作用                                     | 写错的后果                     |
| -------------------------------------- | ---------------------------------------- | ------------------------------ |
| `core_permissions.code`（DB）          | 运行时权威，RBAC 判定读它                | 一切以它为准                   |
| `require_permission("...")`（BE 强制点） | 真拦请求                                 | 非超管恒 403（静默失效，最高危） |
| utoipa `security(("BearerAuth" = [...]))` / `permissions(...)` | **只进 OpenAPI 文档**，给前端和联调用 | 文档误导，但请求不会被它拦      |

第三类历史上积累了 **462 条**与库不一致的码。它们不影响线上鉴权，所以审计里一直标"文档漂移，不阻断"——但"不阻断"不等于可以一直长。

## 2. 为什么不批量改掉

462 条的构成（`scripts/ci/openapi-annotation-baseline.json` 的 `by_reason`）：

| 原因                                   | 条数 | 例子                                            | 能机械改吗 |
| -------------------------------------- | ---: | ----------------------------------------------- | ---------- |
| `resource_mismatch`                    |  322 | `analytics:acl:admin`，库里只有 `analytics:admin` | 不能。库里是粗码，注解想表达细粒度资源，硬映射等于编造语义 |
| `action_mismatch`                      |   75 | `crm:contact:write`，库里是 `create/update/delete/read` | 不能。`write` 到底该落 `create` 还是 `update`，只有写注解的人知道 |
| `unknown_module:unified-core`          |   38 | `unified-core:menu:read`，库里没有这个模块前缀   | 不能。应归到 `system:*` 还是 `doc:*`，需按路由判 |
| `prefix_alias`                         |   24 | `master_data:quality:read` → `master-data:quality:read` | 能，但只占 5% |
| `unknown_module:unified_core` / `flow` |    3 | 同上                                            | 同上       |

把 90% 的条目"映射"成库里的真码，产出的是一批**看起来对、语义其实错**的注解——比现在更难发现。所以选择：**登记基线，只挡新增**。

## 3. 现在的机制

```bash
# 日常：门禁只挡新增（基线内的 462 条只提示，不阻断）
python3 scripts/audit_permission_consistency.py --verify-db --gate --dsn "dbname=topems_prod"

# 收缩基线：确认某批注解已改成真码（或在库里补了码）后重新播种
python3 scripts/audit_permission_consistency.py --verify-db --dsn "dbname=topems_prod" --update-annotation-baseline
```

- 新增一个库里没有、基线里也没有的注解码 → **gate FAIL**，并直接打印该码。已用反向探针验证（临时插 `zz-probe:fake:code` → FAIL；还原后 PASS）。
- 基线里的码后来进了库（补了权限迁移）→ 自动不算漂移，基线自然收缩。
- 基线里已被删掉的码 → 报告里列 `annotations_stale_baseline`，提示可以重新播种收缩。
- `lefthook.yml` 的两条 `PERM-3WAY` / `PERM-3WAY-DB` 钩子 glob 已包含本脚本，改脚本即生效，无需另配。

## 4. 真要修的时候怎么修

按代价从低到高：

1. **前缀笔误**（24 条 `prefix_alias`）：直接改注解里的模块前缀，重跑 `--update-annotation-baseline`，基线减 24。
2. **库里该有这个码**：如果注解表达的是真实能力（比如 `ai:chat:write`），那更该做的是**补迁移 seed 权限**，而不是把注解改小——同时它也就从漂移名单里消失了。
3. **纯文档噪声**：如果某个注解纯粹是复制粘贴残留（例如整个模块没有该资源），删掉注解，别改成别的码。

## 5. 快照文件的口径

`docs/quality/permission-codes-snapshot-20261116.json`、`-20261120.json` 是历史对账快照（生成时库还是 `iam.core_permissions` 时代，DB 侧读数 12 条的错误也在那批）。**不要拿它们当权限依据**，权威永远是 `public.core_permissions`；实时对账跑上面那条命令。

保留文件是为了让 `docs/audit/2026-11/w0-baseline-freeze-20261116.md` 的引用不断链。
