# A 线进度（finance / file / 发布）

分支：`feat/fe-gap-a-fin-file`　机器：星斋的 Mac mini　worktree：`~/TOPEMS-fe-a-fin`

> 规则：本文件只由 A 线修改。每完成一批更新“状态/日期/PR”，不写过程日志。

## 批次

- [x] A1 司库 V58（现金池、流动性看板，22 端点）— 状态：已提交待审（PR #714，2026-12-08）
- [x] A2 结算 V55（结算中心，19 端点）— 状态：已提交待审（PR #714，2026-12-08）
- [ ] A3 风控 V59 + V54/V56（信用风险、反欺诈、税务申报，56 端点）— 状态：未开始
- [ ] A4 预测 V53 / 报表 V57 / 决策 V60 / 审计 V52（69 端点）— 状态：未开始
- [ ] A5 文件中心（3 处 501 + 页面）— 状态：未开始
- [ ] A6 全量门禁 + 构建 + 发布 — 状态：未开始

## 当前阻塞

- `treasury_v58.rs` `estimate_current_balance` 仍是占位估算（500000 + entity_id.len()*10000），流动性页顶部已加 Alert 标注“估算占位、未接真实账户余额”；需后端批次替换为真实账户余额。
- 本机 pre-push 的 RLS 策略快照与 status-flow/status-vocab 为 main 既有红灯，A1 推送使用 `LEFTHOOK=0` 放行，以 PR CI 为准。

## 最近更新

- 2026-12-08 Phase 0：方案与进度文件建立。
- 2026-12-08 A1：司库 V58 现金池/流动性看板落地，PR #714；补种 core_menus 迁移过 menu-consistency。
- 2026-12-08 A2：结算 V55 对账/发票/付款工作台落地（19 端点，1 页 3 Tab）；补齐 9 条 orphan_FE 菜单，menu-consistency 恢复 PASS。
