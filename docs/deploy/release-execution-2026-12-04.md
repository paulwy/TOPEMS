# 正式发布执行记录 — 2026-12-04 15:00（0bab1310d）

发布目标：`0bab1310d`（B3 rebase 完成后的 main HEAD）。全程走正式链路，未使用已停用的 `build-prod-mac.sh deploy`。

## 一、前置断言（build-release.sh --check）

| 断言 | 结果 |
|---|---|
| A5 磁盘水位 | 61G（门限 20G） |
| A1 工具链 | cargo 1.98.0-nightly (a335d47ff 2026-06-26)，钉版 nightly-2026-07-01 |
| A3 目标 commit | 0bab1310d，确认在 origin/main |
| A2 构建树 | /Users/xingzhai/topems-build @ 0bab1310d，工作树干净 |

## 二、出包

- 耗时 18m36s，`Finished release profile [optimized]`，最终二进制 `strip -x`。
- 包：`releases/topems-server-0bab1310d-20261204-145817.tar.gz`
- sha256：`c3c96b1cf278408c45c5ab7739694f453ab47496acc22450ea2c1689f8e2b376`
- 唯一告警：linker `__eh_frame section too large`（已知，不影响运行）。
- 旧包按 KEEP_PKGS=2 清理 1 个（3b4c5e538-20261202）。

## 三、生产迁移（发布前应用）

生产账本为 `public._sqlx_migrations`（非 `public.schema_migrations`，此前查询卡点即表名误判）。应用前 1028 行 / max `20261204170000` / failed 0。

应用 6 条（170000 为既有持仓，本次仅对齐 manifest）：

| version | 内容 | 结果 |
|---|---|---|
| 20261204180000 | pm 子域写码 43 条 | 成功 |
| 20261204181000 | pm 子域读码 14 条 | 成功 |
| 20261204190000 | tms 子域写码 7 条 | 成功 |
| 20261204191000 | pdm 子域写码 17 条 | 成功 |
| 20261204192000 | rd 子域写码 23 条 | 成功 |
| 20261204200000 | B1 分摊/预收台账建表 + 收款 applied/remaining | 成功（票据 B1-M3） |

关键处置：B1 迁移首跑被拒 —— `permission denied for table erp_collection_records`，原因是 `topems_app` 对该表无读权（预演要扫 written_off 行）。改用迁移专用连接 `MIGRATE_URL`（`topems_migrator`）从 anchor `20261204192000` 重跑，破坏性预演第 139 行 UPDATE 命中 0 行（上限 1000000），应用成功。

应用后：账本 1034 行 / max `20261204200000` / failed 0；`finance.erp_collection_allocations`、`finance.erp_customer_prepayments` 均已建，约束、RLS、GRANT 就位。

## 四、安装

`install-release.sh releases/topems-server-0bab1310d-20261204-145817.tar.gz`

1. sha256 校验通过
2. 解包，`VERSION` 读回 commit=0bab1310d
3. 备份 → `bin/topems-server.prev`（原 02:34 版）
4. 替换并 `launchctl kickstart -k gui/$uid/com.topems.server`
5. 探针：BFF=200、nginx=200、menu-gate-exit=0
6. 写入 `releases/RELEASES.md`

发布后状态：
- 新 bin sha256 `74d2b37d58bc3afa07bb6d1a13783ef35e7db71bc34801940ab22058612d4da5`，size 234199664，mtime 15:00，pid 20289
- `ops/release-ledger.jsonl` 新记录：commit `0bab1310d`、via `install-release.sh`、pkg 同名
- `/health` 返回 `healthy`（间隔 25s 复检仍 healthy）

## 五、main 冻结解除

用户锁定的三条件本次全部满足：

1. rebase 推送完成 —— `454c345fa`（+ `0bab1310d`）已在 origin/main
2. 正式链路发布成功一次 —— 本次，探针全绿
3. `RELEASES.md` 留痕 —— 已写入 `releases/RELEASES.md`

**自本条起 main 冻结解除。** 后续仍需遵守：发布只走 `build-release.sh` + `install-release.sh`；发布窗口内不并行第二条 release 构建。

## 六、本次未覆盖（遗留）

- `openapi-gate` 仍红（main 45 条缺口 / 分支 38 条），既存问题，与本次发布无关。
- `database/migration_manifest.yaml` 在 origin/main 上存有 YAML 非法行（游离文本，行 1281），本次未修，仅回填 7 条状态。
- TC 主备份仓仍不可用（备份处于 degraded，需填 `.secrets/tc.env` 的 `TC_PASS`）。
- 12-04 02:34 那版未留痕二进制的来源（commit UNKNOWN）仍待 air 补证据。
