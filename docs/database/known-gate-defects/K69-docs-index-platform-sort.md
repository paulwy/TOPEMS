# K69 文档索引在两个平台上生成结果不同，提交后必然一边红 — RESOLVED（2026-12-14 登记）

- **状态**：RESOLVED
- **登记日期**：2026-12-14
- **现象**：同一棵工作树、同一批文件，`node scripts/generate-docs-index.mjs` 在 Windows 上生成 `docs/audit/README.md` 得到 `## 2026-12（64）`，在 WSL/Linux 上得到 `## 2026-12（59）`（其余组份数同步偏移，总数都是 638）。谁在哪边生成就提交哪边，于是 CI（Linux）跑 `--check` 与提交内容对不上，`Gate DOCS-INDEX` 必红；而提交者在自己的机器上 `--check` 是绿的，本地复现不出来。
- **根因**：生成器两处平台相关。① `monthKey()` 里 `relative(AUDIT_DIR, abs)` 在 Windows 返回反斜杠，却按 `/` 匹配 `^(\d{4}-\d{2})/`，目录月份判定整体失效，退化成「按文件名猜月份」，文件名不带日期的报告就落到 `未标日期`；② 组内与分组排序都用 `localeCompare`，Windows 用 zh-CN 排序规则、Linux CI 用 en-US/无 LANG，中文文件名的相对次序不同，落在同一「日」的条目顺序与分组切分随之漂移。
- **判定法**：`git status` 干净，但 `node scripts/generate-docs-index.mjs --check` 在 Windows 与 WSL 上结论相反；或索引组份数出现 `(64 vs 59)`、`(2026-11: 543 vs 548)` 这类偏移而总份数不变。看到这两条中任意一条就是本条，不必再查目录内容。
- **处置**：`scripts/generate-docs-index.mjs` 内新增 `cmp()`（UTF-16 码元比较）替换全部 `localeCompare`；`monthKey()` 与链接生成统一先把路径分隔符归一为 `/`。修复后两平台生成结果字节相同（Windows 与 WSL 实测 SHA-256 一致），两边 `--check` 同时 PASS。
- **边界**：只管 `docs/audit/README.md` 与 `docs/quality/README.md` 这两份索引的生成口径；不覆盖 checksums / manifest / module-service-map 等其他派生资产（那些走 `scripts/ci/regen-derived.sh`），也不代表仓库里其他 node 生成器都已消除平台差异。
- **关联**：PR #1725 / 脚本 `scripts/generate-docs-index.mjs` / 产物 `docs/audit/README.md`