# TOPEMS Git 工作流指南

## 概述

本文档描述 TOPEMS 项目的 Git 工作流、分支管理策略、提交规范、代码审查流程和发布流程，帮助团队成员高效协作和管理代码。

## 目录

- [Git 基础配置](#git-基础配置)
- [分支管理策略](#分支管理策略)
- [提交规范](#提交规范)
- [工作流程](#工作流程)
- [代码审查](#代码审查)
- [发布流程](#发布流程)
- [常见操作](#常见操作)
- [最佳实践](#最佳实践)
- [常见问题](#常见问题)

---

## Git 基础配置

### 全局配置

在开始使用 Git 之前，请先进行全局配置：

```bash
# 设置用户名和邮箱
git config --global user.name "Your Name"
git config --global user.email "your.email@example.com"

# 设置默认分支名
git config --global init.defaultBranch main

# 设置默认编辑器（可选）
git config --global core.editor "vim"  # 或 "code --wait"

# 启用彩色输出
git config --global color.ui auto

# 换行符：一律 false，交给仓库里的 .gitattributes 决定
# autocrlf=true 会在检出时把文本文件写成 CRLF，而本仓的迁移账本与门禁基线是按字节
# 校验的（行尾变一下 sha256 就变）。.gitattributes 已对字节敏感资产锁 eol=lf，
# 全局再开 autocrlf 只会和它打架：本机门禁红、Linux CI 绿。
git config --global core.autocrlf false

# 设置拉取策略（推荐 rebase）
git config --global pull.rebase true
git config --global rebase.autoStash true
```

### 项目特定配置

克隆项目后，可以在项目目录中设置特定配置：

```bash
# 进入项目目录
cd TOPEMS

# 查看当前配置
git config --list

# 查看远程仓库
git remote -v

# 添加上游仓库（如果是 Fork）
git remote add upstream https://github.com/topems/TOPEMS.git
```

### Git 别名配置（可选）

配置常用的 Git 别名，提高效率：

```bash
# 查看状态
git config --global alias.st status

# 查看日志（美化）
git config --global alias.lg "log --oneline --graph --all --decorate"

# 查看详细日志
git config --global alias.ll "log --oneline -10"

# 添加所有文件并提交
git config --global alias.ac "!git add -A && git commit"

# 拉取并 rebase
git config --global alias.pr "pull --rebase"

# 强制推送（安全）
git config --global alias.pf "push --force-with-lease"
```

---

## 分支管理策略

### 分支类型

TOPEMS 采用 Git Flow 简化版分支管理策略，包含以下分支类型：

| 分支类型 | 命名规范 | 说明 | 生命周期 |
|---------|---------|------|---------|
| **main** | `main` | 主分支，生产环境代码，始终保持稳定 | 永久 |
| **develop** | `develop` | 开发分支，集成最新功能 | 永久 |
| **feature** | `feat/<功能描述>` | 功能开发分支 | 临时，合并后删除 |
| **bugfix** | `fix/<问题描述>` | Bug 修复分支 | 临时，合并后删除 |
| **hotfix** | `hotfix/<问题描述>` | 生产环境紧急修复 | 临时，合并后删除 |
| **release** | `release/<版本号>` | 发布准备分支 | 临时，发布后删除 |
| **docs** | `docs/<文档描述>` | 文档更新分支 | 临时，合并后删除 |
| **refactor** | `refactor/<描述>` | 代码重构分支 | 临时，合并后删除 |
| **perf** | `perf/<描述>` | 性能优化分支 | 临时，合并后删除 |
| **test** | `test/<描述>` | 测试相关分支 | 临时，合并后删除 |
| **chore** | `chore/<描述>` | 杂项任务分支 | 临时，合并后删除 |

### 分支命名规范

#### 功能分支（feature）

```bash
# 格式
feat/<简短功能描述>

# 示例
feat/user-authentication
feat/order-management
feat/ai-chat-enhancement
feat/dashboard-redesign
```

#### Bug 修复分支（bugfix）

```bash
# 格式
fix/<简短问题描述>

# 示例
fix/login-error
fix/order-calculation-bug
fix/api-timeout
fix/ui-layout-issue
```

#### 紧急修复分支（hotfix）

```bash
# 格式
hotfix/<简短问题描述>

# 示例
hotfix/critical-security-vulnerability
hotfix/production-crash
hotfix/payment-failure
```

#### 发布分支（release）

```bash
# 格式
release/<版本号>

# 示例
release/v1.0.0
release/v1.1.0
release/v2.0.0
```

### 并入 main 的身份纪律

**2026-12-30 起 `require_last_push_approval=false`**（本轮改动，见下面变更记录）。「谁推的」不再决定「谁能批」，
作者之外任何一位 CODEOWNERS 批准都有效。这条纪律剩下的约束来自两处，都仍然生效：

- **`dismiss_stale_reviews_on_push=true`**：批完再推送，批准作废。所以顺序仍是
  「代码推完 → check 绿、head 不再变 → 请人批 → 批完立刻合」。批之前先确认 head：
  `gh pr view <n> --json headRefOid`。
- **作者不能自批**（GitHub 硬约束，`required_approving_review_count` / code-owner 复审都不计）：
  `paulwy` 作者的 PR 只能由 `topmap163` / `hbtykj` 批，反之亦然。

把最新 main 并进 PR 分支仍建议由**分支作者本人**执行 —— 理由不再是审批互锁，而是
`sync-main.sh` 会把合并提交的 author/committer 写成分支作者，身份错配会让 `git blame` 与
「作者 ≠ 最后推送者」的历史审计变脏（2026-12-29 前它会直接卡审批，实例见 PR #2503）。

- **统一入口**：`bash scripts/dev/sync-main.sh`。有界行为：工作区不干净直接拒、在 `main` 上直接拒、推送身份与分支作者不一致直接拒（确需例外用 `ALLOW_IDENTITY_MISMATCH=1` 并在 PR 里写理由）；合并提交的 author/committer 都写成分支作者；`--dry-run` 只做检查。
- **已经错推了怎么办**：批一次就能合，不必再找「非本次推送者」；但仍不要 `--admin`。

### 分支保护规则

以下分支受到保护，不能直接推送，必须通过 Pull Request 合并：

- `main` - 主分支，生产环境
- `develop` - 开发分支

`main` 的实际合并约束由 **ruleset `main-protect`（id `28758341`）** 定义，它比 `branches/main/protection` 接口读到的更严；两者不一致时一律以 ruleset 为准：

```bash
gh api repos/paulwy/TOPEMS/rulesets/28758341
```

| 参数 | 实际值 | 含义 |
|---|---|---|
| `required_status_checks` | `ci-fast`、`Heavy Verdict · 长跑汇总` | 两条都必过（2026-12-31 恢复）；`strict_required_status_checks_policy=false`，不要求分支追平 main |
| `required_approving_review_count` | 1 | 至少 1 人批准 |
| `require_code_owner_review` | true | 批准人须在 CODEOWNERS 内（`.github/CODEOWNERS` 为 `* @hbtykj @topmap163 @paulwy @sqchc2`） |
| `require_last_push_approval` | **false**（2026-12-30 起） | 最后推送者与「谁能批」解耦：作者之外的任一 CODEOWNERS 批准即有效；关闭前该条会要求「非最后推送者」才能批 |
| `require_extra_approval_for_unattributed_changes` | **true** | 无账号归属的改动需要额外一次批准 |
| `dismiss_stale_reviews_on_push` | true | 新推送作废已有批准（**但不清 request-changes**） |
| `required_review_thread_resolution` | true | 讨论线程必须全部 resolved |
| `allowed_merge_methods` | merge / squash / rebase | 三种都允许（仓库惯例用 squash） |

其余：不能强制推送、不能直接删除、不能绕过 PR 直接推 main。

#### 批准为什么会被「吞掉」

下面三种情况都会让 `reviewDecision` 停在 `REVIEW_REQUIRED`，看着像批准没生效，其实是规则在起作用：

1. **批完又推送**：`dismiss_stale_reviews_on_push` 把批准作废了。批之前先确认 head 没变：`gh pr view <n> --json headRefOid`。
2. **（2026-12-30 前）批的人就是最后推送者**：`require_last_push_approval` 只认非推送者的批准。这条已于 2026-12-30 关闭；保留在此是因为它解释了为什么历史上一批 PR 卡在 `REVIEW_REQUIRED`。现在的等价判断只剩「作者不能自批」。
3. **request-changes 不会因新推送自动消失**：`dismiss_stale_reviews` 只清 approval。挂在旧 head 上的 request-changes 要显式 dismiss：`gh api -X POST repos/paulwy/TOPEMS/pulls/<n>/reviews/<review_id>/dismissals -f message="..."`。

所以正常节奏是：**先把代码推完 → 等 check 绿（head 不再变）→ 再请人批 → 批完立刻合**。批准后再并入 main 产生新 head，这一次批准就白费了，得重批。

#### 变更记录：2026-12-30 关闭 `require_last_push_approval`

**起因**：`paulwy` 作者的 PR 只要分支最后一次推送来自 `topmap163`（本机 SSH 身份），就会形成互锁——
`paulwy` 是作者不能自批，`topmap163` 是最后推送者批准无效，`hbtykj` 对 `.github/workflows/**` 这类治理路径
只评论不批准，PR 结构上合不进去（#2515、#2473，以及本轮的 #2540）。

**处置**：只改这一项，关掉 `require_last_push_approval`；其余参数原样保留
（`required_approving_review_count=1`、`require_code_owner_review=true`、`dismiss_stale_reviews_on_push=true`、
`required_review_thread_resolution=true`、`require_extra_approval_for_unattributed_changes=true`、
`bypass_actors=[]`）。没有引入第三个账号，也没有打开 Admin Merge 通路。

**验证**：#2540（作者 `paulwy`，最后推送者 `topmap163`）在规则关闭后由 `topmap163` 批准并通过
`scripts/pr-merge.sh` 合入，squash `ddb14fe957`；同一 PR 在规则开启时被
`New changes require approval from someone other than topmap163 because they were the last pusher` 拒绝。

**回读方式**（改规则一律以此为准，`branches/main/protection` 接口读到的是过期镜像）：

```bash
gh api repos/paulwy/TOPEMS/rulesets/28758341   # 与上表逐项核对
```

#### 必过集合的实际口径（平台 = 两条，脚本跟随）

- **平台（ruleset `main-protect`）**：`required_status_checks` = `ci-fast` + `Heavy Verdict · 长跑汇总`，
  `strict_required_status_checks_policy=false`（不要求分支追平 main）。
  **变更记录**：2026-12-30 经典分支保护整体移除后，`Heavy Verdict` 曾一度掉出 required（只剩 `ci-fast`），
  这段窗口里重活红/被 cancel 的 PR 也能合；2026-12-31 已用 admin 身份 `PUT /rulesets/28758341` 把它设回，
  回读与 `scripts/ci/check-merge-protection.mjs` 8 条判据均通过。
- **为什么必须让它 required**：`frontend-gate` 等长跑作业刻意留在 `ci-fast` 的 needs 里不迁走，
  就是因为「迁走会让必过集合实质变小」；`Heavy Verdict` 只汇总重活结论，本身 16 秒级，
  设 required 不会把合并卡成小时级，但能把「网页 Merge 按钮绕过本地闸门」这条路堵上。
- **脚本（`scripts/pr-merge.sh`）**：先 `TOPEMS_REQUIRED_CONTEXTS`，再读 ruleset
  （`repos/<repo>/rulesets` → `name == main-protect` → `.rules[].required_status_checks`），读不到才用回落清单
  （回落清单与平台一致，也是两条）。#2273 的教训：脚本比平台**宽**时，闸门过了仍会被合并 API 以
  `the base branch policy prohibits the merge` 拒。
- **改 required 的固定步骤**：先确认该 context 在 main 上出现过（`GET /commits/<sha>/check-runs`）→
  再 `PUT /rulesets/28758341`（body 只带 `bypass_actors`/`conditions`/`enforcement`/`name`/`rules`/`target`）→
  回读 `.rules[].required_status_checks` 并用 `node scripts/ci/check-merge-protection.mjs` 复验。需要 repo admin
  （本机 `topmap163` 无 admin，`paulwy` 有）。反序会让所有 PR 卡在「这条 check 在 main 上还从未出现」的窗口里。

---

## 提交规范

### Commit Message 格式

TOPEMS 使用 [Conventional Commits](https://www.conventionalcommits.org/) 规范，Commit Message 格式如下：

```
<type>(<scope>): <subject>

<body>

<footer>
```

### Type 类型

| 类型 | 说明 | 示例 |
|------|------|------|
| `feat` | 新功能 | `feat(auth): 添加用户注册功能` |
| `fix` | 修复 Bug | `fix(api): 修复用户列表查询分页错误` |
| `docs` | 文档更新 | `docs(readme): 更新安装说明` |
| `style` | 代码格式调整（不影响功能） | `style(frontend): 格式化代码` |
| `refactor` | 代码重构（不新增功能，不修复 Bug） | `refactor(backend): 重构用户服务` |
| `perf` | 性能优化 | `perf(api): 优化查询性能` |
| `test` | 测试相关 | `test(auth): 添加登录测试用例` |
| `build` | 构建系统或外部依赖变更 | `build(deps): 更新依赖版本` |
| `ci` | CI/CD 配置变更 | `ci(github): 更新 CI 工作流` |
| `chore` | 其他杂项 | `chore(git): 更新 .gitignore` |
| `revert` | 回滚提交 | `revert: 回滚上一次提交` |

### Scope 范围

Scope 表示变更影响的范围，可选值包括：

- `auth` - 认证授权
- `api` - API 接口
- `backend` - 后端
- `frontend` - 前端
- `database` - 数据库
- `ai` - AI 相关
- `erp` - ERP 模块
- `crm` - CRM 模块
- `hrm` - HRM 模块
- `finance` - 财务模块
- `wms` - 仓储模块
- `docs` - 文档
- `test` - 测试
- `ci` - CI/CD
- `deps` - 依赖
- `config` - 配置
- `security` - 安全
- `performance` - 性能

### Subject 主题

- 简短描述变更内容，不超过 50 个字符
- 使用祈使句（添加、修复、更新等）
- 末尾不加句号
- 首字母小写（除非是专有名词）

### Body 正文（可选）

- 详细描述变更内容，每行不超过 72 个字符
- 说明变更的原因和目的
- 如有必要，说明实现思路
- 与主题之间空一行

### Footer 页脚（可选）

- 关联 Issue：`Closes #123` 或 `Fixes #456`
- 破坏性变更：`BREAKING CHANGE: 描述`
- 致谢：`Co-authored-by: Name <email>`

### 提交示例

#### 简单提交

```bash
git commit -m "feat(auth): 添加用户注册功能"
```

#### 详细提交

```bash
git commit -m "feat(auth): 添加用户注册功能

实现用户注册接口，支持用户名、邮箱和密码注册。
注册时进行密码强度校验，并发送验证邮件。

Closes #123"
```

#### Bug 修复提交

```bash
git commit -m "fix(api): 修复用户列表查询分页错误

修复分页参数计算错误，当 page=1 时 offset 应为 0。
添加分页参数的边界检查。

Fixes #456"
```

#### 文档更新提交

```bash
git commit -m "docs(readme): 更新安装说明

补充 Docker 安装方式，更新依赖版本要求。"
```

### 提交频率和粒度

- **小步提交**：每个逻辑变更单独提交
- **原子提交**：一个提交只做一件事
- **可编译提交**：每个提交都应该能通过编译和测试
- **频繁提交**：不要积攒大量变更后才提交
- **合理拆分**：大的功能拆分成多个小提交

### 迁移文件与行尾（硬规则）

- **迁移版本号只能由脚本分配**：`bash scripts/migration/new.sh <slug>` 取「磁盘最大值 / 当前时间」的较大者并原子占位。手排时间戳必然撞号——2026-12-09 菜单回填与 #1124 撞在 `20261209230000`；2026-12-10 `20261210120000` 同时挂 `erp_consolidation_account_mapping` 与 `rls_form_tables`，靠改号 + 重生 checksums 才收场。
- **行尾固定 LF，清单只有一份**：哪些文件算「字节敏感」写在 `scripts/ci/eol-policy.json`，`scripts/ci/check-eol.mjs` 与 `scripts/dev/normalize-eol.py` 都读它。`.gitattributes` 是第二份表达，必须覆盖策略点名的每一类；`node scripts/ci/check-eol.mjs --policy-check` 用 `git check-attr` 逐条探针校验，少一条或写宽一条都判红——不靠「记得同步」。
- **本机已被写成 CRLF**：`python scripts/dev/normalize-eol.py --apply` 修工作区（Windows 上通常没有 `python3`）；`node scripts/ci/check-eol.mjs` 全仓巡检，pre-commit 的 `eol-normalized` 只查暂存增量，CI 的 `gate-static-lite` 再全仓兜底。全部判断都读**索引 blob**，不读工作区——`git add` 之后又编辑文件时，判工作区会放过真正要提交的内容。
- **别直接改 `.gitattributes` 就完事**：它是契约的一半。加一类文件要先改 `eol-policy.json`，再对齐 `.gitattributes`，两条门禁会告诉你有没有对不上。

---

## 工作流程

### 功能开发流程

```mermaid
graph LR
    A[从 develop 创建<br/>feature 分支] --> B[开发实现]
    B --> C[编写测试]
    C --> D[提交代码]
    D --> E[推送分支]
    E --> F[创建 Pull Request]
    F --> G[代码审查]
    G --> H{审查通过?}
    H -->|否| I[修改代码]
    I --> G
    H -->|是| J[CI 检查]
    J --> K{CI 通过?}
    K -->|否| L[修复问题]
    L --> J
    K -->|是| M[合并到 develop]
    M --> N[删除 feature 分支]
```

### 详细步骤

#### 1. 同步最新代码

```bash
# 切换到 develop 分支
git checkout develop

# 拉取最新代码
git pull origin develop
```

#### 2. 创建功能分支

```bash
# 创建并切换到功能分支
git checkout -b feat/your-feature-name

# 确认当前分支
git branch
```

#### 3. 开发实现

```bash
# 编写代码
# ...

# 查看变更
git status
git diff
```

#### 4. 编写测试

```bash
# 编写单元测试
# 编写集成测试
# 运行测试确保通过
cargo test          # 后端测试
pnpm run test       # 前端测试
```

#### 5. 提交代码

```bash
# 添加变更的文件
git add .

# 或添加特定文件
git add path/to/file.rs

# 提交代码（遵循提交规范）
git commit -m "feat(module): 简短描述"

# 查看提交历史
git log --oneline -10
```

#### 6. 推送分支

```bash
# 推送分支到远程仓库
git push origin feat/your-feature-name

# 第一次推送时设置上游分支
git push -u origin feat/your-feature-name
```

#### 7. 创建 Pull Request

在 GitHub 上创建 Pull Request：
- 源分支：`feat/your-feature-name`
- 目标分支：`develop`
- 填写 PR 标题和描述
- 关联相关 Issue
- 添加合适的标签（Label）
- 请求代码审查（Reviewer）

#### 8. 代码审查

- 等待审查者审查代码
- 根据审查意见修改代码
- 修改后推送更新，PR 会自动更新
- 审查通过后，等待合并

#### 9. 合并代码

审查通过且 CI 检查通过后：
- 合并方式推荐使用 `Squash and merge`（压缩合并）
- 合并后删除 feature 分支

**合并必须过闸门**，不要直接 `gh pr merge`：

```bash
scripts/pr-merge.sh <PR号>              # 审批闸 + CI 闸都过才 squash 合并
scripts/pr-merge.sh <PR号> --check-only # 只看结论，不合并
scripts/pr-merge.sh <PR号> --require-ci # 不接受本地替代：CI 没跑完就拒绝
scripts/pr-merge.sh <PR号> --ci-state   # 只输出 CI 判定：state=green|red|pending|cancelled|empty|incomplete|error
scripts/pr-merge.sh 0 --selftest        # 判据自证：14 条夹具（9 条 CI 判定 + 5 条放行门禁）
node scripts/ci/check-merge-protection.mjs  # 核对 main 的保护没被放松（需 admin 身份的 token）
```

- **默认只认 `state=green`**。非绿态（`pending` / `cancelled` / `empty`）不再自动改跑本地门禁——2026-12-12 之前是那样，结果 `#1535`、`#1553` 在 `ci-fast` 没出结论时被合进 main，连红两轮。
- 要拿本地门禁替代，必须显式 `--allow-local-gates`，且该 head 最近一条 check-run 已满 60 分钟（`TOPEMS_LOCAL_GATE_MINUTES` 可调，见上面的「唯一例外」）。合并成功后脚本自动在 PR 留逐条门禁与结果的评论——没有这条评论的合并，事后无法区分「等过」和「跳过」。
- **保护侧硬门**：main 的 `enforce_admins=true`。admin 身份也不能用 `gh pr merge --admin` 绕过红 check；`--admin` 紧急放行改成「临时关闭 `enforce_admins` → 合并 → 无论成败恢复」，并强制写放行台账。设置本身由 `scripts/ci/check-merge-protection.mjs` 核对（required 含 `ci-fast`、`enforce_admins=true`、审批数 ≥1、CODEOWNERS、必须解决评论、禁强推），改 `pr-merge.sh` 时 `preflight` 会顺手跑一遍。

- 审批闸：从未有 APPROVED（零审批）；任一评审人的最新结论仍是 CHANGES_REQUESTED；审批人是作者本人，或（将来别名集登记同人账号后）与作者同属同人别名集——均视为自审自合，拒绝合并。当前四账号皆独立，别名集为空，作者之外的批准即独立评审（见 CODEOWNERS 归属约定）。
- CI 闸：**只有 `state=green` 才自动合并**。head 上出现失败检查 → 拒绝；仍停在 queued/pending/cancelled（runner 掉线、并发组掐轮）→ 视为「未判定」，本轮不合并，下一轮重判；不允许在没有结论的情况下裸合，也不允许拿本地等价门禁替代 CI 结论（见下面的唯一例外）。
- **`cancelled` 是「未判定」，不是「红」**：runner 掉线/重启、或并发组掐掉整轮时，该轮全部 job 都记成 `cancelled`，`gh pr checks` 把它显示成 `fail`。按红处理会把同一 head sha 永久钉在「已判不合入」，重试也没用（2026-12-11 #1364 就这么躺了 6 小时）。自动化不要解析 `gh pr checks` 文本，直接读 `--ci-state` 的 `state=` 字段；`cancelled` 与 `pending` 同级处理：都算「未判定」，本轮只记「等 CI」，不批准、不合并，也不用本地门禁替代放行——按绿放行等于无 CI 合入，按红处理等于永久钉死，两头都错。
- 只有 `state=red` 才允许记「不合入」结论；`state=error` 是状态未知，同样不合入并在 PR 留评论。`cancelled`/`pending`/`empty` 属环境未判定，不得进入「同 sha 不重复处理」的去重，下一轮必须重判。
- **唯一例外：同一 head sha 连续两轮（间隔 ≥60 分钟）仍是 `pending`/`cancelled`/`empty`**，且本地等价门禁全绿、改动不命中上面「不接受替代」的路径时，才可以合并，并必须在 PR 留一条评论写明「CI 排队超 60 分钟 + 逐条门禁命令与结果」。没有这条评论的合并，事后无法区分「等过」和「跳过」。
- **`actions/checkout` 的 `upload-pack: not our ref <sha>` / `Proxy CONNECT aborted` 也是「未判定」**：base 分支一有新合并，GitHub 会重建 `refs/pull/N/merge`，job 排队久了开跑那一刻手上还是旧 sha，checkout 直接失败、一行代码都没跑（2026-12-11 #1438 三次重复命中）。这种红不是代码问题，别记进「不合入」；处置是 `git rebase origin/main` 推一轮让 run 重开，或按上面的 60 分钟例外处理并在 PR 写明「CI 未实际执行」。
- 需要保留合并权时给 PR 打 `hold-merge`：守望只审查 + 评论，不批准、不合并。
- **`error` 不等于 `empty`**：`gh api` 取 check-run 失败（网络/鉴权）或返回非 JSON 时判 `error`，直接拒绝合并——「不知道有没有检查」不能当「确实没有检查」去走本地替代。`--ci-state` 的输出带 `source=api|fixture|api-error|…`，夹具结果看得见。
- `--ci-state` 退出码恒 0（red/error 都是 0）：判定只能读 `state=` 字段，不要拿退出码当结论。
- 本地等价门禁的覆盖面是有边界的：只对 `docs/`、`database` 迁移台账、`apps/web/src/i18n/`、`svc|lib` 的 Rust 源码生效。触及业务前端、`packages/`、`scripts/`、`.github/`、`Cargo.toml` 等路径的 PR 一律拒绝替代——这些只有 CI 能给出结论。
- 本地门禁在 `git worktree add` 出来的干净 head 上执行，不跑评审人的工作区；迁移类门禁需要带 PyYAML 的 python，可用 `TOPEMS_PYTHON` 指定解释器。
- 确属基础设施阻塞（例如 mac/linux required checks 无 runner 可用）时才允许紧急放行，且必须同时满足三道闸：
  1. `TOPEMS_MERGE_BYPASS="原因（≥10 字）"`；
  2. `TOPEMS_ALLOW_RULESET_BYPASS=1` —— 规则集豁免通路默认关闭，`--admin` 现在要临时加回 `main-protect` 的 `bypass_actors`，只有显式开这条通路才放行；
  3. **PR 作者 ≠ 当前 token 用户** —— 脚本用 `gh api user` 与 PR author 比对，自己作者的 PR 一律拒绝放行（#2005/#2006 零审批就是这条路走出来的）。

  放行会写一行到 `docs/audit/2026-12/2026-12-09-merge-bypass-ledger.md`；合并成功后脚本自动把这行的「待补」换成真实 merge commit，仍需人工提交该文件，否则等于没有留痕。
- 规则集豁免的写回语义：`on` 前先取 `bypass_actors` 快照，`off` 时**写回快照**而不是 `[]`；原值非空（例如将来加了 Team/DeployKey 豁免）时 `on` 直接拒绝，避免叠加或误清。PUT body 按白名单构造（`name/target/enforcement/conditions/rules/bypass_actors`），不要用 `del` 黑名单 —— GitHub GET 会带 `_links`/`node_id` 等只读字段，漏一个就 422。这些判据由 `pr-merge.sh --selftest` 的「规则集通路 5 条」反证。
- 放行是例外而非常态；同一个原因连续出现三次，先修 runner 或收敛 required checks，不要继续放行。

#### 10. 清理本地分支

```bash
# 切换到 develop
git checkout develop

# 拉取最新代码
git pull origin develop

# 删除本地 feature 分支
git branch -d feat/your-feature-name

# 如果分支未合并，强制删除
git branch -D feat/your-feature-name
```

### Bug 修复流程

Bug 修复流程与功能开发流程类似，但分支命名使用 `fix/` 前缀：

```bash
# 1. 从 develop 创建修复分支
git checkout develop
git pull origin develop
git checkout -b fix/your-bug-description

# 2. 修复 Bug
# ...

# 3. 提交代码
git add .
git commit -m "fix(module): 修复 Bug 描述"

# 4. 推送并创建 PR
git push origin fix/your-bug-description
# 在 GitHub 上创建 PR 到 develop
```

### 紧急修复流程（Hotfix）

生产环境紧急修复需要从 `main` 分支创建：

```bash
# 1. 从 main 创建 hotfix 分支
git checkout main
git pull origin main
git checkout -b hotfix/your-critical-fix

# 2. 修复问题
# ...

# 3. 提交代码
git add .
git commit -m "fix(security): 修复紧急安全漏洞"

# 4. 推送并创建 PR
git push origin hotfix/your-critical-fix
# 创建 PR 到 main（紧急修复可快速审查和合并）

# 5. 合并到 main 后，同步到 develop
git checkout develop
git pull origin develop
git merge main
git push origin develop

# 6. 发布新版本
# 参考发布流程
```

---

## 代码审查

### 审查清单

审查者应检查以下内容：

#### 功能正确性

- [ ] 代码实现了预期的功能
- [ ] 边界条件已处理
- [ ] 错误处理完善
- [ ] 没有明显的逻辑错误

#### 代码质量

- [ ] 代码符合项目规范
- [ ] 命名清晰、有意义
- [ ] 函数/类职责单一
- [ ] 没有重复代码
- [ ] 注释充分且准确
- [ ] 代码简洁，没有冗余

#### 性能

- [ ] 没有明显的性能问题
- [ ] 数据库查询已优化
- [ ] 没有 N+1 查询问题
- [ ] 缓存使用合理
- [ ] 没有内存泄漏风险

#### 安全性

- [ ] 没有 SQL 注入风险
- [ ] 没有 XSS 风险
- [ ] 输入验证完善
- [ ] 敏感数据已加密
- [ ] 权限控制正确
- [ ] 没有硬编码的密钥或密码

#### 测试

- [ ] 测试覆盖了主要功能
- [ ] 测试用例命名清晰
- [ ] 测试可以独立运行
- [ ] 没有 flaky test
- [ ] 新增功能有对应的测试

#### 文档

- [ ] 公共 API 有文档注释
- [ ] 复杂逻辑有说明
- [ ] README 或相关文档已更新
- [ ] 变更日志已更新（如需要）

### CODEOWNERS 归属约定

`main` 保护同时开了 `Require review from Code Owners` 与 `Require approval of the most recent reviewable push`，因此**每条 CODEOWNERS pattern 至少要有 2 个不同 owner**：

- 作者本人的 approve 既不算 `required_approving_review_count`，也不算 code-owner 复审。某条路径只有 1 个 owner 时，一旦该作者就是 PR 作者，这条 PR 结构上永远合不进去（#1234、#1236 都撞在这里）。
- CODEOWNERS 为扁平互审：全仓一条兜底 `*`，列四个集外独立复审人 `@hbtykj @topmap163 @paulwy @sqchc2`；兜底必须 ≥2 个不同 handle——单人兜底会让作者自批后结构上凑不齐 code-owner 复审（回归断言见 `scripts/ci/check-codeowners-paths.mjs`）。
- 生产执行类脚本（`scripts/ops/`）的风险在「被执行」而非「被改」：合并前由非作者一侧给出证据（`bash -n`、`shellcheck`、目标脚本只读试跑或 `--dry-run` 输出），缺证据直接 request changes。
- 推送身份与作者一致：`paulwy` 作者的分支必须以 `paulwy` 身份推送，否则最近一次 push 的审批要求会让「作者」与「最后推送者」互锁。
- **四个账号均为独立自然人（2026-12-23 owner 拍板）**：`paulwy`（xingzhai，库所有人 / 第一人，admin）、`topmap163`（air，topmap@163.com）、`hbtykj`（runner 8 台）、`sqchc2`（CHI 个人机），互不为同人，各自的批准都是独立评审。`topmap163` 与 `paulwy` 的凭证层分离可远程核验：SSH 公钥指纹、提交邮箱、git 署名、账号注册时间均不重合（指纹比对台账见仓外运维台账，不入库）；背后自然人独立由 owner 拍板背书。脚本里的别名集 `SELF_ALIAS` 当前为空；「集内互批不计」的机制保留，将来确有同人双账号时再用 `TOPEMS_SELF_ACCOUNTS` 登记。作者本人自批由 `SELF_APPROVE` 单独拦截，与别名集无关。
- **独立评审人 = 上述四账号中作者与推送者之外的任一方**。CODEOWNERS 扁平互审，不按前后端 / 路径细分：兜底复审人为 `@hbtykj @topmap163 @paulwy @sqchc2`（`@paulwy` 于 2026-12-24 按 K84 审批通路入列，`@sqchc2` 于 2027-01-02 入列），任何路径改动由这四人中作者之外的一方批准（见 `.github/CODEOWNERS`）。涉及生产执行类脚本（`scripts/ops/`、`scripts/release/`）、发布 / 重启 / 数据库变更的改动，必须经 code owner 批准；作者自批不构成复核。
- **角色权限口径（2026-12-23 拍板）**：`topmap163` 为 `write` 并已列入 CODEOWNERS 兜底复审人（与 `hbtykj` 并列）；不升 admin。CODEOWNERS owner 是「谁必须批」的复审责任位，与代码认领分工解耦；`write` 已覆盖独立审批所需权限。admin 涉及仓库设置 / 角色 / 规则集治理，属人工决策，不在仓内脚本或 PR 里自主提升；`enforce_admins=true` 下 admin 也不能绕过 main 保护。`paulwy`（admin）2026-12-24 起进兜底：hbtykj 作者的 PR 只剩 topmap163 一人可批，而 `pr-merge.sh` 闸门 B 拒绝自审自合，不引入第二审批身份就会结构性卡死（K84）；`require_code_owner_review` 仍要求非作者的 code owner 批，故自审张力由「非作者」条件约束，不靠排除 owner；`sqchc2` 2027-01-02 起同样进兜底（四账号本就按「独立自然人」口径，其批准本就是独立评审；三人集在 `paulwy` 无批权时仍只剩 `hbtykj` 一个可批点），其前端车道守望仍由 label / `scripts/pr-web-lane.sh` 承担，与复审责任位解耦。
- **P2-1 分工（路径 owner 校验）**：合并前的硬闸仍是平台 ruleset `require_code_owner_review`；`pr-merge.sh` 只判独立评审存在性，不做「批准人 ∩ 变更路径 owner」交集（合并前多一道脚本闸门会与 ruleset 重复判定，且单 owner 豁免路径必然误判）。
- **合并后审计补交集（2026-12-24 follow-up）**：`merge-audit.yml` 逐路径断言「变更路径 owner ∩ 独立批准人 ≠ ∅」，判据实现在 `scripts/ci/check-codeowners-paths.mjs` 的 `judgeApprovers()`（`--approvers` 模式），**pattern 语义全仓只有那一份**，workflow 用 sparse checkout 取脚本后 `node … --json` 调用，不复刻解析——判据同源，就不会出现「两套实现各判各的」。单 owner 且命中 `SINGLE_OWNER_EXEMPT` 的路径只记一行 exempt，由 §bypass 双锁 + 台账覆盖，不重复拦。原因：只判「有人批」时，「前端 owner 批后端 / 运维 / `.github` 改动」在审计里合规、ruleset 那边也因为 owner 集合确实含这个人而放行，两处都不报。
- **门禁真实执行（同日）**：`check-codeowners-paths.mjs` 此前只有 `--selftest`（Gate ST）与 lefthook pre-push（`--no-verify` 可绕），CI 里从未真实跑过；现在 `ci.yml` 的 `gate-static-lite` 每次 PR 跑一次无参真实断言并计入「汇总判定」，门禁红在 PR 页面可见。顺带修一处口径漂移：`2b08e683` 把 `@paulwy` 加入兜底（K84 审批通路：hbtykj 作者的 PR 只剩 topmap163 一人可批，而 `pr-merge.sh` 闸门 B 拒绝自审自合）后，脚本的 `EXPECTED_OWNERS` 仍是两人集，真实跑会报 17 条漂移；本单把期望集合对齐为 `@hbtykj @topmap163 @paulwy`。
- 切换身份的封装 `topems-push-as-author <branch>` **只在装有 `paulwy` 私钥的机器上可用**，不要假设每台机器都有。它没有进仓库 `scripts/`，是机器级命令：先 `type topems-push-as-author` 确认，报 not found 就说明本机没装。
- 本机 `air` 只有 `topmap163` 私钥（见 `AGENTS.md` 环境前提），没有 `paulwy` 私钥，所以本机**无法**以 `paulwy` 身份推送。口径是：在 `air` 上提交与推送都用 `topmap163`（`git log -1 --format='%an <%ae>'` 自查署名）；接手别人的 `paulwy` 分支时，要么换到有该私钥的机器上推，要么先确认 PR 作者与最后推送者已同为人，别在本机硬推。

### 审查意见格式

审查意见应清晰、具体、有建设性：

**好的审查意见：**
```
**问题**：用户密码没有进行强度校验。

**建议**：添加密码强度校验，要求至少 8 个字符，包含大小写字母和数字。

**位置**：backend/src/auth/service.rs:45
```

**不好的审查意见：**
```
这里有问题。
```

### 审查级别

- **Request changes**：必须修改才能合并
- **Comment**：建议修改，可以讨论
- **Approve**：同意合并

### 阻断性意见必须可落点

`Request changes` 会直接把 PR 卡成 `CHANGES_REQUESTED`，因此**只有能指出具体阻断点时才用它**；说不清落点的意见一律用 `Comment`。一条合格的阻断点必须三件齐全：

```
问题：rerun 前没先确认其余失败 job 是不是代码类红
位置：scripts/ci/rerun-infra-failures.py:144-152
要求：每个失败 job 都必须命中 infra 特征才 rerun；补一条「同 run 混红 → 不重跑」夹具
```

只有「这里有问题」「建议再想想」这类意见时，用 `Comment`——否则作者无法判断改到什么程度才算改完，评审会在「改一版问一次」之间空转。

作者复核时按清单**逐条回证据**，不回「已修」：

- 改到了哪一行、哪个函数；
- 新增或修改了哪个反证夹具（夹具名要能被 `grep` 到）；
- 本地自证输出（如 `SELFTEST_OK 18/18`）；
- 对评审新提出、作者不认同的判断，写明分歧点与理由，不沉默改。

### CHANGES_REQUESTED 的撤回路径

- **只有提出者能撤回**：作者本人、以及与本 PR 无关的第三方都不能替评审撤回评论级裁决；合并被卡住时不要去找「有没有办法绕过」，去找提出者。
- `dismiss_stale_reviews_on_push` 生效时，推新提交会把旧裁决（含 `CHANGES_REQUESTED`）置为 `DISMISSED`（2027-01-02 #2743 实测：`dd19312112` 之后 hbtykj 的变更请求变为 `DISMISSED`、`reviewDecision` 转 `APPROVED`）。**不要把这条当撤回手段**：它会让评审痕迹看起来像被自动洗掉，团队仍应显式 re-review 并留下结论；作者也不应靠「再推一个空提交」来解卡。
- 管理员可以用 API `PUT /repos/{owner}/{repo}/pulls/{n}/reviews/{id}/dismissals` 强制作废裁决，但这是留审计痕迹的兜底，只在「阻断点已闭环、提出者长期不在线」时使用，用前必须在 PR 上写明理由。
- 作者不能批自己的 PR（平台硬规则）。合法路径只有两条：提出者撤回后由他人批准，或由另一位有权限的成员直接批准；`author == approver` 一定不成立，用第二个账号批也不改变这条。

### 合并判据与「绿即合」自动化

main 的 required 由 ruleset `main-protect` 定义：`ci-fast` + `Heavy Verdict · 长跑汇总`。自动合并（定时任务「PR 绿即合」）只在这几条同时成立时动手：

1. `reviewDecision = APPROVED`，且 `mergeStateStatus` 不是 `DIRTY`；
2. 当前 head 的 check-runs 没有未完成项，`ci-fast` 与 `Heavy Verdict · 长跑汇总` 均为 `success`；
3. 没有任何 `failure` / `timed_out`（`cancelled` 与 `skipped` 不算失败——同一 sha 的第二条 run 被并发取消是常态，按红处理会误跳过）；
4. 同名检查按 `started_at` 取最新一轮，否则旧 attempt 的 failure 会被算进来。

合并通路唯一：`bash scripts/pr-merge.sh <PR> --squash --require-ci`。禁止 `gh pr merge` 直连、禁止 `--admin` 或任何 bypass 开关。

### 审查响应

被审查者应：
- 认真阅读每条审查意见
- 对每条意见进行回复（已修改、同意、不同意并说明原因）
- 及时修改代码并推送更新
- 不要因为审查意见而产生负面情绪
- 审查是为了提高代码质量，不是针对个人

---

## 发布流程

### 版本号规范

TOPEMS 使用语义化版本号（Semantic Versioning）：

```
主版本号.次版本号.修订号
```

- **主版本号（Major）**：不兼容的 API 变更
- **次版本号（Minor）**：向下兼容的功能性新增
- **修订号（Patch）**：向下兼容的问题修正

示例：
- `1.0.0` - 首个正式版本
- `1.0.1` - Bug 修复
- `1.1.0` - 新增功能
- `2.0.0` - 重大变更，不兼容

### 发布步骤

#### 1. 准备发布

```bash
# 切换到 develop 分支
git checkout develop
git pull origin develop

# 创建发布分支
git checkout -b release/v1.1.0
```

#### 2. 更新版本号

更新以下文件中的版本号：
- `package.json`（前端）
- `Cargo.toml`（后端）
- `README.md`
- `CHANGELOG.md`

```bash
# 示例：更新 package.json
# "version": "1.0.0" → "version": "1.1.0"
```

#### 3. 更新变更日志

在 `CHANGELOG.md` 中添加新版本的变更记录：

```markdown
## [1.1.0] - 2026-08-28

### 新增
- 用户注册功能
- 密码重置功能
- 新的仪表盘设计

### 修复
- 修复登录页面布局问题
- 修复 API 分页错误

### 性能
- 优化用户列表查询性能
```

#### 4. 提交并推送

```bash
git add .
git commit -m "chore(release): 发布 v1.1.0"
git push origin release/v1.1.0
```

#### 5. 创建 PR 到 main

在 GitHub 上创建 PR：
- 源分支：`release/v1.1.0`
- 目标分支：`main`
- 标题：`Release v1.1.0`
- 描述：包含变更摘要

#### 6. 审查和合并

- 进行最终审查
- 运行完整的测试套件
- 确认所有 CI 检查通过
- 合并到 main

#### 7. 创建发布标签

```bash
# 切换到 main
git checkout main
git pull origin main

# 创建标签
git tag -a v1.1.0 -m "Release v1.1.0"

# 推送标签
git push origin v1.1.0
```

#### 8. 在 GitHub 上创建发布

在 GitHub Releases 页面创建发布：
- 标签：`v1.1.0`
- 标题：`v1.1.0`
- 描述：变更日志内容
- 上传构建产物（如需要）

#### 9. 同步到 develop

```bash
# 切换到 develop
git checkout develop

# 合并 main
git merge main

# 推送
git push origin develop
```

#### 10. 清理发布分支

```bash
# 删除本地发布分支
git branch -d release/v1.1.0

# 删除远程发布分支
git push origin --delete release/v1.1.0
```

### 紧急修复发布（Hotfix）

```bash
# 1. 从 main 创建 hotfix 分支
git checkout main
git pull origin main
git checkout -b hotfix/v1.1.1

# 2. 修复问题并更新版本号
# ...

# 3. 提交
git add .
git commit -m "fix(security): 修复紧急安全漏洞"
git push origin hotfix/v1.1.1

# 4. 创建 PR 到 main，快速审查合并
# ...

# 5. 创建标签并发布
git checkout main
git pull origin main
git tag -a v1.1.1 -m "Hotfix v1.1.1"
git push origin v1.1.1

# 6. 同步到 develop
git checkout develop
git merge main
git push origin develop
```

---

## 常见操作

### 查看状态和历史

```bash
# 查看工作区状态
git status

# 查看提交历史
git log

# 查看美化的提交历史
git log --oneline --graph --all --decorate

# 查看最近 10 条提交
git log --oneline -10

# 查看某个文件的修改历史
git log -- path/to/file

# 查看某次提交的详细信息
git show <commit-hash>

# 查看分支列表
git branch -a

# 查看远程仓库
git remote -v
```

### 撤销和修改

```bash
# 撤销工作区的修改（未暂存）
git checkout -- path/to/file
# 或
git restore path/to/file

# 撤销暂存（已 add 但未 commit）
git reset HEAD path/to/file
# 或
git restore --staged path/to/file

# 修改最近一次提交（未推送）
git commit --amend

# 撤销最近一次提交（保留修改）
git reset --soft HEAD~1

# 撤销最近一次提交（丢弃修改）
git reset --hard HEAD~1

# 回滚到某次提交（创建新提交）
git revert <commit-hash>
```

### 分支操作

```bash
# 创建并切换到新分支
git checkout -b new-branch

# 切换分支
git checkout branch-name

# 重命名分支
git branch -m old-name new-name

# 删除本地分支
git branch -d branch-name

# 强制删除本地分支
git branch -D branch-name

# 删除远程分支
git push origin --delete branch-name

# 合并分支
git merge branch-name

# 使用 rebase 合并
git rebase branch-name

# 中止 rebase
git rebase --abort

# 继续 rebase（解决冲突后）
git rebase --continue
```

### 共享工作区：主仓只读，改动一律进独立 worktree（2027-01-02）

`/Users/air/TOPEMS` 会被多台机器上的多个 agent 会话同时使用。2027-01-02 实测两次险情：

- 一条会话在合并 #2682 后收尾，跑 `git checkout -- .` 丢掉本地重复改动；同一时刻另一条会话已把该目录的
  HEAD 切到 `ci/infra-rerun-on-failure-20270102`。两次只要重叠几秒，丢的就是别人未提交的改动
  （事后只能对 reflog 逐条取证才排除）。
- 另一条会话按工作区文件判断「CODEOWNERS 改动没合进去」，实际 `origin/main` 早已包含该提交——主仓 HEAD
  挂在别人的分支上，工作区内容根本不代表 main。

规则：

| 禁止在主仓做的事 | 替代做法 |
|---|---|
| `git checkout` / `switch <branch>` | 每个任务 `git worktree add ~/.cache/<name> -b <branch> origin/main` |
| `git checkout -- .` / `git reset --hard` / `git stash` | 只在自己的 worktree 里做；主仓的脏文件先查明归属再动 |
| 用工作区文件判断「合没合进 main」 | `git show origin/main:<path>` / `git log --oneline -1 origin/main` / `gh pr view <n>` |
| `git worktree remove --force` | 先 `git status` 确认干净；`--force` 只用于自己建的那份 |

收尾顺序固定：**先 push，再依赖本地目录**（worktree 随时可能被删，未推送的东西删了就没了）；
任务合并后 `git worktree remove <path>`，不要 `rm -rf`。

取证落点：可疑时先看 `git reflog show --date=iso refs/heads/<branch>`——`--ff-only` 的快进记
`Fast-forward`，`reset: moving to FETCH_HEAD` 只可能来自 `git reset`，两种条目的归属不会混。

### 暂存操作（Stash）

```bash
# 暂存当前修改
git stash

# 暂存并添加描述
git stash save "描述信息"

# 查看暂存列表
git stash list

# 应用最近的暂存
git stash apply

# 应用并删除最近的暂存
git stash pop

# 删除最近的暂存
git stash drop

# 清空所有暂存
git stash clear
```

### 冲突解决

```bash
# 合并时发生冲突
# 1. 查看冲突文件
git status

# 2. 编辑冲突文件，解决冲突
# 冲突标记：
# <<<<<<< HEAD
# 当前分支的内容
# =======
# 合并分支的内容
# >>>>>>> branch-name

# 3. 标记为已解决
git add path/to/conflict-file

# 4. 继续合并
git commit

# 或中止合并
git merge --abort
```

#### 三个必冲突的生成物/追加物

这三处冲突**不是**「谁写错了」，是文件形态决定的，按下面处理，不要手工抠 `<<<<<<<`：

**`docs/api/openapi.json`** —— `openapi-gen` 生成的单行 JSON。任何两个加端点的 PR 都会整文件冲突，块内是 2.5MB 不可读内容。按三方语义合并，再跑覆盖门禁复验：

```bash
python3 scripts/ci/merge-openapi-conflict.py     # 逐 path/operation 取「只有一侧改」的那侧
node scripts/ci/check-openapi-coverage.cjs      # 必须 PASS：missing/extra 均不超出基线
git add docs/api/openapi.json
```

脚本打印 `真冲突点 = N`：为 0 才能 `git add`；非 0 说明两侧改了同一处注解，只能重新生成（`bash scripts/ci/regen-derived.sh --with-openapi`）再比较，不能硬合并。

**`docs/audit/**/遗留问题总清单*.md`** —— 只追加的清单，所有人都在文末加一节。`.gitattributes` 已挂 `merge=union`（两侧新增行都保留），正常情况下不会再报冲突；如果仍然报了，说明两侧改了同一段**既有**内容，那要人工判断保留哪边。

**`docs/audit/README.md` / `docs/quality/README.md`** —— 索引文件，由 `scripts/generate-docs-index.mjs` 生成（文件头写着「勿手改」）。加一份审计报告就会改它，所以两个带审计报告的 PR 必冲突。不要手工合并条目，直接重生：

```bash
node scripts/generate-docs-index.mjs   # 会覆盖两个 README，条目取磁盘真实文件
git add docs/audit/README.md docs/quality/README.md
```

### 同步上游仓库

```bash
# 添加上游仓库（如果是 Fork）
git remote add upstream https://github.com/topems/TOPEMS.git

# 获取上游更新
git fetch upstream

# 合并上游更新到当前分支
git merge upstream/develop

# 或使用 rebase
git rebase upstream/develop

# 推送到自己的仓库
git push origin develop
```

---

## 最佳实践

### 提交最佳实践

1. **小步提交**：每个提交只包含一个逻辑变更
2. **原子提交**：一个提交做一件事，不要混合不相关的变更
3. **可编译提交**：每个提交都应该能通过编译和测试
4. **清晰的提交信息**：使用 Conventional Commits 规范
5. **频繁提交**：不要积攒大量变更
6. **提交前检查**：提交前运行测试和代码检查

### 分支最佳实践

1. **从最新代码创建分支**：创建分支前先同步最新代码
2. **短生命周期分支**：功能分支不要存在太久
3. **定期同步**：定期将 develop 合并到 feature 分支
4. **清晰的分支命名**：使用规范的分支命名
5. **及时删除**：合并后及时删除已合并的分支
6. **保护主分支**：main 和 develop 分支受到保护

### 协作最佳实践

1. **及时沟通**：开始大的变更前先和团队沟通
2. **创建 Issue**：大的功能或 Bug 先创建 Issue 讨论
3. **小 PR**：Pull Request 不要太大，便于审查
4. **及时审查**：及时响应代码审查请求
5. **尊重审查意见**：认真对待审查意见
6. **保持 PR 更新**：定期同步基础分支，避免冲突

### 安全最佳实践

1. **不要提交敏感信息**：不要提交密码、密钥、Token 等
2. **使用 .gitignore**：正确配置 .gitignore 文件
3. **审查敏感信息**：提交前检查是否包含敏感信息
4. **使用环境变量**：敏感配置使用环境变量
5. **密钥轮换**：如果不慎提交了密钥，立即轮换
6. **Git 历史清理**：必要时清理 Git 历史中的敏感信息

---

## 常见问题

### Q1: 如何撤销已经推送的提交？

A: 使用 `git revert` 创建新的回滚提交（推荐），或使用 `git reset --hard` + `git push --force`（危险，仅在自己的分支上使用）。

```bash
# 推荐：创建回滚提交
git revert <commit-hash>
git push origin branch-name

# 危险：强制覆盖（仅在自己的分支上）
git reset --hard HEAD~1
git push --force-with-lease origin branch-name
```

### Q2: 如何修改已经推送的提交信息？

A: 使用 `git commit --amend` 修改，然后强制推送（仅在自己的分支上）。

```bash
git commit --amend
git push --force-with-lease origin branch-name
```

### Q3: 如何合并多个提交为一个？

A: 使用交互式 rebase。

```bash
# 合并最近 3 个提交
git rebase -i HEAD~3

# 在编辑器中，将第一个提交保留为 pick，其他改为 squash
# pick abc123 第一个提交
# squash def456 第二个提交
# squash ghi789 第三个提交

# 保存并退出，编辑合并后的提交信息
# 然后强制推送
git push --force-with-lease origin branch-name
```

### Q4: 如何暂存当前修改去处理其他事情？

A: 使用 `git stash`。

```bash
# 暂存当前修改
git stash save "正在开发的功能"

# 处理其他事情...

# 恢复暂存的修改
git stash pop
```

### Q5: 如何查看某个文件的修改历史？

A: 使用 `git log` 和 `git show`。

```bash
# 查看文件的修改历史
git log -- path/to/file

# 查看某次提交中该文件的变更
git show <commit-hash> -- path/to/file

# 查看文件的每一行是谁最后修改的（逐行追溯）
git blame path/to/file
```

### Q6: 如何解决合并冲突？

A: 按照以下步骤解决冲突。

```bash
# 1. 查看冲突文件
git status

# 2. 编辑冲突文件，找到冲突标记
# <<<<<<< HEAD
# 当前分支的内容
# =======
# 合并分支的内容
# >>>>>>> branch-name

# 3. 手动编辑，保留正确的内容，删除冲突标记

# 4. 标记为已解决
git add path/to/conflict-file

# 5. 完成合并
git commit
```

### Q7: 如何从其他分支获取某个文件？

A: 使用 `git checkout` 或 `git restore`。

```bash
# 从其他分支获取文件
git checkout other-branch -- path/to/file

# 或使用 restore
git restore --source other-branch -- path/to/file
```

### Q8: 如何清理已合并的本地分支？

A: 使用以下命令。

```bash
# 查看已合并的分支
git branch --merged

# 删除已合并的分支（除了 main 和 develop）
git branch --merged | grep -v "\*" | grep -v "main" | grep -v "develop" | xargs -n 1 git branch -d
```

### Q9: 如何配置 Git 记住凭据？

A: 使用凭据存储。

```bash
# 缓存凭据（默认 15 分钟）
git config --global credential.helper cache

# 设置缓存时间（1 小时）
git config --global credential.helper 'cache --timeout=3600'

# 永久存储（明文存储，仅在安全环境使用）
git config --global credential.helper store
```

### Q10: 如何忽略已经跟踪的文件？

A: 使用 `git rm --cached`。

```bash
# 从 Git 跟踪中移除文件，但保留本地文件
git rm --cached path/to/file

# 将文件添加到 .gitignore
echo "path/to/file" >> .gitignore

# 提交
git add .gitignore
git commit -m "chore: 停止跟踪文件"
```

---

## 参考资源

- [Git 官方文档](https://git-scm.com/doc)
- [Pro Git 书籍](https://git-scm.com/book/zh/v2)
- [Conventional Commits](https://www.conventionalcommits.org/)
- [Semantic Versioning](https://semver.org/lang/zh-CN/)
- [GitHub Flow](https://docs.github.com/en/get-started/quickstart/github-flow)
- [Git Flow](https://nvie.com/posts/a-successful-git-branching-model/)

---

*本文档最后更新：2026-08-28*
*Git 工作流会根据团队实践持续优化，请关注最新版本。*
