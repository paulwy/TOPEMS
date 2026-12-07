# CI 触发面收口（docker-build / storybook-docs）— 2026-12-07

## 背景

#338 落「降压 A 方案」后，main 每条 push 的扇出从 ≈60 job 收到 27（CI 20 + Docker Build 4 +
Storybook 1 + Secret Scan 2）。剩下的两块浪费不在矩阵大小，而在**触发面**：

- **Docker Build**：`push main` 无任何路径过滤，任何 push（含纯文档提交）都会创建一条 run。
- **Storybook Docs**：触发路径是 `apps/web/src/**` 全目录，等于任何前端改动（api、hooks、
  pages、i18n、样式、测试）都在 main 上重建并重新发布一次文档站。

## 先核清的两个事实（避免按直觉改错）

1. **Docker Build 已不在 PR 上触发**（2026-12-05 方向 A 已移除）。且 `changes` job 里的
   `dorny/paths-filter` 带 `if: github.event_name == 'push'`，即 PR 上 `include_json` 恒为空、
   镜像 job 全部 skipped —— 即使把 PR 触发加回来也只是多一个必然空转的 run。
2. **镜像运行阶段只含二进制与迁移**：`deploy/docker/Dockerfile.server` 运行时 stage 只
   `COPY --from=builder` 二进制 + `database/migrations/`；`Dockerfile.service` 同理。
   `apps/**` 只在 build stage 被 COPY，不进入产物（`grep include_str! | apps/` 命中 0，
   `build.rs` 无 apps 引用）。因此前端/文档/E2E/脚本/K8s 清单的变更不会改变镜像内容。

## 改动

**`.github/workflows/docker-build.yml`** — `push` 增加 `paths-ignore`：

```
**.md / docs/** / apps/** / packages/** / tests/** / scripts/**
k8s/** / deploy/k8s/** / pnpm-lock.yaml / package.json
.github/ISSUE_TEMPLATE/** / .github/dependabot.yml
```

选 `paths-ignore` 而不是 `paths` 白名单的理由：本块与 `tags: ['v*']` 共用同一组过滤键，
白名单漏一项会让某个镜像**静默不再构建**；`paths-ignore` 只排除确定与镜像无关的目录，
新增目录默认仍触发（漏配方向安全）。GitHub 明确不对 tag push 评估路径过滤，发布构建不受影响。
`database/**` 特意留在触发面内（迁移脚本会进镜像运行时 stage）。

**`.github/workflows/storybook-docs.yml`** — `paths` 从全目录收窄到文档站真实内容源，
并用 `!` 反向排除测试目录（GitHub 的 `paths` 按顺序匹配、最后命中的规则生效）：

```
+ apps/web/src/components/**        （故事文件实际分布：75 个）
+ apps/web/src/docs/**              （design-system 文档页：7 个）
+ apps/web/src/**/*.stories.tsx     （防止故事文件挪到其它目录后不再触发）
+ apps/web/src/theme/**、apps/web/.storybook/**、apps/web/package.json
+ packages/shared-components/**、packages/tokens/**、pnpm-lock.yaml
+ .github/workflows/storybook-docs.yml（自身改动可自证）
- !**/__tests__/**、!**/*.test.tsx
```

**`.github/workflows/README.md`**：Docker Build 触发表按实际状态改写（去掉 develop 与 PR 行，
补 `paths-ignore` 与矩阵收敛说明）；Storybook 行的触发描述同步。

## 校验

按 GitHub 的 glob 语义（`**/` 匹配零或多段、`*` 不跨 `/`、`!` 后匹配者生效）写模拟器，
先过 12 条用例，再对**最近 20 次 main push 的真实文件清单**逐一判定：

| 场景 | 期望 | 实测 |
| --- | --- | --- |
| 纯 docs push 跳过 docker-build | skip | skip |
| 纯前端 push 跳过 docker-build | skip | skip |
| `svc/**` 或 `database/migrations/**` 改动仍构建 | run | run |
| 仅改 `__tests__` 不重建文档站 | skip | skip |
| 改 story / design-system 文档页重建 | run | run |
| 改 `apps/web/src/api/**` 不重建 | skip | skip |

**最近 20 次 main push 合计：**

| 工作流 | 改前 | 改后 |
| --- | --- | --- |
| Docker Build（是否创建 run） | 20/20 | **9/20** |
| Storybook Docs（是否创建 run） | 7/20 | **5/20** |

被挡掉的 11 次 docker-build 里，7 次是 docs/audit 类提交（#337、#329、#336、#334、#332 等），
4 次是纯前端或 CI 脚本改动。被挡掉的 2 次 storybook 是 #332（测试文件搬迁）与 #335（侧边栏菜单）。

## 已知取舍与回退

- Storybook 不再为 `apps/web/src/api/**`、`hooks/**`、`i18n locales` 的单独改动重建：
  若某次只改了文案字典，文档站展示的仍是上一版字符串，直到下次组件改动。这是刻意换来的
  5 次运行；真需要时 `workflow_dispatch` 手动跑一次即可。
- `apps/**` 改动不再重建镜像：依据是运行时 stage 不含前端产物（见上「事实 2」）。若将来
  Dockerfile 把前端 dist 打进镜像，**必须同步把 `apps/**` 从 `paths-ignore` 移除**，
  否则会产出陈旧镜像。
- 回退：两处都只是 `on:` 块内的过滤键，删除或清空列表即可恢复原触发面，无其它耦合。
