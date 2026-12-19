# K72 文档索引生成器跨平台不确定：Windows 上必假红，且分桶与排序跟 Linux 不一致 — RESOLVED（2026-12-13 登记，随本 PR 修复）

- **状态**：RESOLVED
- **登记日期**：2026-12-13
- **现象**：Windows（`core.autocrlf=true`）上任何 `docs/**/*.md` 改动都被 pre-commit 的 `docs-index` 拦下：`[Gate DOCS-INDEX] FAIL：2 份索引过期  - docs/audit/README.md  - docs/quality/README.md`。照提示跑 `node scripts/generate-docs-index.mjs` 后 `--check` 转 PASS，但生成物与 main 差 41 行——同一份仓库、同一份文件集，两端产出两份不同索引。
- **根因（三条互相独立）**：
  1. **目录月判据被路径分隔符打空**。`monthKey()` 用 `relative(AUDIT_DIR, abs).match(/^(\d{4}-\d{2})\//)` 取目录月；Windows 的 `relative()` 返回 `2026-11\xxx.md`，`\` 不匹配 `/`，目录月一律落空，退化成按文件名猜月份。实测 6 份文件错桶：`2026-11/` 下 5 份名字带 `2026-12-01` 的报告被算进 `2026-12`（53→58），`2026-11/TODO-执行证据-2026-11.md` 落进「未标日期」（8→9）。
  2. **排序跟随系统 locale**。组内用无 locale 参数的 `localeCompare`；Windows zh-CN 与 Linux en-US 对中英混排的顺序不同，`六类…`/`归并…`、`f卡…`/`hrm…` 这类成对条目互换位置。
  3. **`--check` 逐字节比行尾**。比较用 `readFileSync(file,'utf8')` 直接对 LF 生成串；`core.autocrlf=true` 的 checkout 出来是 CRLF，内容完全正确也判过期。
- **判定法**：`node scripts/generate-docs-index.mjs && git diff --stat -- docs/`——Windows 上非空、Linux 上为空即本条；或对比两端 `## 2026-12（N）` 的 N。注意第 2 条只在有中英混排同日前缀时显形，第 1 条只要 `docs/audit/` 下存在「目录月 ≠ 文件名月」的文件就必现。
- **处置**：`posixRel()` 统一分隔符后再匹配目录月；排序收敛成 `cmp = (a, b) => a.localeCompare(b, 'en')` 钉死 locale；写回沿用文件现有行尾，`--check` 比较前统一 CRLF→LF。修复后 Windows 与 Linux 的生成物与 main 逐字节一致，`--check` 在刚 checkout 的 CRLF 工作区也 PASS，且 `generate` 不再凭空产生 ` M`。
- **边界**：`localeCompare(..., 'en')` 仍吃 ICU，跨 Node 大版本换 ICU 理论上可能再抖一次；届时退到纯码点比较（`a < b ? -1 : a > b ? 1 : 0`），代价是 main 上现有顺序要大改一遍，不宜预防性切换。本条只修生成器，不改索引内容——main 上的索引在 Linux 侧一直是对的，不要因为 Windows 报红就去重生成。
- **关联**：`scripts/generate-docs-index.mjs`、`docs/audit/README.md`、`docs/quality/README.md`。（本条并入并替代了重复登记的原 `K69-docs-index-platform-sort.md`——同一根因的另一份分析，其所记处置是码元比较方案，与仓库实际落的 `localeCompare(..., 'en')` 不同，已随本次提交删除，避免同一个 K 编号出现两份。）
