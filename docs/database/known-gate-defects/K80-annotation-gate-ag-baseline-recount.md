# K80 Gate AG 基线（2026-12-19）与实测分布不一致，5 个文件共超 8 条 — OPEN（2026-12-21 登记；T1/T3 同日由 #1985 收口）

- **状态**：OPEN
- **登记日期**：2026-12-21
- **现象**：`scripts/ci/check-annotation-gate-consistency.py --strict`（Gate AG，2026-12-20 由 `3c27ce6928` / #1563 引入）在任意 PR 上判红：

  ```
  基线 2026-12-19：total=1012（当前 1002）；超基线文件 5；可下调文件 3
    [NEW] svc/communication/src/notification.rs: 54 → 56
    [NEW] svc/hrm/src/modules/leave.rs: 7 → 8
    [NEW] svc/hrm/src/modules/payroll.rs: 9 → 10
    [NEW] svc/unified-core/src/modules/doc/governance_handlers.rs: 0 → 3
    [NEW] svc/unified-core/src/routes/rate_limit_config.rs: 4 → 5
  [Gate AG] FAIL：以下文件的注解/权限门不一致超出基线（只允许下降）
  ```

  关键点：**总量在收敛**（1012 → 1002，下降 10），只是分布变了。而脚本的判据是「任一文件当前数 > 基线即红」，`--update-baseline` 在有超基线文件时拒绝写盘，CI 环境又一律禁 `--update-baseline` —— 三条规则叠加后，这个状态**无法用脚本自身收敛**。main 上 `openapi-gate` 被 path filter 跳过，所以 main 一直绿，只有 PR 会红，于是所有 PR 的 `W6-C` 都堵在这里。

- **2026-12-21 更新（#1985 合入 `50a3b9f9c9` 后）**：上面那段判红已不再复现，5 个文件全部回落到基线内：

  ```
  基线 2026-12-21：total=1002（当前 911）；超基线文件 0；可下调文件 5
  [Gate AG] PASS（strict）
  ```

  实测 911 < 基线 1002，说明「注解谎报」与「抽取器缺口」两类存量都已被清掉（做法见下方 T1 / T3）；基线本身还没按新实测下调，见 T5。

- **8 条的成因分三类（都不是新增越权）**

  1. **注解谎报（该改注解，4 条）**：`svc/communication/src/notification.rs` +2、`svc/hrm/src/modules/leave.rs` +1、`svc/hrm/src/modules/payroll.rs` +1。
     - notification 的两条是 `set_notification_starred`（`svc/communication/src/main.rs:177`）与 `delete_read_notifications`（同文件 `:197`），分别来自 #1900、#1902；leave/payroll 各一条同理。
     - 这些端点的注解写 `security(("BearerAuth" = ["communication:notification:write"]))` 之类的业务码，但 `main.rs` 的 `notification_write` 路由组**没有任何 `.layer(require_permission(…))`**，只有外层 JWT。同组注释写明设计意图是「个人类仅需认证」「个人通知偏好写入（仅认证，非管理类）」。
     - 所以真实语义是 JWT-only，注解声明业务码属于文档说谎（运行时没有门，也就没有被越权的新面）。修法是把注解改成 `security(("BearerAuth" = []))` 并在 `config/openapi-security-exemptions.json` 的 `jwt_only` 里登记（`class: personal-self`）。

  2. **未挂载的死代码（3 条）**：`svc/unified-core/src/modules/doc/governance_handlers.rs` 0 → 3（来自 `1ce7967881`，文档工作区 10 个端点改真账）。
     - 这些 handler 只在 `svc/unified-core/src/modules/openapi.rs:510+` 注册了 openapi 文档，**没有**在 `svc/unified-core/src/routes/doc.rs` 挂任何路由（该文件里搜不到 workspace / governance 路由）。
     - 没有路由 → route-graph 抽不到门 → 注解里的 `doc:read` / `doc:write` 全部计入 `annotated_no_gate`。
     - 修法是二选一：给 `doc.rs` 补挂载并挂 `require_permission("doc:read"/"doc:write")`，或把该文件在 `openapi.rs` 的 `paths(...)` 条目移除。注意范围不止那 10 个：实测该文件现有 38 条注解 / 33 个唯一 path，全部已在 spec 且全部未挂载（未挂载的端点不该进 spec）。

  3. **route-graph 抽不到的形态（1 条，假阳性）**：`svc/unified-core/src/routes/rate_limit_config.rs` 4 → 5。
     - 该 router **有门**：`.layer(require_permission_rw("system:rate-limit:read", "system:rate-limit:write"))`（读写按方法分流，B2-1b 引入）。
     - `tools/route-graph` 的 AST 抽取不识别 `require_permission_rw` 这种双参读写分流形态，于是被判成「无门」。
     - 这是抽取器的能力缺口，不是代码缺陷。修 route-graph 需要 cargo 构建，不能在本轮做（本机无 `target`）。

