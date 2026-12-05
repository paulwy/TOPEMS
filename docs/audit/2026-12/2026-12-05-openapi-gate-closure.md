# OpenAPI 覆盖与门禁收口记录（2026-12-05）

> 线：openapi 覆盖漂移治理 + CI 门禁落地 + RLS 快照/Spec 地板对齐。
> 起点：T177/T178（scm 采购体检系列）由并行线高频新增模块，几乎每批都是「注解缺失 → live 有、spec 无」。
> 终点：门禁四项指标全部对齐实测，机械项清零。

## 一、合入清单（13 个 PR）

| PR | 内容 | 关键读数 |
|---|---|---|
| #33 | T177 `po_health_escalation_notice` 四 handler 补注解；finance 9 个 handler 注册（refunds 系列 + export_collections + confirm_collection） | spec 4284→4287，零删除 |
| #34 | 「scm 路由↔OpenAPI 棘轮」接入 CI rust-smoke | `cargo test -p topems-scm --test openapi_route_parity` |
| #36 | B4-1 待办收口：suppliers `board` 注册、integration 三条 doc 别名（裸名注册）、external-erp AST 假阳性登记 | 待办 14→0，spec 4287→4289 |
| #43 | T178 六个模块 9 条（escalation-suppliers / overview / reminders+receipts / ack / sla / timeline / trend / trend-snapshot / sweep） | spec 4289→4298 |
| #45 | owner-ledger、weekly-report 两条 | spec 4298→4300 |
| #48 | health-due-requests 三条（list/create/decide） | spec 4300→4302 |
| #49 | health-alerts 四条（alerts/get_prefs/save_prefs/ack） | spec 4302→4305 |
| #55 | health-alerts 写端点权限归位 read→write（`save_prefs`/`ack`），spec security 手工基线同步 | 与 `WRITE_SCOPES` 口径一致 |
| #61 | 假缺口清单收紧 117→83（新增 `--prune-known-gaps`）；doc checkout 2 条定性登记；新增 `svc/scm/README.md` | 契约未登记缺口 2→0 |
| #63 | RLS 快照重建 894/960→900/966（drill 两轮 305s/429s，自检一致） | 本机噪声 18→6 |
| #64 | spec 地板线对齐 4270/5791→4310/5840 | 堵住 40 条路径的回退窗口 |
| #66 | 人读版假缺口清单与 json 同步（83 行逐条同序） | md == json |
| #67 | CONTRIBUTING 补「OpenAPI 契约自检」清单（三件套 + 4 条命令 + 三个坑） | 全 29 服务通用 |

同期关闭的重复 PR：#26（撞号 3600→3610，已被 main 上 2026-12-04 方案取代）、#31（scm 注册已被 #30 覆盖）。

## 二、指标终态

- `docs/api/openapi.json`：**4310 paths / 5840 operations**（起点 4279，净增 31，全程零删除）
- `check-openapi-coverage`：`missing 254 = 假缺口 83 + 设计豁免 171 + 待办 0`，PASS
- `route-graph-known-gaps.json`：**83 条**（其中 `ast-false-positive` 81 + `undelivered` 2），`verified_at 2026-12-05`
- `scripts/ci/spec-floor.json`：**4310 / 5840**（`spec-floor-check` OK、`spec-superset-check` 无回退）
- `api-contract`：未登记缺口 **0**，已登记 2（doc checkout，见下）
- `database/rls_policy_expected.json`：**900 表 / 966 策略**（drill 干净重放自检一致）
- 本机 dev 库 `check-rls-policy-snapshot`：18→**6** 项，全部为「dev 超前」六张表（`erp.data_domains`、`quality_ownership_matrices`、`quality_ticket_history`、`quality_tickets`、`repair_steps`、`repair_workflows`），迁移尚未合入 origin/main。

## 三、方法论沉淀

1. **注解三件套**：`pub(crate) async fn` + `#[utoipa::path]` + `paths()` 注册，缺任一项都会「live 有、spec 无」。私有 handler 上的注解会被 utoipa 静默丢弃。
2. **gen 是 prune 模式**：注解/注册缺失不会报错，而是把 spec 里对应条目**直接删掉**。每次重生成必须比对 before/after `paths`，`removed` 必须为空。
3. **spec 是 base 优先手工基线**：改已有条目的 `security`/描述不会自动生效，须同步手改 `docs/api/openapi.json`（#55 即此情形）。
4. **尾斜杠/嵌套 nest 要 doc 别名**：真实路由 `nest("/connections/{id}")` + `route("/")` 时对外带尾斜杠，AST 归一后对不上；别名函数在 `openapi.rs` 须用**裸名**注册，加 `crate::openapi::` 前缀会编译失败。
5. **收紧清单要可复现**：`--prune-known-gaps` 只删「本次实测不再出现」的条目并回写 `count`/`verified_at`，不改 missing/extra 分类结果，把人工确认固化为命令。
6. **地板线是最后一道网**：superset 检查跟已退化的 base 比会自洽地 OK，只有绝对地板才能拦住整片回退。

## 四、仍未闭合（有前置条件，不属机械项）

| 项 | 现状 | 前置条件 |
|---|---|---|
| CI 侧棘轮 step 取证 | 本地每次 1 passed；CI run 持续 pending/queued，main 旧 run 全 cancelled | 托管 runner 额度（账号侧），或接本地 runner |
| doc checkout 两条进 spec | 后端已实现、已注册，spec 按 `spec-undelivered.json` 主动剔除 | 迁移 `20261203170000` 生产部署；部署后删 undelivered + 台账条目重跑 gen |
| 本机 6 张表 RLS 差异 | drill 900/966 权威一致，本地报「多出」 | 主仓对应迁移合入后自动消失 |
| 81 条 `ast-false-positive` | 逐条为抽取器与级联挂载差异（communication 22 / core 16 为主），非清单腐化 | 需改 `tools/route-graph` 解析并逐条线上复核，属工具重构 |
