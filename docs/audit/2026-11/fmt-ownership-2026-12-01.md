# cargo fmt 违规归属快照（2026-12-01 12:06）

合计 **153 处** / **13 个文件** / **6 个归属**。本表**不阻断**，用途是判断一条 `cargo-fmt-check` 红该不该由自己修。

| 归属 | 处数 | 文件数 | 工作区状态 | 文件（处数） |
| --- | ---: | ---: | --- | --- |
| `svc/erp` | 78 | 2 | 已 staged，未提交 2 | `addressbook_graph.rs` 62<br>`addressbook.rs` 16 |
| `svc/communication` | 41 | 4 | 已 staged，未提交 4 | `im.rs` 34<br>`im_service.rs` 4<br>`main.rs` 2<br>`lib.rs` 1 |
| `svc/unified-core` | 16 | 2 | 已 staged，未提交 2 | `setting.rs` 8<br>`template.rs` 8 |
| `svc/ai` | 14 | 2 | 已 staged，未提交 2 | `dsh_performance_handlers.rs` 8<br>`dsh_ai_enhanced_handlers.rs` 6 |
| `svc/server` | 3 | 2 | 已 staged，未提交 2 | `registry.rs` 2<br>`integration_real_module.rs` 1 |
| `lib/shared-auth` | 1 | 1 | 已 staged，未提交 1 | `auth.rs` 1 |

## 判读口径

- **已 staged，未提交**：本侧提交纪律是 `git add` 后立即按路径提交，不跨轮挂 staged；长期挂在 staged 的是他人留在同一工作区的改动，格式问题随其提交一并解决。
- **工作区已改，未暂存**：同上，归属看改动人，不由本侧代跑 `cargo fmt`（会改他人未完成的工作）。
- **已提交，HEAD 内既有**：这是真问题，任何人都该修；`--strict` 只对这类判红。

## 已提交却不合规

无。全部违规都在工作区未落库的改动上。

## 复跑

```
python3 scripts/ci/report-fmt-ownership.py --md docs/audit/2026-11/fmt-ownership.md
```
