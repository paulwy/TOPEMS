# 基线复跑

三份脚本把"发布前先看事实"这件事固定下来：离线检查、CI 门禁本地复现、连库检查各一批，逐项落日志并汇总红绿。

## 用法

```bash
bash scripts/baseline/run-offline.sh          # 16 项仓库自带审计脚本，不连库
bash scripts/baseline/run-ci-gates.sh         # 29 项 scripts/ci 门禁的本地复现
bash scripts/baseline/run-db-gates.sh         # 4 项连库检查，需要 DSN
```

只看某一项：`TOPEMS_BASELINE_ONLY=ci-21 bash scripts/baseline/run-ci-gates.sh`（按名字子串匹配）。

## 输出

默认写到 `$HOME/.cache/topems-baseline/`，可用 `TOPEMS_BASELINE_OUT` 改。汇总文件按批次命名（`offline.txt` / `ci-gates.txt` / `db-gates.txt`），可用 `TOPEMS_BASELINE_TAG` 覆盖，每项另有一个 `<项名>.log`。退出码等于失败项数，可直接接在 CI 或 pre-push 后面。

## 环境变量

| 变量 | 作用 |
| --- | --- |
| `TOPEMS_BASELINE_OUT` | 输出目录 |
| `TOPEMS_BASELINE_TAG` | 汇总文件名 |
| `TOPEMS_BASELINE_ONLY` | 只跑名字包含该子串的项 |
| `TOPEMS_BASELINE_TIMEOUT` | 单项超时，默认 300 秒 |
| `TOPEMS_AUDIT_DSN` | 连库检查的 DSN（只读账号） |
| `TOPEMS_DB_TARGET` | `local`（默认）或 `prod`；生产库需同时设 `TOPEMS_DB_ALLOW_PROD=1` |

## 连库检查的安全边界

- 四项检查本身只发 SELECT，但用的账号必须只有 `GRANT SELECT`，不要复用应用账号。
- `scripts/audit-resource-read-gaps.py` 的 `--probe` 会先往 `core_permissions` 写一条探针行、再 `DELETE` 掉，**生产库禁止使用**；`run-db-gates.sh` 只跑 `--gate` 形态。
- 不建议直连生产库跑整批。更稳的做法是从生产导一份结构加 `core_permissions` / `core_menus` / `core_menu_groups` 三张表，灌到本地或临时库，再用同一个 DSN 跑，结论同样代表生产现状，且零写入风险。

## `offline-18-anchor-integrity`：基线锚点凭什么可信

`database/baseline/` 的锚点是「按版本号取最大已应用版本」，生产却是按时间顺序推进的。两者一旦错位，重建会**静默**缺结构：

- 快照数据是锚点时刻的产物，里面没有之后才应用的东西；
- 前向重放按「版本号 > 锚点」筛 pending，那些版本号更小的迁移一条都不会跑。

2026-12-11 实测到的现场：生产在 2026-11-30 14:51 一次补跑积压的 26 个迁移（10 个域经理角色含 `bi_manager`、`mdm_suppliers`、批次 31 死表清理等），版本号全部小于锚点 `20261117235500`。此后每一次用该锚点重建的库都缺这 26 段，`ledger-ddl-drift` 门禁是在失真夹具上跑的，结论不能外推成「生产 schema 一致」。

`scripts/baseline/check-anchor-integrity.py` 用账本 `installed_on`（+08 换算 UTC）对比元数据 `generated_at_utc` 来判定，不按版本号——那正是失真的来源。**2026-12-11 锚点前移到 `20261210170000` 后，16 项全绿**；旧锚点 `20261117235500` 上跑同一脚本仍是 `rc=1` 并列出那 26 个版本，可用 `--anchor` 复现：

```bash
python3 scripts/baseline/check-anchor-integrity.py --anchor 20261117235500   # rc=1，26 条
```

转绿的唯一途径是重新生成基线快照（`gen-baseline.sh`，需生产只读）。这一项若重新变红，说明又出现「快照之后才应用、版本号却更小」的迁移，重建会静默缺结构——别急着改断言。

## 与 CI 的关系

这里是门禁的本地复现，不替代 CI：CI 有数据库、有构建产物、有缓存，跑得更全；本地批的价值是改完代码几十秒内看到红绿，以及不依赖 runner 排队。

## 依赖安装：用 `--ignore-scripts` 装完必须补一次 rebuild

省时间的 `pnpm install --frozen-lockfile --ignore-scripts` 会让 pnpm 把跳过的生命周期脚本记进 `node_modules/.modules.yaml` 的 `pendingBuilds`，之后 `pnpm install` 一律回答 `Already up to date`，**不会自愈**。表现是 `.bin` 看着正常（`prettier`、`tsc`、`eslint` 都能跑），但原生依赖和仓库自己的 prepare 步骤是半装的。

在 2026-12-09 那份快照上实测到的 pending 项：

| 项 | 跳过后缺什么 |
| --- | --- |
| `.`（根项目 prepare） | git 钩子加固未执行、`patch-react-transition-group.cjs` 未打补丁 |
| `apps/web` postinstall | MUI 过渡组件补丁未应用 |
| `esbuild` | 平台二进制未落盘 |
| `lefthook` | 自身 postinstall 未执行 |
| `@parcel/watcher` / `unrs-resolver` | 平台预编译包未校验 |

补齐：

```bash
cd <repo>
pnpm rebuild            # 跑掉 pendingBuilds 里的包级脚本 + 根项目 prepare
pnpm -r rebuild         # 再跑一遍，覆盖工作区内的 postinstall（apps/web 等）
```

验收（三条都要过）：

```bash
sed -n '/pendingBuilds/,/^[a-z]/p' node_modules/.modules.yaml   # 期望 pendingBuilds: []
ls node_modules/.bin                                            # 期望 prettier/tsc/eslint/lefthook/lint-staged/tsx 齐全
ls -l .git/hooks/pre-push                                       # 时间戳应是本次 install 之后
```

注意两点：`.bin` 条数不是判据——pnpm 严格 node_modules，前端依赖只在 `apps/web/node_modules/.bin`，根目录只有 8 个属于正常；原生模块（`@parcel/watcher`、`unrs-resolver`）走平台预编译包，本地不落 `.node`，`require` 解析失败也不等于装坏，要看它自己的 install 日志是否 `Done`。

CI 里 8 处安装都是裸 `pnpm install --frozen-lockfile`（带脚本），本机加 `--ignore-scripts` 只是本地加速，别把这个习惯带进 workflow。