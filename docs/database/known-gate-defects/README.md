# K 编号缺陷登记（一条一文件）

## 为什么拆

`docs/database/known-gate-defects.md` 是单文件、按 `## K<n>` 段落追加。任何人加一条都要动同一个文件的同一段，于是：

- 2026-12-13 一晚，`#1598` 因为 main 接连合入 K65 / K67 / K68 被顶成 dirty **两次**，每次都要 rebase 重排同一段；
- 同段两侧都新增时 git 只能给冲突，人再手工并，重复标题（K63 + K66 并存）就是这么来的。

行锚是另一个约束：`项目级根因分析-2026-11-16.md` 里有 `known-gate-defects.md#L118-L134` 这类链接，整文件重排会让它们全指错。所以**历史文件不动**，只把「新增」改道。

## 怎么加一条

1. 在 `docs/database/known-gate-defects/` 下新建 `K<编号>-<短横线英文 slug>.md`，例如 `K69-pnpm-store-per-instance.md`；
2. 编号取两边已用最大值 +1（`node scripts/ci/check-gate-defect-entries.mjs --next` 直接给出来）；
3. 正文按 [_TEMPLATE.md](./_TEMPLATE.md) 的字段写，`状态：` 只能是 `OPEN` / `RESOLVED` / `MITIGATED`；
4. 提交时 `gate-defect-entries` 钩子会校验：文件名格式、编号不重、不撞历史编号、状态行与登记日期齐全。

## 不要做的事

- **不要**再往 `../known-gate-defects.md` 追加 `## K...` 段。那个文件从此只作历史归档（K1–K68），改动它的行会打断外部行锚。
- 不要在一条文件里塞两条缺陷；一条一文件是这套约定的全部意义。

## 编号空间

K1–K68 在历史归档里；目录里的条目从 K69 起。`--next` 会把两边都算进去，给「最大值 + 1」。空号（K1–K5）不复用：历史归档里 K6 才是第一条，复用空号会让老文档的叙述失真。
