# INTEGRATION · MES↔QMS 事件入口「同步失败却回处理成功」（B381，2026-11-29）

## 1. 问题定性

`svc/integration/src/mes_qms_integration.rs` 两个事件入口把对端失败吞成了成功：

| 入口 | 原写法 | 后果 |
|------|--------|------|
| `handle_mes_production_completed` | `match trigger_qms_inspection(...) { Ok(_) => info!, Err(e) => error!(...) }` 之后照常 `scope.commit()` + `Ok(())` | MES 生产完成事件即使 QMS 触发质检失败，也向事件总线回「处理成功」——不重试、不进死信；作用域内已写的同步记录还会被提交 |
| `handle_qms_inspection_completed` | `match sync_quality_result_to_mes(...) { Ok(_) => info!, Err(e) => error!(...) }` 后同样 commit + `Ok(())` | QMS 质检结果回传 MES 失败，事件侧仍是成功；`integration.mes_qms_sync` 可能停留在中间态 |

这是 B370 修「伪造对端数据」之后的另一半：B370 让辅助函数不再编造回执（改 `ServiceUnavailable`），但事件入口仍把这类显形错误吞掉，调用方看到的依然是「链路正常」。

**现状核实（本次一并记录）**：`QmsInspectionCompleted` 等 7 类业务事件现已由 `event_handlers::handle_business_event` → `qms_lims_ehs::dispatch`（HTTP 编排）接管，这两个入口**当前没有订阅者**，属保留入口。也就是说：缺陷目前不可触发，但一旦有人接线就会立刻中招，必须在接线前修掉。

## 2. 修复内容

1. `handle_mes_production_completed`：失败改 `if let Err(e) = ... { error!(...); return Err(e); }`——不提交，作用域 drop 即回滚；成功才 `info!` + commit。
2. `handle_qms_inspection_completed`：同上，`sync_quality_result_to_mes` 失败直接上抛。
3. 两个入口补文档注释，写明「当前无订阅者、由 `qms_lims_ehs::dispatch` 接管、接线后必须 Err 上抛」，避免下一个接线的人重蹈覆辙。

`execute_sync_by_type`（重试链）本已用 `?` 正确上抛，未改动。

## 3. 棘轮（`svc/integration/src/mes_qms_no_fabrication_ratchet.rs` 新增第 4 条）

`event_handlers_never_swallow_sync_failures`：

- 反向禁 `Err(e) => error!("自动触发质检失败` 与 `Err(e) => error!(\n "质检结果自动回传失败` 两种旧形态；
- 要求 `return Err(e);` 至少出现 2 次（两个入口都必须上抛）；
- 要求成功日志 `info!("自动触发质检成功` / `info!("质检结果自动回传成功` 仍在（防止「为了显形把成功路径删掉」）。

## 4. 验证

- `cargo test -p topems-integration --lib mes_qms`：6 通过（含本批新增棘轮 1 条 + B370 既存 3 条）。
- `cargo fmt --all`：已格式化。
- 行为等价性：成功路径（`Ok`）仍是「info 日志 → commit → Ok(())」，仅失败路径从「日志 + commit + Ok」改为「日志 + Err（不提交）」。

## 5. 未覆盖 / 已知边界

1. **两个入口仍无订阅者**：本批只修语义与加护栏，没有擅自接事件总线——7 类业务事件已由 HTTP 编排路径承接，若再订阅会形成双写。是否合并两条路径，需要与 MES/QMS 事件契约一起评估，留档待议。
2. **重试链 `retry_failed_sync` 的成功判定**依赖 `execute_sync_by_type` 的 `?`；本批未改，行为保持。
3. **对端 HTTP 调用仍是 `ServiceUnavailable` 显形**（B370 决策）：真正对接 MES/QMS 端点不在本批范围。

## 6. 门禁现状（本批实测）

- 改动仅 `svc/integration` 两个文件，未动迁移、openapi、前端。
- main 既存红项（非本批引入）：`perm-matrix`（finance R3=13、mobile R5=45）。
