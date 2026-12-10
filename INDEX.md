# TOPEMS 仓库文档入口

本文件是根目录唯一索引。根目录只保留项目标准文档（README / AGENTS / CHANGELOG / CONTRIBUTING / SECURITY / FAQ / GOVERNANCE / SUPPORT / CODE_OF_CONDUCT / TODO），其余工作文档一律归档到 `docs/reports/<年-月>/`。

## 当前生效

| 文档 | 路径 | 说明 |
|------|------|------|
| 主开发机环境统一与副本收敛方案 | `docs/reports/2026-12/TOPEMS-主开发机环境统一与副本收敛方案-20261210.md` | 本机 Windows + WSL2 拓扑、命令入口、副本治理的现行依据 |
| 待办与验收标准 | `docs/reports/2026-12/TOPEMS-待办实施方案与验收标准-2026-12-10.md` | 当前批次任务与验收口径 |

## 归档

- 2026-12 及以前的问题清单、修复报告、部署记录、巡检结果：`docs/reports/2026-12/`（89 份）
- 架构设计：`docs/architecture/`
- 开发规范：`docs/developer/`
- 门禁索引（生成物，勿手改）：`docs/ci/gate-index.md`
- 历史审计产物：`docs/audit/<年-月>/`

## 常用命令

```powershell
topems status          # 主仓状态 + worktree + 磁盘
topems check <crate>   # cargo check -p
topems gate -SkipHeavy # 全量门禁体检
topems dev             # 前端 dev server
```

细则以 `AGENTS.md` 为准。