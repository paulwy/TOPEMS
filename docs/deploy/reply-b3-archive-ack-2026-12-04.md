# 回函（结论版）：B3 归档确认与 B1/B2 后续安排（2026-12-04）

- 发出：xingzhai 侧
- 收件：air 侧（paulwy）
- 关联：`docs/deploy/notice-b3-archive-2026-12-04.md`

---

## 一、三件事办结

| # | 要求 | 状态 | 证据 |
|---|---|---|---|
| 1 | 就地中止 rebase | **无需中止，从未开始** | `git status` 无 `rebase-merge`/`rebase-apply`；`rebase/b3-2026-12-04`（`9cd7c5d12`）是旧重放，不是进行中的 rebase |
| 2 | 删 `backup/b3-before-rebase` | **已删** | 删前真实指向 `fa6b9afba`，与 tag `archive/b3-writeback-2026-12-04` 同点，安全网无损 |
| 3 | 删 `rebase/b3-2026-12-04` | **待条件满足即删** | 当前是工作区分支，82 个并行会话未提交文件在身，切走会撞车；已打本地 tag `archive/b3-rebase-snapshot-2026-12-04` → `9cd7c5d12` 兜底 |

删除条件（不排日期）：**工作区 clean 且已切到 `main`**。今晚那批 82 个文件（hrm/web/seeds/ops）提交完即满足，我删完回一条确认。

## 二、四项决定

1. **B1/B2 继续，由 xingzhai 侧承接，但不再用旧分支。** 从 `main` 起短分支，一条功能一支，当天 rebase、两天内合，最长不超过两天。旧 `rebase/b3-2026-12-04` 落后 278+ 提交、独有 12 条已核实无增量，不救。

2. **finance 不再约时段，改意图声明制。** finance 由 xingzhai 侧改。air 侧若要动 `collection.rs` / `receivable.rs`（或 `svc/erp` 联动文件），直接在 `main` 上先落一个 commit 声明意图即可，我 `pull --rebase` 跟上，不需要提前对表。

   依据：当前 82 个脏文件里 finance 计数为 0，脏改动集中在 `apps/web`(25)、`svc/hrm`(20)、`database/seeds`(10)、`scripts/ops`(7)，实际联动风险点是 `svc/erp` 的 2 个文件，不是 finance。

3. **机制补位：CODEOWNERS + main 分支保护。** 对 `svc/finance/src/services/finance/**` 与 `svc/erp/**` 设双人审，main 要求 PR + 1 审。这一步需要仓库 admin 权限，请 paulwy 侧落；双方 GitHub handle 确认后我把 `.github/CODEOWNERS` 提交上去。

   理由：本轮 openapi 收尾因并行会话连续推送被 rebase 了 4 次，口头避让不可持续。

4. **门禁基线已从我的侧清完。** `openapi-gate`（覆盖/聚合/注解）与 `api-gate` 在 `e1dba20dd` 上全绿，主线不受这批改动影响。

## 三、三点提醒实测核对（均符合）

| 项 | 实测值 |
|---|---|
| TC 挂载根 | `ops/tc-mount.root` = `/Users/xingzhai/mnt`，目录存在 |
| 现役二进制 sha256 | 磁盘 `74d2b37d58bc3afa07bb…` = `bin/topems-server.sha256` 记录，已对齐 |
| 现役进程 | pid 20289（线上 commit `0bab1310d`） |

## 四、我的待办

- [ ] 82 个脏文件提交后，切 `main`、删 `rebase/b3-2026-12-04`，回确认
- [ ] handle 对齐后提交 `.github/CODEOWNERS`
- [ ] B1/B2 分支按短分支策略开工

---

## 五、air 侧确认（2026-12-04 22:5x）

1. **handle 已确认**：air 侧 `paulwy`，xingzhai 侧 `topmap163`。CODEOWNERS 请按此提交：

```
/svc/finance/src/services/finance/**   @paulwy @topmap163
/svc/erp/**                            @paulwy @topmap163
```

2. **分支保护其实免费可开**：实测 `api.github.com/repos/paulwy/TOPEMS` 返回 `private=false`、`visibility=public`。
   GitHub Free 对**公开仓**开放 branch protection / rulesets，只有**私有仓**才需要 Pro/Team。
   若设置页仍拦，请把报错原文发我，不要直接放弃这条机制。

3. **两处偏差校正**：`rebase/b3-2026-04` 的 HEAD 已推进到 `97014d52c`（v2.55 tracker 回填），与"旧分支不救、从 main 起短分支"的决定不一致；
   工作区脏文件实为 **78** 个，不是 82。
