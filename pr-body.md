## 背景

#2018 事后复核发现 merge-audit 漏抓：作者 `hbtykj`（集外），批准人 `topmap163`/`paulwy`（集内），集内互批被旧口径误当成独立评审，审计未开单。

## 分叉根因

旧判据：

```js
const independent = approved.filter(l => l !== author && (!inAlias(author) || !inAlias(l)));
else if (inAlias(author) && independent.length === 0) { /* 仅集内互批 */ }
```

- 作者集内：`!inAlias(author)=false`，退化为只认集外评审，正确；
- 作者集外：`!inAlias(author)=true`，退化为 `l !== author`，**集内批准人也被算成 independent**，违规分支又只在 `inAlias(author)` 时进入，整条漏抓。

## 修复（四轮）

### 1. 判据解耦 + 文案三支

- 独立评审人定义改为与作者归属解耦：**非作者本人、且不在别名集内**。集内账号对集外作者同样不独立。
- `independent.length === 0` 即判缺独立评审，按归属分三支文案：
  - 集内作者 → 「仅集内互批」；
  - 除作者外无人批准 → 「仅作者自批」；
  - 集外作者 + 他人批准但均非独立 → 「批准人均非独立评审，且未登记 bypass 台账」。
- 注释显式声明：事后审计可严于 `pr-merge.sh`，`independent` 定义不得以「与脚本一致」回退；两侧放宽判据时以本文件为准并同步脚本。

### 2. 判据抽纯函数 + 离线夹具（待办 B）

- 新增 `scripts/ci/merge-audit-criteria.mjs`：`parseAliasSet` / `classifyApproval` / `ledgerHasPr`，与 workflow 内联判据逐行对齐；`--selftest` 固化分类夹具 + 别名归一化 + 台账正则契约，**18/18 通过**。
- 接入 lefthook pre-push 命令 `merge-audit-criteria` 与 Gate ST runner；yml 顶部注释指向可测副本，分类/文案改动须同步模块与夹具。
- 未让 github-script require 仓内模块（仓内无先例，接线失败会断事后审计开单链）；模块作离线回归基准 + 注释互指，selftest 锁分类契约兜底双份漂移。

### 3. 台账对账轻量口径（待办 C）

- 作者集外、缺独立评审时先查 merge-bypass 台账：**原因列带 §bypass 双锁标记的登记行**视为 §bypass 双锁合规旁路（单 owner 路径作者无第二 code owner 可批，走双锁留痕），备注不开单；**未登记（或 CI 补账行无标记）**才开单。
- **零审批 / 自批 / 集内互批为硬违规，台账登记也不免**。
- yml 内联经 `repos.getContent` 读 main 台账对账，新增 `compliant-bypass` 分类：旁路留 summary 备注，不开单 / 不打标签 / 不打扰 PR；读不到台账按未登记（保守照抓）。
- 台账编号口径：只认 markdown 表格行第 2 列 `#编号`，正文/原因引用不算，`#1590` 不串 `#159`。
- 取舍：未在审计侧复刻 CODEOWNERS glob 做路径 owner 细分，用「台账已登记」代理结构债合规旁路；根治（补第二位后端 code owner）见遗留。

### 4. hbtykj CR 阻断修复（新 head 71d7567e60）

- **audit job 补 `contents: read`**：job 级权限会把未列出的 scope 置 none，顶层 `contents: read` 不继承；缺它 `repos.getContent` 读台账必然 403，合规旁路 `recorded` 恒 false、永不生效。对齐仓内先例 ci.yml `merge-bypass-ledger` / `ci-fast` job。
- **旁路豁免收紧**：台账行须第 2 列 `#N` 命中**且**原因列（第 4 列）带 `§bypass` 双锁标记才算评审 / 权限豁免；CI 排队 / 卡住补的非绿留痕行不带标记，不能替「缺独立评审」的违规评审链免单。`ledgerHasPr` 改列解析 + 标记校验，导出 `REVIEW_BYPASS_MARK`；yml 内联同源；`pr-merge.sh` 追加台账行原因列前缀 `§bypass 双锁：`。夹具补 CI 补账行不豁免、正文引用 / 编号不串反例。
- 当前空别名集下 `compliant-bypass` 分支不可达，标记校验将来非空集登记同人账号后才生效。

## 离线反证（模块 selftest 18 组）

分类夹具 11：空集零审批 / 仅自批 / 作者+集外批合规 / 集外作者+集内批未登记→开单 / 集内互批 / 集内作者自批 / 集外作者+集外批合规 / 集外作者混批合规 / **集外缺独立评审已登记→合规旁路不开单** / **零审批即使登记也不免** / **自批即使登记也不免**；另别名大小写归一化 2 组、台账正则契约 5 组（双锁行带标记豁免 / CI 补账行无标记不豁免 / 正文引用不算 / 编号不串）。

## 范围与遗留

- 本 workflow 是**合入后事后审计**，开单 + 留言 + 标签，不阻断合并，收紧只提升可见性。
- `scripts/pr-merge.sh` 事前门禁存在同源分叉（作者集外时跳过独立评审判定，注释 2026-12-22 #2017 已列为已知约束）。本次未改硬门禁行为：当前集外评审人仅 `hbtykj` 一人，集外作者客观上拿不到独立评审，收紧会把这类 PR 全部逼走 bypass 双锁。是否同步收紧脚本门禁，待口径决策（见脚本内 TODO：集外评审人增至 2 人后按 owner 集合算）。
- 后端第二位 code owner 人选仍 open；到位前单 owner 路径结构债靠 bypass 台账兜底。
- follow-up（非阻断）：台账多为合完再补账（脚本先写「待补」、合后回填 commit），审计跑在 merge 事件上，补账前必然判「未登记」先开单再人工关，开单文案可注明「已登记可忽略」；三处台账编号正则可加逐字相同 grep 断言防漂移。