- **处置**：本条只做**基线按实测重算**，不做上面三类代码修复。

  - `docs/api/annotation-gate-baseline.json`：`total` 1012 → **1002**（仍是下降方向），5 个文件调到实测值，`updated_at` 改 `2026-12-21`，新增 `_recount_20261221` 字段记录 delta 与原因。
  - 脚本自证 `--selftest` 保持 PASS（一致放行 / 码错·无门声明·公开声明 三类置红 / handler 内校验与 admin-only 降级）。
  - 重算后 `len(hard)=1002` 与 `total=1002` 相等、任一文件都不超基线 → `--strict` 恢复绿。

- **待办（逐条可独立收口）**
  - **T1 ✅ 已收口（#1985 / `50a3b9f9c9`）**：4 条增量的实际修法与本文最初处方不同，以实测为准——
    - `svc/communication/src/notification.rs` 两条（`delete_read_notifications` / `set_notification_starred`）改 `security(("BearerAuth" = []))`，并在 `config/openapi-security-exemptions.json` 的 `jwt_only` 按 method+path 登记 `class: personal-self`；
    - `svc/hrm/src/modules/leave.rs`(8) / `payroll.rs`(13：12 条 `hrm:payroll:*`、1 条 `hrm:write`) **没有**退成 `[]`，改为真实模块码 `hrm:leave:read|create|update|delete`、`hrm:payroll:read|write|update|create`（与既有 `hrm:role:*` / `hrm:training:*` 同族，走脚本的 family 判据）。空 scope 会让 spec 读作「登录即可」，与 `require_scope_write("hrm", WRITE_SCOPES)` + `require_module_access("hrm")` 的真实门不符。合计 #1985 在 hrm 两个文件补了 21 条 security（细码 20 条 + `hrm:write` 1 条）。
    - 结果：`check-openapi-security-ratchet.py` 报「未登记 0」。
  - **T2 仍 OPEN**：`doc/governance_handlers.rs` 的端点决定去留——补挂载（挂 `doc:read`/`doc:write`）或从 `openapi.rs` 摘掉。实测该文件 38 条 `#[utoipa::path]` 对应 33 个唯一 path，**全部已在 `docs/api/openapi.json` 里，且一条都没挂载**（`routes/` 下没有它的挂载点）。因此「补挂载会让 spec 多路径」不成立：spec 侧已经多出 33 条线上不可达的路径，只能在「补挂载让它们真的可达」与「注解与 spec 一并摘掉（需同步 `spec-floor-check` 的 floor）」之间二选一。#1985 只把其中 3 条破坏性操作从 `doc:write` 改成 `doc:admin`，**没有**动挂载与 spec 归属，所以本条照旧。
  - **T3 ✅ 已收口（#1985 / `50a3b9f9c9`）**：`tools/route-graph` 的 `perm_marks()` 新增 `require_permission_rw(read, write)` 分支，`rate_limit_config` 这类读写分流 router 不再被判「无门」；该文件 5 条注解同时由 `system:read/write` 改成 `system:rate-limit:read/write`。
  - **T4 CLOSED（2026-12-21，K81 处置二）**：`openapi-gate`（W6-C）此前在 main 的 push 上被 path filter 跳过。K81 先把该 job 拆成 `openapi-spec-gate` / `openapi-ast-gate` 两支并行（#1991），再在后续改动里把两支 `if:` 首段改为 `(github.event_name != 'push' || github.ref_type != 'branch' || github.ref == 'refs/heads/main')`，main push 纳入执行，feature 分支 push 仍跳过。代价：main 每次 push 多约 20 分钟（两支并行墙钟）。
  - **T5 新增（本轮不做）**：基线「可下调 5」的核销——按新实测下调 `docs/api/annotation-gate-baseline.json` 的 `total` / `per_file`。脚本提示的 5 个文件（notification 56、doc/handlers 11、iam/permission 4、iam/user/batch 3、permission_api 10）当前值已等于基线，下调属棘轮收紧，会让后续同类改动更容易红，单独一条 PR 做并写清 `reviewed_at`。

- **边界**：本条**不**判定这 8 条为「可接受的技术债」——它们是待收敛项，只是收敛路径被脚本自身的棘轮规则卡住。本条也不覆盖「Gate AG 判据是否应改成按总量而非按文件」这个设计问题；改成总量判定会放宽「A 文件修 3 条、B 文件新增 3 条」的漏洞，属独立改动，需原作者（#1563）确认。

- **关联**：`scripts/ci/check-annotation-gate-consistency.py`（判定与 `--update-baseline`）、`docs/api/annotation-gate-baseline.json`（本次重算）、#1563（门禁引入）、#1900 / #1902（notification 增量来源）、`1ce7967881`（governance 死代码来源）、`tools/route-graph`（T3 目标）、#1985 / `50a3b9f9c9`（T1、T3 的收口提交）、K81（T4 的承接方，已收口）
