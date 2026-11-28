# 入参丢弃型桩清零（B380，2026-11-29）

## 1. 问题定性

`scripts/ci/check-noop-param-discard.cjs` 自 B368 起拦截 `let _ = ident;` 这一类「收下入参、什么都不做、照样回 2xx」的写法。B379 收尾时全仓仍有 **13 处 / 10 个文件**，其中 4 处是真实业务缺口而非噪音：

| # | 位置 | 现状 | 后果 |
|---|------|------|------|
| 1 | `svc/wms/src/modules/slotting.rs` `run_optimization` | `strategy` 取出后 `let _ = strategy;` | 调用方传 `abc`/`affinity` 与 `frequency` 结果完全一致，建议里也看不出用了什么策略——参数是摆设 |
| 2 | `svc/master-data/src/modules/ai_governance_v59.rs` `update_rules` + handler | path 的 `id` 丢弃，SQL 写死 `VALUES ('default', ...)`；`ON CONFLICT (id)` 无租户守护 | `PUT .../rules/{任意 id}` 都改同一行；且 `mdm_classifier_rules.id` 是**全局** `TEXT PRIMARY KEY`，冲突更新可命中别的租户同名规则 |
| 3 | `svc/lims/src/modules/sample_barcode.rs` `scan_barcode` | 未知 `scan_type` 回落 `"未知操作"` 后 `let _ = scan_type_name;` | 客户端传错枚举也登记成功并回 200，扫码记录里留下语义错误的行 |
| 4 | `svc/monitor/src/modules/monitor/metrics.rs` 4 个性能接口 | `let _ = tenant_id;`（趋势接口还有 `let _ = (tenant_id, period);`） | 空态是对的（真实数据未接 Prometheus），但「取租户再丢掉」让人误以为做过隔离/过滤 |

其余 9 处属纯噪音（绑定/参数确实不用）：ai `usage_logs` 的 `let result`、communication `by-user` 解出 `current` 后丢弃、erp `submit_report`/`approve_report` 重复 discard（`username` 其实已传给 Finance Core 回调）、lims `create_analyte` 的 `claims`、pm 员工更新事件的 `employee_name = None`、unified-core `max_lifetime`（reqwest 当前版本无 `pool_max_lifetime`）。

## 2. 修复内容

1. **wms 库位优化**：`strategy` 加白名单（`frequency`/`abc`/`affinity`），其余 400 并列出支持值；策略写进建议 `reason`（`r.rule_type || ':' || $5::text`）并作为 `$5` 绑定；响应体新增 `strategy` 字段回显。
2. **master-data 分类规则**：`update_rules` 增 `rule_id` 参数，`VALUES ($1, $2, $3)` 用 path id；冲突更新加 `WHERE master_data.mdm_classifier_rules.tenant_id = EXCLUDED.tenant_id`；改 `fetch_optional`，空则回 404「分类规则不存在或不属于当前租户」；`id` 为空先 400。
3. **lims 条码扫描**：未知 `scan_type` 直接 400（`不支持的扫码类型: {x}（仅支持 receive/transfer/destroy/check）`）；成功文案改为 `"{扫描类型名}登记成功"`，`scan_type_name` 真正参与输出。
4. **monitor 性能空态**：4 个接口去掉 `get_tenant_id_from_claims` 与丢弃语句，参数改 `_claims`/`_params`，保留「真实数据未接入，接入前返回空集」的注释，空态语义不变。
5. **噪音清理**：ai 去掉未用的 `let result`（删除历史路径保留了真正的 `result.rows_affected()` 用法）；communication `by-user` 删掉 dead `resolve_user_id`；erp 两处删 `let _ = username;`（username 保留用于回调）；lims analyte 参数改 `_claims`；pm 员工更新分支去掉 `employee_name` 空赋值（创建分支改为直接用 `payload.name`）；unified-core 用注释说明 `max_lifetime_secs` 当前不生效，不再假装处理。

## 3. 棘轮（`svc/master-data/src/noop_param_behavior_ratchet.rs`，4 条）

门禁只认 `let _ = ident;` 这一种字面写法，改写成 `let _ident = ...` 或 `let _ = (a, b);` 就会漏。棘轮改为断言**行为**而不是断言「没有某个写法」：

- `wms_optimize_strategy_is_validated_and_recorded`：策略白名单、`r.rule_type || ':' || $5::text`、`.bind(&strategy)`、响应 `"strategy": strategy` 必须同时存在；反向禁 `let _ = strategy;`。
- `mdm_rule_update_uses_path_id_and_respects_tenant`：`VALUES ($1, $2, $3)`、租户守护 WHERE、`fetch_optional`、404 文案必须存在；反向禁 `let _ = id;`。
- `lims_barcode_scan_rejects_unknown_scan_type`：400 文案与 `{scan_type_name}登记成功` 必须存在；反向禁 `let _ = scan_type_name;`。
- `monitor_empty_state_handlers_do_not_pretend_tenant_work`：禁 `let _ = tenant_id;` 与 `let _ = (tenant_id, period);`，并要求保留「真实数据未接入」说明。

## 4. 验证

- `node scripts/ci/check-noop-param-discard.cjs`：全仓 **0 处 / 0 个文件**（原 13 处 / 10 文件）。
- `cargo test -p topems-master-data --lib`：棘轮 4 条 pass，全量 lib 测试通过（467 未被过滤用例一并通过）。
- `cargo check -p topems-{ai,communication,erp,lims,master-data,monitor,pm,unified-core,wms} --all-targets`：零 error、零 warning。
- `cargo fmt --all -- --check`：通过。

## 5. 未覆盖 / 已知边界

1. **wms 建议生成本身仍是占位实现**：`material_id` 为 NULL、`score` 固定 0.6、`expected_improvement` 0.0，按「规则 × 启用分区」生成候选。本批只保证 `strategy` 不再被吞，真实库位打分（周转率/ABC/关联性）需要接入拣货历史，另批处理。
2. **monitor 性能数据未接 Prometheus**：接口保持空态是**诚实**做法（B 线之前已删掉 sin 曲线与 demo 行），本次只清掉「取 tenant 装门面」，没有新增数据源。
3. **master-data 表主键仍是全局 `id`**：本次用 `WHERE tenant_id = EXCLUDED.tenant_id` 兜住跨租户写入，但结构上更彻底的做法是把主键改为 `(tenant_id, id)`——涉及迁移与既有数据，另批评估。
4. **lims 扫码的状态联动仍是 best-effort**：`receive`/`destroy` 触发的 `qa_lab_samples` 状态更新用 `let _ = ...execute()` 忽略错误，失败不会回滚扫码记录（属既有设计，未在本批扩大范围）。

## 6. 门禁现状（本批实测）

- 本批改动集中在 Rust 服务端，未动前端与 openapi 路径，`openapi-gate`、`contract-gate`、`frontend-*` 不受影响。
- main 上既存红项（非本批引入）：`perm-matrix`（finance R3=13 缺 admin-only 注解、mobile R5=45 缺 `security()`）、`i18n-quality`（69 处 key 偏差 + pages 2 处结构混排，clean main 可复现）。
