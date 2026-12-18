# K77 `spec-doc-placeholder-check.mjs` 在 Windows 上取错仓库根、按反斜杠切 crate — RESOLVED（2026-12-19 登记）

- **状态**：RESOLVED
- **登记日期**：2026-12-19
- **现象**（同一脚本两处，Windows 开发机才命中）：
  - 直接跑 `node scripts/ci/spec-doc-placeholder-check.mjs` 立刻崩：`Error: ENOENT: no such file or directory, scandir 'D:\D:\tywork\TOPEMS\svc'`，`errno -4058`。
  - 绕过仓库根（`GATE_SPEC_REPO` 指定绝对路径）后不再崩，但 `--selftest` 报 `SELFTEST FAIL - 三者一致未放行`：临时仓库里占位、spec、清单三者明明一致，却不放行。
- **根因**：
  - 仓库根用 `path.resolve(new URL('.', import.meta.url).pathname, '../..')`。Windows 下 `URL.pathname` 给的是 `/D:/tywork/TOPEMS/scripts/ci/`，`path.resolve` 认为它不是绝对路径（没有盘符），再拼当前盘符 → `D:\D:\tywork\TOPEMS`。
  - `const rel = path.relative(REPO_ROOT, file)` 在 Windows 给 `svc\master-data\src\openapi.rs`；`domainOf()` 按 `/` 切第 2 段取 crate 名，切不出来 → domain 为空串 → `normalizePath()` 产出 `/api//demo/orders`，与 spec 里的 `/api/demo/orders` 永不相等。自证用例（`GET /demo/orders`）正是把这条顶出来的那条。
  - CI 跑 Linux：`pathname` 天然带 `/` 前缀、`path.relative` 天然给 `/`，两处都命中不了，所以这条只会挡住本机开发，不会在 CI 上变红。
- **判定法**：本机运脚本出现 `ENOENT ... 'D:\D:\...'`，或 `--selftest` 报 `三者一致未放行`，而 CI 上同文件、同一棵树是 PASS —— 就是本条。最快的判别：`node scripts/ci/spec-doc-placeholder-check.mjs --selftest`，修复前 Windows 必红、Linux 必绿。
- **处置**：① 仓库根改 `path.resolve(path.dirname(fileURLToPath(import.meta.url)), '../..')`（`fileURLToPath` 原本就已 import）；② `rel` 统一 `split(path.sep).join('/')`，使 `domainOf()` 与清单 `file` 字段在两端同形。修后 Windows 上 `--selftest` PASS、常规检查 PASS（`源码占位 0 / 清单快照 0 / 死占位 0 / 未登记新增 0 / 已删未清理 0`），与 Linux 结论一致。
- **边界**：只覆盖本脚本的仓库根解析与路径分隔符。`walk()` 不跟随符号链接、`--update` 的 `updated_at` 仍按 UTC 取日期（两平台同口径，可能与本机 CST 日期差一天）都属既有行为，本条不改。也不覆盖 K72 的排序/日期分桶平台差异（另一处、另一套判据）。
- **关联**：PR #1725 / K72 / `scripts/ci/spec-doc-placeholder-check.mjs` / `docs/api/doc-placeholders.json` / `.github/workflows/ci.yml`（`OpenAPI Contract Gate（W6-C）` 的 doc placeholder 步骤）
