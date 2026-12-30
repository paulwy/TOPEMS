# pm.projects 状态词表外的历史残留：归一登记表与脚本（2026-12-29）

## 结论先说

`pm.projects` 的词表外残留值（开发库/演示库里的 `in_progress`、`planning`）**不再通过修改迁移解决**，改为：

- 登记表 `database/status-legacy-normalization.json`：写清表、列、目标词表、允许的旧值映射；
- 脚本 `scripts/db/normalize-legacy-status.py`：按登记表幂等归一，可 `--dry-run` 预演，遇未登记值直接失败，DSN 命中 `*_prod` 拒绝执行。

已合入的 `20261228230453_pm_projects_status_vocabulary.sql` 保持原字节不动。

## 为什么不能改那条迁移

`20261228230453` 由 #2421 合入，内置三条映射（`inactive→paused`、`archived→cancelled`、`pending→pending_approval`），其余词表外值 `RAISE EXCEPTION` 停链。

它**已经在生产应用**：

| 项 | 值 |
|---|---|
| 库 | `topems_prod` |
| `installed_on` | 2026-12-29 01:57:45 +08 |
| `success` | `t` |
| `_sqlx_migrations.checksum`（hex） | `870d2d814d34fcaf…` = **origin/main 现有字节**的 sha384 |

于是「就地把它扩容成五条映射」的路子走不通：改完文件 sha384 变成 `ae40a4c8…`，下一次生产 `migrate` 会以 `VersionMismatch` 直接失败——等于用一条状态归一顺手把发布卡死。`database/migration-exemptions.json` 的「未应用迁移受控修正」豁免在这里也不适用：豁免登记的是「从未应用成功」的迁移，这条已经应用了。

同理也不能把归一塞进「后续新迁移」：sqlx 严格按版本号顺序执行，带上 `in_progress`/`planning` 的库会先卡在 `20261228230453` 的 fail-closed 上，后面的迁移永远轮不到。

## 归一映射的取舍

| 旧值 | 归一为 | 理由 |
|---|---|---|
| `inactive` | `paused` | 与迁移内置映射一致 |
| `archived` | `cancelled` | 与迁移内置映射一致；不改成 `completed`，`completed` 只应由真实完成流转（`Active→Completed`）产生，用 `progress`/`end_date` 猜完成度比显式映射更隐晦 |
| `pending` | `pending_approval` | 与迁移内置映射一致 |
| `in_progress` | `active` | 词表里唯一的进行态 |
| `planning` | `draft` | 已立项未开工，词表里未开工起点只有 `draft`（状态机 `Draft→PendingApproval` 允许） |

目标词表与 `ProjectStatus::DB_VALUES` 完全一致：`draft`、`pending_approval`、`active`、`paused`、`completed`、`cancelled`、`rejected`。

## 用法

```bash
# 预演（只打印将改动的行数，不写库）
python3 scripts/db/normalize-legacy-status.py --dsn postgresql:///topems --dry-run

# 执行
python3 scripts/db/normalize-legacy-status.py --dsn postgresql:///topems

# 只处理某一条登记（登记表里 entries[].id）
python3 scripts/db/normalize-legacy-status.py --dsn postgresql:///topems --only pm-projects-legacy-status
```

行为约定：

- **幂等**：只改 `map` 里列出的旧值，重复执行是空操作；
- **fail-closed**：出现既不在 `allowed` 也不在 `map` 里的值，报错退出且不改动该表——不猜语义；
- **可预演**：`--dry-run` 不写库；
- **拒绝生产**：DSN 命中 `*_prod` 退出码 3，归一是非生产库的临时清理动作，不替代生产变更流程；
- 表上有 `updated_at` 时随归一一并刷新（可在登记项里用 `touch_updated_at: false` 关掉）。

新增表只需按同样结构往登记表追加条目，不必再写脚本。

## 本地实测（2026-12-29）

探针库 `topems_norm_probe`（只有 `pm.projects(id,status,updated_at)`）：

- 插入 `in_progress`/`planning`/`draft`/`weird_x` → 脚本 `FAIL`（未登记词表外值 `weird_x=1`），四行数据一行未动；
- 删掉 `weird_x` 后执行 → `in_progress→active` 1 行、`planning→draft` 1 行，落库 `active|1`、`draft|2`；
- 二次执行 → `已一致`，0 行；
- `--dsn postgres://…/topems_prod` → 拒绝，退出码 3。

开发库 `topems`：

- 归一前 `in_progress|2`、`planning|1`；
- 执行后 `active|2`、`draft|1`，`status not in (七值词表)` 计数为 `0`——后续再跑迁移不会再撞 `20261228230453` 的 fail-closed。

生产 `topems_prod` 无需归一：`pm.projects` 只有 `draft|325`，本来就在词表内。

## 相关记录

- 首笔迁移 PR：#2421（`20261228230453` 三映射 + catalog/registry/基线）
- 词表候选清单：`docs/database/status-vocabulary-candidates.md`
- 状态约束快照：`docs/database/status-check-catalog.json`
