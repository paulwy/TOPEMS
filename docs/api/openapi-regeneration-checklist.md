# docs/api/openapi.json 标准重生步骤清单

> 适用：修复 OpenAPI spec 快照与源码注解不一致、PR 中 `docs/api/openapi.json` 冲突、新端点/注解未入册等场景。
> 适用 PR：#213（T215 契约补登记，分支 `t215-openapi-backfill`）。
> 性质：`docs/api/openapi.json` 是 minified 单行核心 spec 快照，被 `svc/server/src/registry.rs` 用 `include_str!` 编译期内嵌；**不是** CI 自动重生产物，需按本流程手工 + 生成器刷新。

## 0. 背景与边界

- 生成器：`svc/server/src/bin/openapi_gen.rs`，bin 名 `openapi-gen`，package `topems-server`。
- 合并策略（生成器内置）：以磁盘 `docs/api/openapi.json` 为 base（base 优先，保留手工精选描述），并入各域 crate 的 utoipa `ApiDoc`；默认开启 prune，仅保留「注解集 ∪ SERVER_OWNED 白名单 ∪ legacy 清单」中的路径，未注解的幽灵路径裁掉。
- 注意：`scripts/openapi/generate.sh --extract` 产出的是 `docs/api/openapi-aggregated.json`（聚合占位快照），**不刷新本文件**，不要混用。
- **契约字段（`responses` / `requestBody`）默认不刷新**：base 优先会把手工快照里的旧 `responses` 整段保留，
  于是「给已有端点新增 400/409、补了 `#[utoipa::path(responses(...))]` 后重跑生成器」不会生效。
  默认模式下生成器会统计并打印一行缺口：
  `提示：N 处 responses 状态码仅存在于注解、未进 spec（要落地跑 --refresh-contract）`。
  需要让 spec 与代码对账时，显式加开关：
  ```bash
  cargo run --release -p topems-server --bin openapi-gen -- --refresh-contract
  ```
  规则：**状态码逐码合并** —— 注解声明的码以注解为准（新增/改正都会落地），注解没声明的码保留 base
  （401/403/500 多由中间件产生、注解通常不写，整段替换会把它们抹掉）。退出前会打印
  `注解新增 / 覆盖 / 仅 base 保留` 三类计数与明细（日志按 path+method+码去重）。
  `· ...仅 base 有` 的条目要人工判断是否幽灵码：确认后再决定是补注解还是从快照删除，
  **不要为了让计数变绿直接整段覆盖**。
- 提示：`--refresh-contract` 是一次性对账动作，不允许常态化掩盖注解缺失；常规重生成保持默认开关。
- 本流程只动 spec 快照与已有注解；不做付费扩容、不部署自托管 runner。

## 1. 前置准备

1. 工作区干净，切到待处理分支并 rebase 到最新 main：
   ```bash
   git fetch origin main
   git checkout t215-openapi-backfill
   git rebase origin/main
   ```
2. 冲突处理原则：`.rs` 源码注解保留分支改动；`docs/api/openapi.json` 冲突**先取 main 版作 base**，不要直接采用分支旧快照：
   ```bash
   git checkout origin/main -- docs/api/openapi.json
   ```
3. 备份当前快照，便于零丢失比对与回滚：
   ```bash
   cp docs/api/openapi.json /tmp/openapi.json.bak
   cp docs/api/openapi.json /tmp/openapi.main.json
   ```
   （`/tmp/openapi.main.json` 即三源并集中的 main 基线源。）

## 2. 用 release 产物跑生成器

> 历史教训：`target/debug/openapi-gen` 可能是上一轮旧二进制，会漏掉本轮新注解；必须用 release 重新编译后的产物。

```bash
# 先确保 release 二进制新鲜（增量缓存可能陈旧，必要时先删旧产物）
cargo build --release -p topems-server --bin openapi-gen

# 跑生成器，默认 prune，输出写回 docs/api/openapi.json
cargo run --release -p topems-server --bin openapi-gen
```

- 若担心 prune 误删「真实但尚未补注解」的端点，可先出一份 `--no-prune` 对照：
  ```bash
  cargo run --release -p topems-server --bin openapi-gen --no-prune --out /tmp/openapi.noprune.json
  ```
  对比 `/tmp/openapi.noprune.json` 与默认 prune 版本的 paths 差集，确认被裁掉的都是幽灵/未注解路径后，再保留默认 prune 结果。

