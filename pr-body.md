## 背景与拍板

团队小、提交交叉全栈（hbtykj 既改后端也改前端，topmap163 改后端 / 门禁 / CI），按目录把人钉成「前端 owner / 后端 owner」既脱离真实贡献面，又会给单 owner 路径留下结构债。owner 2026-12-23 拍板（模式一）：**不按前后端 / 路径细分**，全仓只留一条兜底 `*`，列两个集外独立复审人 `@hbtykj @topmap163`。

## 改动

- **`.github/CODEOWNERS`**：删掉后端单 owner 与前端双 owner 细分 pattern，只留 `*  @hbtykj @topmap163`；注释写明扁平依据、语义解耦（CODEOWNERS 只登记「谁必须批」，认领 / 分工归属由 PR label 与车道守望脚本承担）、自批不计、未进兜底账号（paulwy 为 admin 不进兜底；sqchc2 走车道守望，不参与复审兜底）。
- **`scripts/ci/check-codeowners-paths.mjs`**：兜底 owner 集合必须恰好是预期两人（单人兜底 / 错配复审人判红）；16 条样本覆盖后端 / 前端 / 脚本 / 部署 / DB / 配置 / 运维 / CI / 文档 / 示例；补「SELF_ALIAS 同人账号不得登记为 owner 位」（必须批 vs 批了不计数不能落同一账号）；两份 SELF_ALIAS 默认值同源校验保留。`--selftest` 6 条夹具。
- **`scripts/pr-web-lane.sh`**：仅头部注释区分「车道守望身份」与「code owner」；AUTHOR / SELF = sqchc2 的脚本逻辑保留未动。
- **`docs/developer/git-workflow.md` / `docs/ci/merge-bypass-runbook.md`**：CODEOWNERS 归属、独立评审人划分、角色权限与触发场景口径同步为扁平。

## 与 #2154 的关系

#2154 在旧细分口径上加固同一门禁脚本。本 PR 保留其仍通用的三条加固：兜底 ≥2 owner、别名集账号不进 owner 位、两份 SELF_ALIAS 同源；旧口径下的单 owner 豁免白名单 / 细分 pattern 探针随扁平口径作废。#2154 待本 PR 合并后 rebase 适配扁平或关闭。

## 评审与边界

- 作者 paulwy（集内 / admin），复审需集外独立人：兜底两人 `@hbtykj @topmap163` 中作者之外的一方批准。
- 未自行 approve / merge；未改基线 / allowlist；未动 `pr-rebase-stale` 白名单、`pr-merge.sh` 注释与夹具、历史 audit / deploy 台账档案。
