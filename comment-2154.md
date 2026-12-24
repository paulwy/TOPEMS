## 口径更新：CODEOWNERS 改扁平互审（见 #2160）

owner 2026-12-23 已拍板：CODEOWNERS 不再按前后端 / 路径细分，全仓只留兜底 `*`，列两个集外独立复审人 `@hbtykj @topmap163`。对应分支与 PR：#2160。

**本 PR 仍通用的加固已被 #2160 吸收**：兜底 ≥2 owner、别名集账号不得进 owner 位、两份 SELF_ALIAS 默认值同源。

**随扁平口径作废的部分**：旧口径下的单 owner 豁免白名单（`SINGLE_OWNER_EXEMPT`）、细分 pattern 逐条探针与单 owner 样本期望——扁平后 CODEOWNERS 只剩兜底一条，这些不再有对象。

建议：#2160 合并后，本 PR 可 rebase 到 main 只保留通用校验（兜底两人 / 别名不相交 / 同源），或直接关闭。由作者 @topmap163 定；我这边不替本 PR 关闭或合并。