## 3. 三源并集与零丢失校验

> 历史教训：只合并「gen 输出 + 合并前本地 spec」会丢 main 已有路径；必须三源并集并逐路径比对。

三源：
1. 生成器本轮输出（`docs/api/openapi.json`）；
2. 合并前本地快照（`/tmp/openapi.json.bak`）；
3. main 基线（`/tmp/openapi.main.json`，来自 `origin/main`）。

校验 main 已有路径在新产物中零丢失：

```bash
python3 - <<'PY'
import json, subprocess
def load(p):
    return json.load(open(p))
new = load("docs/api/openapi.json")
main = load("/tmp/openapi.main.json")
np = set(new.get("paths", {}).keys())
mp = set(main.get("paths", {}).keys())
missing = sorted(mp - np)
print(f"main paths={len(mp)} new paths={len(np)} 丢失={len(missing)}")
for p in missing:
    print("MISSING:", p)
PY
```

- 若存在 `MISSING`：按三源并集把 main 已有但本轮被裁/丢失的路径手工补回新产物，再重跑生成器确认。
- 同时核对本轮 `.rs` 新增注解对应的路径已进入新产物（对比分支注解清单）。

## 4. 跑仓库既有门禁

按 CI 实际触发项逐项执行，全绿再提交：

```bash
# OpenAPI 路由一致性（scm 契约 parity）
cargo test -p topems-scm --test openapi_route_parity

# security 棘轮
python3 scripts/ci/check-openapi-security-ratchet.py --check

# API 覆盖 / spec 地板线 / legacy / 占位 / 聚合棘轮
node scripts/ci/check-api-coverage.cjs --strict
node scripts/ci/check-openapi-coverage.cjs
node scripts/ci/spec-floor-check.mjs
node scripts/ci/spec-legacy-check.mjs
node scripts/ci/spec-doc-placeholder-check.mjs
node scripts/ci/check-openapi-aggregated.cjs --allow-missing
```

> 若本地另有 `spec-superset-check`、`openapi-phantom-sweep` 等脚本被 CI 或团队规范要求，一并执行；以 `ci.yml` 当前实际 run 为准。

## 5. 重编译并确认 live spec 一致

`registry.rs` 在编译期 `include_str!` 内嵌快照，改完快照必须重编译 server，否则 live `/api/openapi.json` 与文件不一致：

```bash
cargo build -p topems-server
# 本地起服务后核对 live 端点与文件一致（可选）：
# curl -s http://127.0.0.1:8099/api/openapi.json | python3 -m json.tool | head
```

## 6. 提交与说明

- 纳入提交：4 个 `.rs` 注解文件 + 刷新后的 `docs/api/openapi.json`。
- PR 描述写明：本轮新增/补登记的契约条数、prune 裁掉的幽灵路径（如有）、零丢失比对结果。
- 提交前确认未夹带无关的 `docs/qa-playbook/*`、`ops/release-ledger.jsonl` 等其他会话改动。

## 7. 坑位速查（历史踩过）

| 坑 | 后果 | 规避 |
|---|---|---|
| 用 debug 旧二进制跑生成器 | 漏掉本轮新注解 | 必须 `--release` 重新编译 `openapi-gen` |
| base 用了分支旧快照 | 丢 main 已有路径 | 第 1 步先 `git checkout origin/main -- docs/api/openapi.json` |
| 只并 gen + 本地，不含 main 基线 | 整片 paths 丢失 | 第 3 步三源并集 + 零丢失比对 |
| 改完快照不重编译 | live spec 与文件不一致 | 第 5 步重编译 server 后再核对 |
| 默认 prune 误删真实未注解端点 | 有效契约被裁 | 先 `--no-prune` 出对照，确认差集再定 |
| 直接手工挑合并 2.4MB 大单行 JSON | 易丢路径、难审阅 | 走生成器 + 三源并集，不手工拼块 |

## 8. #213 当前结论（本轮只读定位）

