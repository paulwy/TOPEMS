# TODO — TOPEMS 活文档

## 待办唯一源

**未处理事项一律以 [`docs/audit/2026-11/遗留问题总清单-2026-11-30.md`](docs/audit/2026-11/遗留问题总清单-2026-11-30.md) 为准。**
分四级：A（现在可修）/ B（数据治理窗口）/ C（需拍板）/ D（文档卫生），另有 §8 生产窗口与 RLS 残留。

本文件只保留执行纪律 + 历史索引，不再承载待办条目。新增待办请写进遗留清单，不要写回这里——
两份待办源必然漂移，历史上 944 行就是这么长出来的。


> **2026-12-01**：B392「SCM 权限契约三张皮收口」已合入 main——51 细码入字典（迁移 `20261202000072`（原 070 与主线退货结算、供应商 MDM 撞号后两次顺延）排在账本 anchor 之后才真正生效）+ 运行时 `check_scm_code` 与 utoipa 声明同码 + 8 条棘轮（`cargo test -p topems-scm --lib` 796 通过）+ `permissions.ts` 1243 码 + 门禁真绿。遗留 B393（legacy 兜底断链）/ B394（scm 裸事务 418 收敛）/ B415（24 条板式路由缺 spec 声明）见遗留清单「附：B392 闭环后的后续项」。

> **2026-12-02**：B393「SCM 模块级兜底断链」**已合入 main（`b80523143a`）**——`check_scm_code(claims, code)` 去掉 `legacy` 分支（只剩超管 / `scm:admin` / 该码本身三条），356 处调用点去第三参（103 个模块文件），13 个粗码端点改细码（`scm:supplier-delivery:read`、`scm:inbound-receipt:read|write`、`scm:purchase-contract:read|write`、`scm:purchase-order:read|approve`、`scm:supplier:read`，均复用已入典码），补 7 处折行漏网的模块级 `check_permission`；迁移 `20261202001000`（原 000900 与主线 status_check 撞号后顺延两次）把隐式兜底固化成显式授予（smoke 实测 +55 条、scm 域授予 298→353；开发库 `topems` 补授 88 条并补登账本）；棘轮 9 条并修掉「只匹配单行」的盲区；`cargo test -p topems-scm --lib` 810 通过、clippy 0 告警、fmt/manifest/迁移状态门禁全绿、drill anchor PASS（369s）。遗留 B394（scm 裸事务 418 收敛）/ B415（24 条板式路由缺 spec 声明）见「附：B392 闭环后的后续项」。

## 执行纪律




1. **服务锁**：同一服务同一时间只允许一个批次改 `svc/<svc>/src/**`；完成验收后再移交。

2. **门禁先绿**：A 批未完成前，任何 “已验证” 结论都不成立；禁止再用 `strip=none` 之类临时覆盖作为收尾证据。

3. **不跳钩子**：不 `LEFTHOOK=0`；门禁红就修，不写「已知问题」放行。唯一例外是 `sqlx-cache-freshness`（单次 860s 会卡死提交）——此时允许 `--no-verify`，但必须手工单跑对应门禁并在提交信息里注明已跑。

4. **迁移纪律**：不修改已应用迁移字节；新迁移必须同时更新 manifest/checksums；生产只读，窗口外不做 DDL。

5. **权限口径**：模块入口用 `require_module_access("<模块>")`，不得用 `"<模块>:admin"` 顶替模块门。

6. **iam 禁动区**（B43-10）：`unified-core/iam` 的写入路径不得绕过 `iam_write_scope` + `check_role_write_target`；无拍板不入场。

7. **占位不合并**：本文件中每个 ID 对应一件可独立验收的事；执行时可拆批，但不得把两件事合并成一条 “优化”。

8. **每批留证**：提交信息写明批次 ID 与 before/after 读数；涉及数据库的批次附只读核对 SQL 与结果。


## 历史批次

- `docs/archive/TODO-历史批次-2026-11-17至20.md` —— 2026-11-17~11-20 的治理记录、可立即做清单（A–F）、决策建议、生产窗口（P1–P7）、执行次序、已关闭条目索引、仓库卫生记录。原文保留。
- 其中仍成立的生产窗口项与库内 RLS 实测残留，已提炼进遗留清单 §8；已完成项（如 44 条待上生产迁移）已在 §8 标注实测结果。
