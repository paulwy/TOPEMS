# 门禁自证的 mutation 抽查（2026-12-07）

## 为什么需要这一层

门禁自证已经有四道防线，本文件记录第四道：

1. `--selftest`：脚本自带夹具，证明判据「坏样本红 / 好样本绿」。
2. 覆盖率账本（`gate-selftest-coverage.py --check`）：证明每条门禁有自证，且进了 runner。
3. runner 标记断言（`run-gate-selftests.sh` 的 `run()`）：证明自证**真的执行了**（rc=0 且输出带自证标记），堵「静默忽略 --selftest」的空转。
4. **mutation 抽查（本层）**：selftest 的夹具与实现同源、同时写错时，第 1 层仍然全绿。这里用**外部独立构造**的坏输入再验一遍 red 支——门禁必须红，干净输入必须放行。

## 当前覆盖（8 类，按季度继续轮换补齐 96 项 runner 项）

| case | 坏输入 | 门禁命令 | 期望 |
|---|---|---|---|
| `destructive-sql` | `DROP TABLE public.core_menus;`（无豁免标记） | `check-destructive-sql.mjs --check-file <tmp> --strict` | rc≠0 且输出含 `drop_table` |
| `hardcoded-passwords` | `PASSWORD=admin123` | `check-hardcoded-passwords.mjs --paths scripts/ci/.mutation-probe/dirty.sh` | rc≠0 且含 `weak-admin-default` |
| `menu-consistency` | 重复 navItems code + 基线缺条目（`MENU_AUDIT_ROOT` 临时仓） | `audit_menu_consistency.py --gate` | rc≠0 且含 `orphan_FE` |
| `design-tokens` | `style={{color:'#ff0000'}}`（`GATE_SCAN_ROOTS` 临时目录） | `check-design-tokens.cjs --strict` | rc≠0 |
| `props-alignment` | 声明 `RouteConfigV2<DemoProps>` 但页面零解构（`GATE_REPO_ROOT`+`GATE_WEB_SRC`） | `check-props-alignment.cjs --threshold=90` | rc≠0 且含 `realness` |
| `nav-route` | 导航多出 `billing`，路由/映射未注册（`GATE_WEB_ROOT`） | `check-nav-route.cjs --strict --json` | rc≠0 且含 `billing` |
| `icons` | 引用 `IconThatDoesNotExistXyz`（`GATE_WEB_ROOT` 临时 web 根） | `check-icons.cjs --strict` | rc≠0 且含 `缺失图标: 1` |
| `migration-txn-blocks` | 迁移文件自带 `BEGIN;`（`MIG_TXN_ROOT` 临时仓 + `--scope worktree`） | `check-migration-txn-blocks.py` | rc≠0 且含文件名 |

每个 case 同时跑一份干净输入，必须 rc=0——只红不绿是假红，同样不算通过。

## 运行

```bash
python3 scripts/ci/mutation-spot-check.py                 # 全部 case
python3 scripts/ci/mutation-spot-check.py --only=design-tokens
python3 scripts/ci/mutation-spot-check.py --json
```

已挂进 `scripts/ci/run-gate-selftests.sh`（第 97 项，约 4s，全量 97 项约 87s）。

## 如何补下一批 case

1. 选一个「有独立可注入入口」的门禁：`--check-file` / `--paths` / `GATE_*_ROOT` / `*_ROOT` 等环境钩子优先。
2. 写一个 `case_*()`：坏输入 → 跑门禁 → 断言 rc≠0 **且**命中具体规则 id（不是只判 rc）；再跑干净输入 → 断言 rc=0。
3. 注册进 `CASES`。禁止改真实仓文件，禁止改门禁脚本本身。
4. 若门禁没有外部注入入口，先给它加 `GATE_*_ROOT`/`--check-file` 钩子（参考 `check-props-alignment.cjs` 的 `GATE_WEB_SRC`）。

## 边界与注意

- 夹具一律 `tempfile`；`hardcoded-passwords` 的 `--paths` 按 ROOT 解析，夹具落在 `scripts/ci/.mutation-probe/`，`finally` 必删，跑完 `git status` 必须干净。
- 不改门禁脚本，避免工作树污染与「mutation 打到测试自身」的假阳性。
- 本层是**抽样**，不是全量：96 项逐项定制注入成本过高，按季度轮换、每批 4 项，重点覆盖「可注入 + 高价值」的门禁（安全 / 迁移 / 前端约束 / 菜单一致性）。
- 抽查失败意味着：门禁在真实坏输入下不红 → 先修门禁判据，再把 case 改为期望红；若 input 本身不构成违规，调 case 而不是调期望。