- 唯一冲突文件：`docs/api/openapi.json`（生成产物，超长单行）。
- 4 个 `.rs` 注解文件 auto-merge 干净，无冲突：
  - `svc/ehs/src/modules/openapi.rs`
  - `svc/integration/src/openapi.rs`
  - `svc/master-data/src/openapi.rs`
  - `svc/unified-core/src/modules/openapi.rs`
- 冲突根因：分支基线停在 #204，落后 main 多轮 openapi 裁剪/重生成（#199/#205/#206/#211），快照整体错位。
- 审批与合并须由协作者在 GitHub 完成；本清单仅为本地重生操作指引，不代办审批/合并。

## 9. 本轮实测记录（2026-12-06，本地未提交/未推送）

**重生结果（release 重链后）**
- 零丢失：main 4126 paths → 新产物 4195 paths，**丢失 0**，新增 69（core 35 / master-data 30 / ehs 4）；`OpenAPI-Backfill` 占位 ops 97（main 为 0）。
- 关键坑：首轮直接跑 `target/release/openapi-gen` 报「新增 0 条」、产物与 main 字节级一致——是旧 release 二进制缓存未含分支注解；`touch` 四个 `.rs` 后 `cargo run --release -p topems-server --bin openapi-gen` 重链，新路径才被收集。

**门禁实测**
| 门禁 | 结果 | 说明 |
|---|---|---|
| `spec-floor-check.mjs` | OK | 4195 paths / 5695 ops ≥ 地板线 4126 / 5598 |
| `check-openapi-aggregated.cjs --allow-missing` | SKIP | 聚合产物不入库，豁免 |
| `check-openapi-security-ratchet.py --check` | **FAIL** | 空 security 占位 600 > 基线 484；占位用 `security(("BearerAuth" = []))` 空码 |
| `check-openapi-coverage.cjs` | **FAIL** | 2 条 `PUT /api/core/file/...` 未覆盖（scan/rules、storage/categories） |
| `spec-doc-placeholder-check.mjs` | **FAIL** | 96+ 条 `_doc_gap_t215_*` 占位与清单/spec 不一致 |
| `spec-legacy-check.mjs` | 未跑完 | 本地执行偏慢，以 CI 为准；注意它运行时会备份/改写 `spec-legacy-paths.json`，勿误提交其 `.check-bak` |

**FAIL 处置方向（需负责人/作者拍板，勿擅自放宽基线）**
1. security-ratchet：给占位补具体权限码；确需豁免的，经 PR 说明后 `--update` 下调基线。
2. coverage：补注注册两条 core/file PUT；若 AST 假阳性，登记 `docs/api/route-graph-known-gaps.json` 附线上证据；设计豁免入 `baseline.classification.design_exemptions`。
3. placeholder：补注册或删占位后重跑 `spec-doc-placeholder-check.mjs --update`。
4. 分支 232 个 `_doc_gap_t215_*` 影子函数（ehs 20 / integration 38 / master-data 66 / unified-core 108），首轮产物仅落 69 paths；integration 未产生新增，需作者核对其 ApiDoc 收集与路径前缀规范化。

### 后续：#213 已合并入 main（2026-12-06 15:02:56Z）

- 合并 commit `d57871cbb`（主干标题：补登记 109 条契约 T215），由协作者审批合并；远端分支已删，本地探查用的临时分支已清。
- main 现状（已 ff 至 #221 `34d2672ef`）：4204 paths / 5707 ops，`spec-floor-check` OK。
- **仍挂在 main 上的 openapi 门禁债**（合并后未收口，需负责人/作者决策）：
  - `security-ratchet` FAIL：空 security 占位 593 > 基线 484（unified-core 362 / finance 56 / portal 35 / master-data 33 / integration 23 …）。
  - `spec-doc-placeholder-check` FAIL：89+ 条 `_doc_gap_t215_*` 占位与清单/spec 不一致。
  - `check-openapi-coverage` 本地 AST 解析超时未出结论，以 CI 为准；此前快照见 2 条 `PUT /api/core/file/...` 未覆盖。
- 收口路径：给占位补具体权限码 → 补注册/删占位并 `--update` 基线；确需豁免的经评审登记 known-gaps / design_exemptions；不擅自放宽基线。
