# 前端绑定池：to_bind 332 条可执行清单（v73 重建基线）

> ✅ **当前基线 = v76 重建池（2026-12-08）**：候选 **594**（P0 **0** / P1 **88** / P2 **9** / 下线候选 **497**），另列「未定位」**0**、占位/别名 177、**别名 0**、契约兜底桩 2、非前端绑定豁免 43，后端路由 5787（utoipa + Router::route，按 svc+method+path 去重）× 前端 api 调用 7076。
> - CSV：`artifacts/audit/orphan-review/v76-rebuild-master.csv`
> - 摘要：`artifacts/audit/orphan-review/v76-rebuild-summary.md`
> - 命令：`python3 scripts/rebuild-to-bind-pool.py --tag v76`
>
> v76 相对 v75 的口径修正（都是「前端明明调了、静态扫描看不见」的误判，不是业务缺口）：
> ① **CRUD 工厂展开**：`createCrudApi<T>('/x')`（含跨文件 import，如 `lims/utils.ts`）的工厂体内 `post(endpoint)` 路径是变量，此前只抓到 GET 字面 → 写端点被误判「无绑定」；现在按工厂体内出现过的 verb 绑定该 path。
> ② **同文件常量解析**：`const BASE='/project-types'; apiClient.pm.post(BASE, data)` 支持把 BASE 还原为路径。
> ③ **单段相对路径补前缀**：`apiClient.<svc>.get('/pt-plans')` 同时登记 `/api/<svc>/pt-plans`，否则 1 段路径永远过不了「末 2 段相同」匹配。
> ④ **`auth` 不再当服务前缀**：`/auth/login` 是常见路径段，此前 normalize 剥掉首段后变成 `login`；另 api 调用 path 不再把 `,` / `>` 吞进来（`post(BASE, data)` 只取 `BASE`）。
> ⑤ **服务间集成/同步入口入豁免**：`/api/internal/{ehs,lims,qms}/*/integration` 6 条（`svc/integration/src/qms_lims_ehs.rs` 主动调用）、`/sync/{inbound-from-scm,suppliers-from-scm,suppliers-from-srm}` 3 条（对端服务同步，`svc/*/src/modules/data_sync.rs`）——消费方是服务不是浏览器，按精确路径入 `fe-bind-pool-non-frontend-exempt.json`（不允许前缀/包含式放宽）。
> ⑥ **mobile 无命名空间 apiClient**：`apps/mobile/src/api/*` 用 `apiClient.get('/task/{id}/complete')`（两段，无 `<svc>`），此前正则只认 `apiClient.<svc>.<verb>` → 移动端写端点全部掉进 P1（12 条假缺口）；现在兼容两段形态。
> ⑦ **pluginAxios 模板与泛型**：`pluginAxios.post<T>(\`${API_BASE}/tenant/my/plugins/${code}/activate\`)` —— `API_BASE=''` 先按同文件常量还原、`${}` 再归一化；`pluginAxios.<verb>` 也允许 `<T>` 泛型（plugin 10 条 P1 里 9 条是假缺口）。
> ⑧ **「别名」新分类**：同一 `(svc, method, handler)` 的另一条路径已被前端绑定、且是 ≥2 段后缀（服务内双前缀，如 `/api/bi/lims/sample-timeline` 与 `/lims/sample-timeline`）→ 这条判「别名」，删了会断旧路径、留着不算缺口。判据故意收紧（要求 ≥2 段后缀 + handler 同名），避免把 `/generate` 这类单段误并。
> ⑨ **`SVC_NAMES` 与 `svc/` 目录对齐**：原表漏了 `analytics` / `pdm` / `ticket`，导致这些服务的路由保留 `pdm/xxx` 段、前端是 `xxx`，永远匹配不上；pdm 17 条 P1 因此全是假缺口。
> ⑩ **`apiClient.<svc>.<verb>` 的模板常量也要还原**：`apiClient.pdm.put(\`${BASE}/${id}\`)`（`BASE='/drawings'`）此前模板没走 consts 还原，`${BASE}` 被归一成 `{}` 后成了 `{}/{id}`；现在与工厂调用一样先还原常量再把 `${}` 归一为 `{}`。
> ⑪ **保留首段的不剥变体**：`normalize` 会把首段当服务名剥掉，但首段本身可能就是路径段——前端 `/consolidation/scopes` 被剥成 `scopes`，后端 `/erp/consolidation/scopes` 剥 erp 后是 `consolidation/scopes`，两边对不上。现在每个前端引用额外登记「不剥首段」变体（要求 ≥2 段），erp 的 consolidation 系列因此绑定。
> ⑫ **GET 一律按读**：此前 `is_write` 只靠函数体关键词（含 `update`/`delete`），`GET /erp/audit-logs/stats` 这类查询函数体内有 update 字样就被判成写、误进 P1；现在 `method == "GET"` 强制 read（POST 侧保持原口径，避免 `POST /iam/auth/login` 这类「读+副作用」误进 P0）。
> 效果：v75 的 P0 5 条全部判为已绑定，**P0 清零**；9 条集成/同步端点转豁免；mobile 12→3、plugin-registry 10→0、pdm 17→0、erp 32→26；候选 1030 → 809（P1 121→101、P2 27、下线 715→681、别名 6）。
> ⑬ **子客户端 baseURL 前缀表（只认已核实前缀）**：前端 `apiClient.workflow` 的 baseURL 是运行时配置（`/api/core/flow`），静态扫不到，调用只写 `/monitor/instances/${id}` 这类相对片段，与后端 `/api/core/flow/monitor/instances/{id}` 对不上。曾试「双向通用剥段变体（剥 0~2 段）」，候选骤降到 704，但抽查 431 条变体命中发现系统性误绑（`DELETE /login-log/logs/{id}` 撞上 `GET /monitor/logs/${id}`、finance `schedule/task/{id}` 撞上 mobile `/task/${id}`、`{}/copy` 这类丢了首段名的变体），已整体回退。改为显式表 `KNOWN_FE_BASEURLS = ("/api/core/flow",)`：只有 raw 路径命中该前缀时，才把剥掉前缀后的结果与前端引用精确比对，零泛化。workflow 域因此绑定 9 条（`/flow/templates`、`/flow/workflows`、`/workflows/{id}/deploy`、`/flow/delegates/check/{id}` 等），候选 809 → 800（P1 101→98、下线 681→675）。
> ⑭ **CRUD 工厂补动态段登记**：`createCrudApi<T>('/instruments')` 的 update/delete 实际请求 `${endpoint}/${id}`，工厂展开原先只登记集合路径 `/instruments`（无动态段），与后端 `PUT|DELETE /api/lims/instruments/{id}` 永远差一段。现在对工厂的 put/patch/delete 额外登记 `<path>/{id}`。lims 13→3、hrm 5→1、unified-core 25→21，候选 800 → 769（P1 98→80、下线 675→662）。
> ⑮ **P2 的两类包装盲区**（读端点+弱引用，27→17）：① 泛型包装——`async function getAnalytics<T>(path, period)` 体内是 `apiClient.crm.get<T, Envelope<T>>(path)`，verb 与 `(` 之间夹了泛型，旧判据 `".get(" in body` 直接漏掉，crm 的 funnel/scoring/forecast/segmentation/recommendation 5 条因此误挂 P2；改为 `\.<verb>\b[^(]{0,60}\(`。② blob 导出——`downloadBlob('finance', '/reports/balance-sheet/export', …)` 走 `serviceClient.get(url, {responseType:'blob'})`，不经过 `apiClient.<svc>.<verb>`，现在按 `downloadBlob('<svc>', '<path>')` 登记并按 svc 补 `/api/<svc>` 前缀，finance 3 条报表导出 + unified-core 2 条 audit-logs 导出绑上。候选 769 → 759。
> **P2 剩余 10 条是契约/别名问题**：`erp GET /addressbook/departments/tree`、`finance GET finance-v59/fraud/rules`、`finance POST finance-v57/report/template|schedule`（POST 却无写标记，按读判）、`monitor GET /reports/performance`、`portal POST /quick-actions/{id}/execute`、`rd GET /projects/export`（`downloadBlob(config.services.rd, …)` 首参是变量）、`unified-core POST /file/upload`（前端 `apiClient.file.post('/upload')`，`file` 是 runtime config 的服务别名，与 `/api/core/file/upload` 差一层）、`unified-core GET business-tools/permissions/audit-logs/export`、`unified-core POST business-tools/{tool}/execute`。
> ⑯ **「未定位」清零（原 179 条，写 71 / 读 108）**：`extract_router_routes()` 原来只从 `.route("/batch", post(...))` 拿到相对片段，nest 前缀（integration 的 `/external-erp`、mes 的 `/api/aps`、unified-core 的 `/flow`）静态拿不到，这些函数又没有 `#[utoipa::path]`，于是以 `/batch`、`/register`、`/files` 这种裸片段混在池里——真实 URL 定不了，就不能下「前端没调」的结论，只能单列。现在 `_router_nest_map()` 直接复用仓库内已有的棘轮算法（`svc/integration/src/scopes.rs` 与 `svc/master-data/src/modules/scopes.rs` 的 walk/collect_lets）：同文件局部变量、内联 `Router::new()`、跨文件唯一同名装配函数都展开，多条装配链取最长前缀；再补各 svc `main.rs` 的 `api_prefix`（`analytics → /api/bi`、`unified-core → /api/core`、`plugin-registry → /api` 等）。**未定位 179 → 0**，所有 `Router::route` 按真实全路径纳入判定；跨文件函数名不唯一或前缀无法确定时仍保守留相对片段，不猜。
> ⑰ **流式 fetch 盲区**：`ai` 的两条流式端点是先 `const url = '/api/ai/dsh/agent/stream'`（或 `` `${baseUrl}/dify/chat/stream` ``）再 `fetch(url, { method: 'POST' })`——路径成了变量，字面量 fetch 正则扫不到，`dsh/agent/stream` 卡 P2、`dify/chat/stream` 卡 P1。现在同文件收集 `const <var> = '<path>'` 与含 `${}` 的模板字符串，再按 `fetch(<var>, { … })` 登记，verb 取 opts 里的 `method`。候选 587 → 585（P1 80→79、P2 11→10）。
> ⑱ **测试 mock 不算绑定 + 剥 query**：`_iter_front_files()` 之前把 `__tests__` 与 `*.test.*`/`*.spec.*` 也扫进来，单测里 `apiClient.<svc>.<verb>('/x')` 的 mock 断言被当成真实前端调用——等于用测试文件证明「前端已绑」，这是假绑定的稳定来源（本次就翻出 4 条被它盖掉的端点）。现在测试文件一律跳过。同一批还修了 `normalize` 不剥 query 的洞：`/processes?page=1&page_size=200` 归一后带着 `?...`，永远匹配不上后端 `/processes`，动态加载器里这类调用全被判成未绑。候选 585 → 570（P1 79→83、P2 10→11、下线 496→476、占位 158→150）。
> ⑲ **`core` 当服务段剥 + 双斜杠归一 + 模板残片截断**：unified-core 在网关上挂 `/api/core`，但它的后端 utoipa 路径写成 `/mdm/approvals`、`/iam/v1/audit/logs`、`/tenant/onboard`（不带 core 段），前端 baseURL 也是 `/api/core/xxx`。`core` 此前不在 `SVC_NAMES` 里，两边归一化后永远差一段；抽查 `GET /api/core/iam/v1/audit/logs`、`POST /api/core/flow/tasks/my/count` 后端都真实存在，却被判成「前端死调用」。现在把 `core` 当服务段剥掉。同批修两个拼接洞：① `const API_BASE='/tenant'` 以 `/` 开头，模板拼出 `/api/core//tenant/list` 这种双斜杠键永远匹配不上，压成单斜杠；② `${encodeId(x)}` 这类函数调用模板会被正则截成 `/history/${encodeId(x` 残片，此前整条丢弃（等于否认前端调过），现在在 `${` 处截断保留前段。候选 570 → 596（P1 83→100、下线 476→486、占位 150→147）。
> ⑳ **反向死调用审计暂不可行，但确认 1 条真死调用**：想用同一套归一化做「前端调了、后端没有」的反向核对，当时不成立——后端 179 条 `Router::route` 相对路径根本不进后端键集（已由 ⑯ 的 nest 解析解决），前端调用自然找不到，候选里大半是 `iam/v1/audit/logs`、`flow/tasks/my/count` 这类真实端点。顺带确认 1 条与未定位无关的真死调用：`apps/web/src/hooks/useFeatureFlag.ts:69` 调 `apiClient.core.post('/feature-flags/check')`（实际 `/api/core/feature-flags/check`），而 unified-core 只有 `/system/feature-flags*`（`svc/unified-core/src/routes/feature_flag.rs`），没有 check 端点 → 特性开关 hook 线上必然 404。修法二选一：后端补 `POST /system/feature-flags/check`，或前端改读 `GET /system/feature-flags/{key}` 用 `state` 判断。
> ㉑ **`Router::route` 全路径化后候选 596 → 709 的归因（不是缺口变多）**：这次新增的 113 条全部来自「原来判不了、现在能判」——179 条未定位 + 数百条 `api_prefix` 直挂路由（如 finance `/reports/trend`、analytics `/visualization/line`）此前不进判定，现在按真实全路径比对，结果多数是「后端有、前端从未接」的读端点，于是落进下线候选（P1 100→106、P2 10→22、下线 486→581）；后端路由 6099→5810 则是全路径化后与 utoipa 同键的 Router 记录被去重，不是端点减少。抽验支持这个结论：`/reports/trend`、`/visualization/line`、`/tenant/by-code/{code}`、`/versions/statistics` 在 `apps/web/src` 里确实零调用；反过来 master-data 的 `/quality-v51/checks` 这类带 nest 前缀的路由被正确绑定、没有误进池。别名 5→2：路径从「相对片段」变成全路径后，同 `(svc, method, handler)` 的 ≥2 段后缀判据不再成立，宁可少判别名也不放松。
> 新增的 4 条 P1 是 `unified-core` 的 `/api/core/iam/auth/verify` 四种写方法（PUT/PATCH/DELETE/POST，同一 handler `verify_token_*`）：verify 只该走 GET/POST，其余是路由兜底挂载，属清理项而非业务缺口，已记入待决清单。
> ㉒ **utoipa 注解被中间属性挡住 + 双前缀三次剥 + 反向核对落地（候选 709 → 611）**：① `#[utoipa::path(...)]` 与 `fn` 之间夹一行 `#[allow(clippy::as_conversions, …)]` 时整条注解漏抓（finance 的 `/reports/aging-analysis` 就是），后端路由 5810→5975 恢复 165 条、占位 147→183——这些端点在池里长期表现为「后端不存在」，反向核对时会把前端调用误判成 404。② `normalize` 只剥一层服务段，后端自己写成双前缀的路径（`/api/finance/api/core/settlement-center/...`）永远对不上前端 `/api/core/settlement-center/...`，改为最多三次剥（`api` 段 + 服务段）。③ 模板残片只在 `${` 后没有 `}` 时才算残片、才截断；闭合的 `${...}` 交给 `normalize` 归一为 `{}`，否则 `/x/${id}/y` 会被误截成 `/x`，丢掉静态段也丢了引用。④ 反向核对（前端调了、后端没有）按 svc 单独做才成立：finance 前台 ↔ finance 后端 29→6，仅 1 条真 404（`GET /voucher-templates/export` 前端漏 templateId），其余归属 erp/crm；处置清单见 `docs/design/fe-bind-pool-finance-offline-decisions.md`。候选 709 → 611（P1 106→88、P2 22→9、下线 581→514、占位 147→177）。
> ㉓ **`.route()` 的 handler 用模块限定写法时整条漏抓（候选 611 → 615，后端路由 5710 → 5787）**：`ROUTE_RE` 原来只认 `.route("/x", get(h))`，而 `svc/finance/src/modules/mod.rs` 这类大装配一律写 `.route("/x", axum::routing::get(h))`（多行缩进形式），整段没被识别——finance 的 Router 路由只解析出 55 条，实际三百多条。正则加上可选 `axum::routing::` / `routing::` 前缀后补回 77 条净增（含与 utoipa 同键去重），占位 177 不变、豁免 20→22。这一步直接推翻了先前「`/periods/close`、`/ar/aging`、`/reports/aging-analysis` 是契约错位、线上 404」的判断：这些路由在 axum 装配里都存在（`mod.rs:11272`、`11671`），前端调的是活的端点。**判「后端没有」必须 Router 装配与 utoipa 两边合并，只看 utoipa 会把 axum 装配的路由全部当成不存在。**
> ㉔ **finance 技术端点收口（候选 615 → 594）**：CQRS（`/finance/cqrs/*`）、审计引擎（`audit-v52/*`）、Saga（`sagas/*`、`events/process`）、流水线统计（`pipeline/stats`）共 21 条，消费方是内部编排与事件总线，不是业务前端。写进非前端豁免后池减 21（下线 518→497、豁免 22→43）。这批端点多数在 utoipa 里写成相对路径（`/finance/cqrs/*`、`/sagas/{saga_id}`、`/pipeline/stats`），豁免条目 raw 与带 `/api/finance` 前缀两种写法都列，避免将来前缀修正后豁免静默失效。前端 api 调用 7078→7076，是 `voucherTemplate` 死方法改正后少了两条模板字面量。
> ㉕ **全仓反向核对首轮（363 条，结论待 baseURL 归一后定案）**：把「前端调了、后端没有」从单 svc 扩到全仓，得到 363 条，但直接看数字会误判——前端 base 比服务名多一层子模块（`apps/web/src/config/runtime.ts`：`notification → /api/communication/notification`、`file → /api/core/file`、`flow → /api/core/flow`），而 `normalize` 只剥固定服务段，于是 `notification` 一族（topics/groups/providers/push-config 等 40+ 条）被算成 miss，实测后端 `svc/communication/src/main.rs` 里 `/notification/push-config` 等路由都在、能通，是假 miss。真需要排查的是两组：`flow/form-definitions`、`flow/form-instances`（`svc/` 下没有任何服务注册 form 相关路由，疑似真缺）；`notification-templates/*`（模板能力在 `svc/communication/src/notification.rs`，但没有 `/notification-templates` 这段前缀）。这一步已落地：脚本新增独立入口 `--reverse-audit`（不改变主池口径与基线），一条前端调用只要任一变体（含 baseURL 补全后的全路径）在后端键集里存在就算已绑定，判据用全仓联合而非按 svc 精确匹配（前端目录名与服务名并不一一对应：workflow→unified-core、bi→analytics、notification→communication，按 svc 精确判定会造出 2140 条假 miss）。实测结果 **547 条**：`workflow` 234、`notification` 137、`hrm` 35、`scm` 24、`automation` 18、`im` 14、`master-data`/`ai` 10、`lims`/`rd` 9。抽样看这批不是「后端缺能力」，而是**前端路径与后端装配对不上**：`GET /api/core/flow/analysis/departments` 在后端是 `/monitor/analysis/departments`（`svc/unified-core/src/routes/flow.rs:308`），少一段 `monitor`；notification 一族同样是前端 base 多了子模块段。所以可信的说法是「全仓 0 个『后端根本没有这个能力』，但有 547 条路径级不一致待逐域对齐」，下一步按 svc 分域做，workflow 与 notification 两域占 371 条。
> **P1 88 条已整理成待决清单**（⑲⑳㉑㉒ 口径后 83→100→106→88，A/B/C/D 拆分待按新基线重算）：`docs/design/fe-bind-pool-p1-decisions.md`——按 svc 列前端现状与建议（A 补前端约 50 / B 契约对齐约 9 / C 后端下线约 6 / D 待业务约 14）。这张表不再是口径问题，是排期问题。
> **lims/hrm 剩余 4 条真缺口**：`POST /barcodes/{id}/print`（前端只有集合版 `POST /barcodes/print`）、`POST /rfid-tags/{tag_id}/assign/{sample_id}`（前端是 `POST /rfid-tags/assign` 走请求体）、`POST /lims/calibration-records`（前端无创建调用）、`POST /payroll-details`（前端只在报表页弱引用该 id，无创建调用）。
> **unified-core 剩余 21 条是真实缺口**（走完前缀表后仍无前端调用）：`/tenant/onboard` 与 tenant 模块启停 3 条、`/internal/usage/collect`、`/iam/users/{id}/company-scopes` PUT、`/login-log/logs` POST 与 batch-delete、`/automation/variables/{key}` PUT/DELETE 与 designer canvas 3 条；flow 域 `monitor/instances/{id}/complete`（前端有 `force-complete`，路径名不一致）、`instances/{id}/approve|reject`、`workflows/{id}/publish|unpublish`（前端只有 deploy/activate/deactivate，`delegates/{id}` 与 `categories/{id}` 的 PUT/DELETE 已由工厂 `/{id}` 补登记绑上）；`business-tools/permissions` bulk/import/batch、`audit-logs/retention/policy` PUT。这批同样要业务拍板补前端或下线。
> **erp 剩余 23 条是真实缺口（不是扫描盲区）**：addressbook 分组/收藏/标签/批量/导入校验/导出任务 18 条——前端只有 `/addressbook/export`（同步）、`/addressbook/batch/delete`、`/addressbook/import/execute` 三条绑定，通讯录的分组、收藏、标签、批量打标、导入预校验、异步导出全部未实现；company-settings 的 PUT/DELETE 3 条——前端只有 GET；consolidation 内部往来 confirm/dispute 2 条——前端只有列表/详情 GET。这批要业务决定是补前端还是下线。
>
> ⚠️ **v75 已被 v76 取代（2026-12-07）**：候选 **1030**（P0 5 / P1 160 / P2 49 / 下线候选 816），另列占位/别名 221、契约兜底桩 33、非前端绑定豁免 26，后端路由 6402（utoipa + Router::route，按 svc+method+path 去重后 6351）× 前端 api 调用 3702。
> - CSV：`artifacts/audit/orphan-review/v75-rebuild-master.csv`
> - 摘要：`artifacts/audit/orphan-review/v75-rebuild-summary.md`
> - 命令：`python3 scripts/rebuild-to-bind-pool.py --tag v75`（7 秒，纯静态扫描，不连库）
> - 豁免清单：`docs/design/fe-bind-pool-non-frontend-exempt.json`（管理端 / 运维探针 / WebSocket / SSE / MCP，有意不绑前端，单列不进优先级）
>
> v75 相对 v74 的口径修正：① 方法解析支持 `security(...), post,` 这种裸关键字夹在参数后的写法——此前写端点被误判成 GET，导致 P0/P1 失真；② 同一端点按 svc+method+path 去重，移除 1376 条重复行（utoipa 与 Router::route 双抽）；③ 新增「非前端绑定」豁免，避免运维/管理端端点长期堆在「下线候选」里干扰人工判断；④ `_doc_*` / `_alias_*` 单列「占位/别名」——它们是 spec 占位与历史路径别名，删了会让 spec 掉条目、假缺口变多；⑤ master-data 的 `contract_fallbacks::ok/list/array` 单列「契约兜底桩」（线上 200 返回空数据，属实现未做）。

> ⚠️ **v73 已作废（2026-10-29）**：抽验 10 条确认口径过时（19 天前端大量补绑 + 路径失实）。v74 重建池（当时记录 1091–1649 候选，两处口径不一）已被 v75 取代：
> - CSV：`artifacts/audit/orphan-review/v74-rebuild-master.csv`
> - 摘要：`artifacts/audit/orphan-review/v74-rebuild-summary.md`
> - 脚本：`scripts/rebuild-to-bind-pool.py`（后端 utoipa 路由 × 前端 api 调用差集，可随时重跑刷新）
> - 下文 v73 明细保留作历史参考（抽验结论见「抽验 10 条」段）。

> 来源：`artifacts/audit/orphan-review/v73-rebuild-master.csv`（2026-10-12 重建，to_bind 332 条 = 已注册 real handler、前端未绑定）。
> 处置规则（沿用批 0 建议）：**保留（前端绑定）** / **下线（无业务价值删路由）** / **重构**。优先级自动判定：
> - **P0**：写端点 + 前端弱引用（绑定收益最高，CRUD 补全核心）
> - **P1**：写端点 + 前端无引用（后端已有，前端缺 CRUD 页）
> - **P2**：读端点 + 前端弱引用（读绑定，列表/详情接线）
> - **管理端绑定池**：reason 明确建议进入管理端（ai 平台端点，保留绑定给管理端）
> - **下线候选**：读端点 + 无引用（无绑定价值，人工确认后可删路由）

## v75 分类与分层（2026-12-05）

v75 池先按「这端点是什么」分类，再对可执行候选分层。**结论：没有可以自动批量删除的路由。**

| 分类 | 数量 | 说明 |
|---|---|---|
| P0 / P1 / P2 | 5 / 160 / 49 | 写+弱引用 / 写无引用 / 读+弱引用，需补前端绑定 |
| 下线候选 | 816 | 读+无引用，即下面三维交叉的对象 |
| 占位/别名 | 221 | `_doc_` 210（spec 占位，后端未实现，给前端联调提供契约）/ `_alias_` 11（mobile 历史路径别名） |
| 契约兜底桩 | 33 | master-data `contract_fallbacks::ok/list/array`。拆开是 15 条 route-graph 折叠假尾段兜底（真实端点已实现，修抽取器后删）、14 条 v66 预埋零消费（页面要不要需产品确认）、2 条口径待落地。台账：`docs/audit/2026-12/2026-12-05-master-data-stub-routes.md` |
| 非前端绑定 | 26 | 运维 / WS / SSE / MCP，有意不绑 |

816 条下线候选的三维交叉：

| 维度 | 分层 | 数量 |
|---|---|---|
| 前端留痕 `offline_evidence` | 无痕 / 疑似差异 | 711 / 105 |
| handler 内部引用 `internal_ref` | doc-only / spec-only / referenced | 30 / 251 / 535 |
| axum 挂载 `handler_mounted` | 未挂载 / 已挂载 | 4 / 812 |

关键交叉：

| 组合 | 数量 | 含义 |
|---|---|---|
| 无痕 + 已挂载 + referenced | 462 | 活路由，前端确实没人调；去留按业务定 |
| 无痕 + 已挂载 + spec-only | 216 | 同上；含 finance `v53–v60` 版本化契约，勿删 |
| 疑似差异 + 已挂载（referenced / spec-only） | 71 / 34 | 前端有相近路径，先查是否已迁移 |
| 未挂载 | 4 | 判据边界，逐条人工确认 |

全池唯一确认可删的 1 条：`unified-core GET /api/core/doc/workspaces`（`list_workspaces_stub`，未挂载、前端无留痕、除注册外无引用）。

未挂载残余 4 条（判据边界，需人看）：`ai GET /api/ai/vectors/{id}`（handler 抽成 `get`，需核实注册形态）、`master-data GET /lineage/{id}/downstream/{tail}`（桩尾段未匹配，实际仍应归兜底桩）、`plugin-registry GET /api/plugins/my`（handler `_plugins_my_get` 未按 `_doc_`/`_alias_` 前缀命名）、`unified-core` 上述 stub。

用途定位：这个池回答「哪些端点前端没绑、要不要补前端」，不回答「哪些路由能删」。

复现与取用：

- `awk -F, '$2=="下线候选" && $10=="无痕" && $12=="yes"'` → 前端无引用但仍是活路由（业务决定去留）；
- `awk -F, '$2=="契约兜底桩"'` → master-data 待实现清单；
- `awk -F, '$2=="占位/别名"'` → spec 占位与别名。

## ⚠️ 抽验 10 条结论（2026-10-29，全量立项前必读）

> 抽样 10 条跨 5 服务（mobile/unified-core/ai/analytics/ehs/finance/wms/integration），逐条核对后端 handler 真实性 + 前端绑定实际状态。

| # | 端点 | 后端 | 前端实际 | 池子声称 | 判定 |
|---|---|---|---|---|---|
| 1 | GET /mobile-tasks | ✅ shared/mod.rs | ✅ **api + MobileTaskListPage 页面 + 2 测试已存在** | weak | **口径失实：已完整绑定，应移出池** |
| 2 | POST /mobile/scan/barcode | ✅ 实际路由 **`/scan/barcode`**（scan.rs:189） | ✅ **apps/mobile scan.ts scanApi.scanBarcode 已绑** | weak | **路径列不准；已绑定** |
| 3 | POST /api/core/doc/documents | ✅ modules/doc/handlers.rs | ⚠️ 仅菜单/配置/apiPath 测试引用，无真实 api 调用 | weak | 弱引用属实，**真待绑** |
| 4 | GET /api/core/file/download/{id} | ✅ modules/file/download.rs download_file | ❌ 前端 0 引用 | weak | **weak 失实（实为无引用）；后端真实** |
| 5 | GET /api/ai/agent/tools | ✅ routes.rs | ⚠️ 前端绑 **`/dsh/agent/tools`**（不同端点，dshAgent.ts:232） | none | **重复端点嫌疑，待定合理（建议合并/下线其一）** |
| 6 | GET /api/bi/analysis | ❌ **后端无此路由**（实际 `/api/bi/report`，self_service_report.rs） | ⚠️ BiIndexPage 页面文件 | weak | **池子失实：analytics 段 4 条路径均不存在** |
| 7 | PUT /api/ehs/hazardous-materials/{id}/msds | ✅ modules/hazardous_material.rs | ✅ **前端 hazardousMaterial.ts + reactQuery 已绑** | weak | **api 已存在，绑定状态存疑** |
| 8 | GET /finance/accounts/code/{code} | ✅ modules/mod.rs | ❌ 前端 0 引用 | weak | **weak 失实（实为无引用）；后端真实** |
| 9 | GET /api/wms/inventory-alerts | ✅ modules/inventory_alert.rs | ✅ **前端 inventoryAlert.ts 全套已绑 + 单测** | none | **口径失实：api 已完整绑定，应移出池** |
| 10 | POST /api/integration/mes-erp/sync/erp-to-mes | ✅ routes.rs + handlers/mes_erp.rs | ⚠️ 前端绑 **`/mes-erp/{id}/sync`**（sync.ts:61，通用方向） | weak | **方向性端点未绑（api 有通用版）** |

### 抽验结论：池子口径不可直接全量立项

1. **后端 handler 真实性 9/10**：唯一例外 analytics 段 4 条 `/api/bi/analysis`（实际路由为 `/api/bi/report`）——池子该段基于过期契约，**路径整体失实**。
2. **前端绑定状态偏差显著（~50%）**：3 条已完整绑定（mobile-tasks / wms inventory-alerts / mobile scan）应移出池；2 条实为无引用（weak 失实）；2 条为端点差异（ai 重复 / integration 方向性）；仅 2 条为真待绑（doc/documents、ehs 类弱引用待核）。
3. **根因**：池子基于 **2026-10-12 v73 快照**，19 天来前端大量补绑（FE-17 阶段 2-4 + 各模块 api 收口）；源 CSV `artifacts/audit/orphan-review/v73-rebuild-master.csv` 现已丢失（批 0 留痕文档已声明原始 CSV 丢失）。
4. **建议（不批量立项）**：① 抽验确认的真待绑项（doc/documents 等）**小批量试点绑定**验证价值；② 池子需**重新快照**（需重建审计脚本：后端 route 扫描 + 前端 api 引用扫描）方可全量立项；③ analytics 段路径修正为 `/api/bi/report`；ai `/api/ai/agent/tools` 与 `/dsh/agent/tools` 择一收敛。


## ai（10 条）

| 优先级 | 方法 | 路径 | operationId | 前端引用 | 写库 | v73 倾向 |
|---|---|---|---|---|---|---|
| 管理端绑定池 | GET | /ai/ | home | weak | none | 保留 |
| 管理端绑定池 | POST | /api/ai/agent/run | agent_run | none | none | 待定 |
| 管理端绑定池 | GET | /api/ai/agent/tools | list_agent_tools | none | none | 待定 |
| 管理端绑定池 | GET | /api/ai/connectors | list_connectors | none | none | 待定 |
| 管理端绑定池 | POST | /api/ai/connectors/create | create_connector | none | none | 待定 |
| 管理端绑定池 | POST | /api/ai/connectors/delete | delete_connector | none | none | 待定 |
| 管理端绑定池 | GET | /api/ai/connectors/get | get_connector | none | none | 待定 |
| 管理端绑定池 | POST | /api/ai/connectors/query | query_data | none | none | 待定 |
| 管理端绑定池 | GET | /api/ai/connectors/test | test_connector | none | none | 待定 |
| 管理端绑定池 | POST | /api/ai/connectors/update | update_connector | none | none | 待定 |

## analytics（4 条）

| 优先级 | 方法 | 路径 | operationId | 前端引用 | 写库 | v73 倾向 |
|---|---|---|---|---|---|---|
| P2 | GET | /api/bi/analysis | list_analyses | weak | none | 保留 |
| P2 | POST | /api/bi/analysis | create_analysis | weak | none | 保留 |
| P2 | GET | /api/bi/analysis/{id} | get_analysis | weak | none | 保留 |
| P2 | POST | /api/bi/analysis/{id}/execute | execute_analysis | weak | none | 保留 |

## billing（8 条）

| 优先级 | 方法 | 路径 | operationId | 前端引用 | 写库 | v73 倾向 |
|---|---|---|---|---|---|---|
| 管理端绑定池 | GET | /billing/invoices/{tenant_id} | list_invoices | weak | none | 保留 |
| 管理端绑定池 | GET | /billing/plans | list_plans | weak | none | 保留 |
| 管理端绑定池 | GET | /billing/plans/{id} | get_plan | weak | none | 保留 |
| 管理端绑定池 | POST | /billing/subscriptions | create_subscription | weak | none | 保留 |
| 管理端绑定池 | GET | /billing/subscriptions/{tenant_id} | get_subscription | weak | none | 保留 |
| 管理端绑定池 | PUT | /billing/subscriptions/{tenant_id} | cancel_subscription | weak | none | 保留 |
| 管理端绑定池 | GET | /billing/usage/{tenant_id} | get_usage_summary | weak | none | 保留 |
| 管理端绑定池 | POST | /billing/usage/{tenant_id}/{metric_type} | record_usage | weak | none | 保留 |

## communication（2 条）

| 优先级 | 方法 | 路径 | operationId | 前端引用 | 写库 | v73 倾向 |
|---|---|---|---|---|---|---|
| 管理端绑定池 | GET | /communication/notify/list | list_notifications | none | write | 待定 |
| 管理端绑定池 | POST | /communication/notify/send | send_notification | none | write | 待定 |

## ehs（102 条）

| 优先级 | 方法 | 路径 | operationId | 前端引用 | 写库 | v73 倾向 |
|---|---|---|---|---|---|---|
| P0 | GET | /api/ehs/checks/plans/{plan_id}/items | list_plan_items | weak | write | 保留 |
| P0 | GET | /api/ehs/environmental-compliance/regulations/categories | list_regulation_categories | weak | write | 保留 |
| P0 | PUT | /api/ehs/hazardous-materials/{id}/msds | update_material_msds | weak | write | 保留 |
| P0 | GET | /api/ehs/occupational-disease/cases | list_disease_cases | weak | write | 保留 |
| P0 | POST | /api/ehs/occupational-disease/cases | create_disease_case | weak | write | 保留 |
| P0 | GET | /api/ehs/occupational-disease/cases/{id} | get_disease_case | weak | write | 保留 |
| P0 | PUT | /api/ehs/occupational-disease/cases/{id} | update_disease_case | weak | write | 保留 |
| P0 | DELETE | /api/ehs/occupational-disease/cases/{id} | delete_disease_case | weak | write | 保留 |
| P0 | GET | /api/ehs/occupational-disease/detections | list_detection_records | weak | write | 保留 |
| P0 | POST | /api/ehs/occupational-disease/detections | create_detection_record | weak | write | 保留 |
| P0 | GET | /api/ehs/occupational-disease/detections/{id} | get_detection_record | weak | write | 保留 |
| P0 | DELETE | /api/ehs/occupational-disease/detections/{id} | delete_detection_record | weak | write | 保留 |
| P0 | GET | /api/ehs/occupational-disease/factor-types | list_factor_types | weak | write | 保留 |
| P0 | GET | /api/ehs/occupational-disease/factors | list_hazard_factors | weak | write | 保留 |
| P0 | POST | /api/ehs/occupational-disease/factors | create_hazard_factor | weak | write | 保留 |
| P0 | GET | /api/ehs/occupational-disease/factors/{id} | get_hazard_factor | weak | write | 保留 |
| P0 | PUT | /api/ehs/occupational-disease/factors/{id} | update_hazard_factor | weak | write | 保留 |
| P0 | DELETE | /api/ehs/occupational-disease/factors/{id} | delete_hazard_factor | weak | write | 保留 |
| P0 | GET | /api/ehs/occupational-disease/protection-measures | list_protection_measures | weak | write | 保留 |
| P0 | POST | /api/ehs/occupational-disease/protection-measures | create_protection_measure | weak | write | 保留 |
| P0 | GET | /api/ehs/occupational-disease/protection-measures/{id} | get_protection_measure | weak | write | 保留 |
| P0 | PUT | /api/ehs/occupational-disease/protection-measures/{id} | update_protection_measure | weak | write | 保留 |
| P0 | DELETE | /api/ehs/occupational-disease/protection-measures/{id} | delete_protection_measure | weak | write | 保留 |
| P0 | GET | /api/ehs/occupational-disease/statistics | get_disease_statistics | weak | write | 保留 |
| P0 | PUT | /api/ehs/sync/configs | update_sync_configs | weak | write | 保留 |
| P0 | GET | /api/ehs/training | list_trainings | weak | write | 保留 |
| P0 | POST | /api/ehs/training | create_training | weak | write | 保留 |
| P0 | GET | /api/ehs/training/{id} | get_training | weak | write | 保留 |
| P0 | PUT | /api/ehs/training/{id} | update_training | weak | write | 保留 |
| P0 | DELETE | /api/ehs/training/{id} | delete_training | weak | write | 保留 |
| P1 | GET | /api/ehs/drills/plans | list_drill_plans | none | write | 待定 |
| P1 | POST | /api/ehs/drills/plans | create_drill_plan | none | write | 待定 |
| P1 | GET | /api/ehs/drills/plans/{id} | get_drill_plan | none | write | 待定 |
| P1 | PUT | /api/ehs/drills/plans/{id} | update_drill_plan | none | write | 待定 |
| P1 | DELETE | /api/ehs/drills/plans/{id} | delete_drill_plan | none | write | 待定 |
| P1 | GET | /api/ehs/drills/records | list_drill_records | none | write | 待定 |
| P1 | POST | /api/ehs/drills/records | create_drill_record | none | write | 待定 |
| P1 | GET | /api/ehs/drills/records/{id} | get_drill_record | none | write | 待定 |
| P1 | PUT | /api/ehs/drills/records/{id} | update_drill_record | none | write | 待定 |
| P1 | DELETE | /api/ehs/drills/records/{id} | delete_drill_record | none | write | 待定 |
| P1 | POST | /api/ehs/drills/records/{id}/evaluation | create_drill_evaluation | none | write | 待定 |
| P1 | GET | /api/ehs/drills/records/{id}/problems | list_drill_problems | none | write | 待定 |
| P1 | POST | /api/ehs/drills/records/{id}/problems | create_drill_problem | none | write | 待定 |
| P1 | PUT | /api/ehs/drills/records/{id}/problems/{problem_id} | update_drill_problem | none | write | 待定 |
| P1 | GET | /api/ehs/drills/statistics | get_drill_statistics | none | write | 待定 |
| P1 | GET | /api/ehs/drills/types | list_drill_types | none | write | 待定 |
| P1 | GET | /api/ehs/emergency-plans | ehs_list_plans_api_ehs_emergency-plans | none | write | 待定 |
| P1 | POST | /api/ehs/emergency-plans | ehs_create_plan_api_ehs_emergency-plans | none | write | 待定 |
| P1 | GET | /api/ehs/emergency-plans/categories | list_plan_categories | none | write | 待定 |
| P1 | GET | /api/ehs/emergency-plans/{id} | ehs_get_plan_api_ehs_emergency-plans_{id} | none | write | 待定 |
| P1 | PUT | /api/ehs/emergency-plans/{id} | ehs_update_plan_api_ehs_emergency-plans_{id} | none | write | 待定 |
| P1 | DELETE | /api/ehs/emergency-plans/{id} | ehs_delete_plan_api_ehs_emergency-plans_{id} | none | write | 待定 |
| P1 | POST | /api/ehs/emergency-plans/{id}/approve | approve_plan | none | write | 待定 |
| P1 | POST | /api/ehs/emergency-plans/{id}/submit-approval | submit_plan_approval | none | write | 待定 |
| P1 | GET | /api/ehs/emergency-plans/{id}/supplies | list_plan_supplies | none | write | 待定 |
| P1 | POST | /api/ehs/emergency-plans/{id}/supplies | add_plan_supply | none | write | 待定 |
| P1 | DELETE | /api/ehs/emergency-plans/{id}/supplies/{supply_id} | delete_plan_supply | none | write | 待定 |
| P1 | GET | /api/ehs/emergency-plans/{id}/versions | list_plan_versions | none | write | 待定 |
| P1 | POST | /api/ehs/emergency-plans/{id}/versions | create_new_version | none | write | 待定 |
| P1 | GET | /api/ehs/environmental-compliance/evaluations | list_evaluations | none | write | 待定 |
| P1 | POST | /api/ehs/environmental-compliance/evaluations | create_evaluation | none | write | 待定 |
| P1 | GET | /api/ehs/environmental-compliance/evaluations/{id} | get_evaluation | none | write | 待定 |
| P1 | PUT | /api/ehs/environmental-compliance/evaluations/{id} | update_evaluation | none | write | 待定 |
| P1 | DELETE | /api/ehs/environmental-compliance/evaluations/{id} | delete_evaluation | none | write | 待定 |
| P1 | GET | /api/ehs/environmental-compliance/incidents | list_incidents | none | write | 待定 |
| P1 | POST | /api/ehs/environmental-compliance/incidents | create_incident | none | write | 待定 |
| P1 | GET | /api/ehs/environmental-compliance/incidents/{id} | get_incident | none | write | 待定 |
| P1 | PUT | /api/ehs/environmental-compliance/incidents/{id} | update_incident | none | write | 待定 |
| P1 | DELETE | /api/ehs/environmental-compliance/incidents/{id} | delete_incident | none | write | 待定 |
| P1 | GET | /api/ehs/environmental-compliance/statistics | get_compliance_statistics | none | write | 待定 |
| P1 | GET | /api/ehs/hazardous-materials/statistics | get_material_statistics | none | write | 待定 |
| P1 | GET | /api/ehs/hazardous-materials/stock-records | list_stock_records | none | write | 待定 |
| P1 | POST | /api/ehs/hazardous-materials/stock-records/stock-in | create_stock_in | none | write | 待定 |
| P1 | POST | /api/ehs/hazardous-materials/stock-records/stock-out | create_stock_out | none | write | 待定 |
| P1 | GET | /api/ehs/hazardous-materials/stock-records/{id} | get_stock_record | none | write | 待定 |
| P1 | GET | /api/ehs/hazardous-materials/{id}/stocks | list_material_stocks | none | write | 待定 |
| P1 | GET | /api/ehs/hazards/{id}/controls | list_control_measures | none | write | 待定 |
| P1 | POST | /api/ehs/issues/{id}/approval/approve | approve_hazard | none | write | 待定 |
| P1 | POST | /api/ehs/issues/{id}/approval/reject | reject_hazard | none | write | 待定 |
| P1 | POST | /api/ehs/issues/{id}/approval/start | start_hazard_approval | none | write | 待定 |
| P1 | GET | /api/ehs/occupational-health/abnormalities | list_abnormalities | none | write | 待定 |
| P1 | PUT | /api/ehs/occupational-health/abnormalities/{id} | update_abnormality | none | write | 待定 |
| P1 | GET | /api/ehs/occupational-health/exam-plans | list_exam_plans | none | write | 待定 |
| P1 | POST | /api/ehs/occupational-health/exam-plans | create_exam_plan | none | write | 待定 |
| P1 | GET | /api/ehs/occupational-health/exam-plans/{id} | get_exam_plan | none | write | 待定 |
| P1 | PUT | /api/ehs/occupational-health/exam-plans/{id} | update_exam_plan | none | write | 待定 |
| P1 | DELETE | /api/ehs/occupational-health/exam-plans/{id} | delete_exam_plan | none | write | 待定 |
| P1 | GET | /api/ehs/occupational-health/exam-records | list_exam_records | none | write | 待定 |
| P1 | POST | /api/ehs/occupational-health/exam-records | create_exam_record | none | write | 待定 |
| P1 | GET | /api/ehs/occupational-health/exam-records/{id} | get_exam_record | none | write | 待定 |
| P1 | PUT | /api/ehs/occupational-health/exam-records/{id} | update_exam_record | none | write | 待定 |
| P1 | DELETE | /api/ehs/occupational-health/exam-records/{id} | delete_exam_record | none | write | 待定 |
| P1 | GET | /api/ehs/occupational-health/exam-types | list_exam_types | none | write | 待定 |
| P1 | POST | /api/ehs/sync/accident-to-lims | sync_accident_to_lims | none | write | 待定 |
| P1 | POST | /api/ehs/sync/hazard-to-qms | sync_hazard_to_qms | none | write | 待定 |
| 管理端绑定池 | GET | /api/ehs/environmental-compliance/monitoring | list_monitor_records | none | write | 待定 |
| 管理端绑定池 | POST | /api/ehs/environmental-compliance/monitoring | create_monitor_record | none | write | 待定 |
| 管理端绑定池 | GET | /api/ehs/environmental-compliance/monitoring/types | list_monitor_types | none | write | 待定 |
| 管理端绑定池 | GET | /api/ehs/environmental-compliance/monitoring/{id} | get_monitor_record | none | write | 待定 |
| 管理端绑定池 | DELETE | /api/ehs/environmental-compliance/monitoring/{id} | delete_monitor_record | none | write | 待定 |
| 管理端绑定池 | DELETE | /api/ehs/sync-records/{id} | ehs_delete_sync_record | weak | write | 保留 |
| 管理端绑定池 | POST | /api/ehs/sync-records/{id}/retry | ehs_retry_sync | none | write | 待定 |

## erp（1 条）

| 优先级 | 方法 | 路径 | operationId | 前端引用 | 写库 | v73 倾向 |
|---|---|---|---|---|---|---|
| P0 | GET | /erp/addressbook/export | export_contacts | weak | write | 保留 |

## finance（27 条）

| 优先级 | 方法 | 路径 | operationId | 前端引用 | 写库 | v73 倾向 |
|---|---|---|---|---|---|---|
| P0 | GET | /finance/accounts/code/{code} | get_account_by_code | weak | write | 保留 |
| P0 | GET | /finance/balance-sheet/{period} | get_balance_sheet | weak | write | 保留 |
| P0 | GET | /finance/budgets | list_budgets | weak | write | 保留 |
| P0 | POST | /finance/budgets | create_budget | weak | write | 保留 |
| P0 | GET | /finance/budgets/{id} | get_budget | weak | write | 保留 |
| P0 | PUT | /finance/budgets/{id} | update_budget | weak | write | 保留 |
| P0 | DELETE | /finance/budgets/{id} | delete_budget | weak | write | 保留 |
| P0 | GET | /finance/cash-flow/{period} | get_cash_flow | weak | write | 保留 |
| P0 | GET | /finance/expenses | list_expenses | weak | write | 保留 |
| P0 | POST | /finance/expenses | create_expense | weak | write | 保留 |
| P0 | GET | /finance/expenses/{id} | get_expense | weak | write | 保留 |
| P0 | PUT | /finance/expenses/{id} | update_expense | weak | write | 保留 |
| P0 | DELETE | /finance/expenses/{id} | delete_expense | weak | write | 保留 |
| P0 | GET | /finance/income-statement/{period} | get_income_statement | weak | write | 保留 |
| P0 | GET | /finance/ledger | get_ledger | weak | write | 保留 |
| P0 | POST | /finance/payables/batch | batch_create_payables_handler | weak | write | 保留 |
| P0 | POST | /finance/receivables/batch | batch_create_receivables_handler | weak | write | 保留 |
| P0 | GET | /finance/reports/balance-sheet/export | export_balance_sheet_report | weak | write | 保留 |
| P0 | GET | /finance/reports/cash-flow/export | export_cash_flow_report | weak | write | 保留 |
| P0 | GET | /finance/reports/income-statement/export | export_income_statement_report | weak | write | 保留 |
| P0 | GET | /finance/trial-balance/{period} | get_trial_balance | weak | write | 保留 |
| P0 | GET | /finance/voucher-generation-rules/{ruleId} | get_generation_rule_handler | weak | write | 保留 |
| P0 | GET | /finance/voucher-templates/{templateId}/entries | list_entries | weak | write | 保留 |
| P0 | GET | /finance/voucher-templates/{templateId}/entries/{entryId} | get_entry | weak | write | 保留 |
| P0 | GET | /finance/voucher-templates/{templateId}/export | export_template | weak | write | 保留 |
| P0 | POST | /finance/vouchers/export | export_vouchers | weak | write | 保留 |
| P0 | POST | /finance/vouchers/{id}/unpost | unpost_voucher | weak | write | 保留 |

## flow（12 条）

| 优先级 | 方法 | 路径 | operationId | 前端引用 | 写库 | v73 倾向 |
|---|---|---|---|---|---|---|
| 管理端绑定池 | GET | /api/core/flow/approvals/pending | list_pending_approvals | weak | write | 保留 |
| 管理端绑定池 | POST | /api/core/flow/approvals/{id}/approve | approve_task | weak | write | 保留 |
| 管理端绑定池 | POST | /api/core/flow/approvals/{id}/reject | reject_task | weak | write | 保留 |
| 管理端绑定池 | POST | /api/core/flow/instances/{id}/approve | approve_instance | weak | write | 保留 |
| 管理端绑定池 | POST | /api/core/flow/instances/{id}/reject | reject_instance | weak | write | 保留 |
| 管理端绑定池 | POST | /api/core/flow/instances/{id}/start | start_instance | weak | write | 保留 |
| 管理端绑定池 | POST | /api/core/flow/workflows | create_workflow | weak | write | 保留 |
| 管理端绑定池 | GET | /api/core/flow/workflows/{id} | get_workflow | weak | write | 保留 |
| 管理端绑定池 | PUT | /api/core/flow/workflows/{id} | update_workflow | weak | write | 保留 |
| 管理端绑定池 | DELETE | /api/core/flow/workflows/{id} | delete_workflow | weak | write | 保留 |
| 管理端绑定池 | POST | /api/core/flow/workflows/{id}/publish | publish_workflow | weak | write | 保留 |
| 管理端绑定池 | POST | /api/core/flow/workflows/{id}/unpublish | unpublish_workflow | weak | write | 保留 |

## gis（10 条）

| 优先级 | 方法 | 路径 | operationId | 前端引用 | 写库 | v73 倾向 |
|---|---|---|---|---|---|---|
| P0 | GET | /gis/locations | list_locations | weak | write | 保留 |
| P0 | GET | /gis/locations/{id} | get_location | weak | write | 保留 |
| P1 | GET | /gis/devices | list_devices | none | write | 待定 |
| P1 | GET | /gis/devices/{id} | get_device | none | write | 待定 |
| P1 | POST | /gis/locations/create | create_location | none | write | 待定 |
| P1 | GET | /gis/maps | list_maps | none | write | 待定 |
| P1 | POST | /gis/maps/create | create_map | none | write | 待定 |
| P1 | GET | /gis/maps/{id} | get_map | none | write | 待定 |
| P1 | PUT | /gis/maps/{id} | update_map | none | write | 待定 |
| P1 | DELETE | /gis/maps/{id} | delete_map | none | write | 待定 |

## integration（22 条）

| 优先级 | 方法 | 路径 | operationId | 前端引用 | 写库 | v73 倾向 |
|---|---|---|---|---|---|---|
| 管理端绑定池 | GET | /api/integration/mes-erp/records | list_mes_erp_sync_records | weak | write | 保留 |
| 管理端绑定池 | POST | /api/integration/mes-erp/sync/erp-to-mes | sync_erp_order_to_mes | weak | write | 保留 |
| 管理端绑定池 | POST | /api/integration/mes-erp/sync/mes-to-erp | sync_mes_progress_to_erp | weak | write | 保留 |
| 管理端绑定池 | GET | /api/integration/mes-erp/{id}/logs | get_mes_erp_sync_logs | weak | write | 保留 |
| 管理端绑定池 | POST | /api/integration/mes-erp/{id}/retry | retry_mes_erp_sync | weak | write | 保留 |
| 管理端绑定池 | GET | /api/integration/mes-qms | list_mes_qms_sync_api | weak | none | 保留 |
| 管理端绑定池 | POST | /api/integration/mes-qms/defect-handling | defect_handling_api | weak | none | 保留 |
| 管理端绑定池 | GET | /api/integration/mes-qms/stats | get_mes_qms_stats_api | weak | none | 保留 |
| 管理端绑定池 | POST | /api/integration/mes-qms/sync-result | sync_quality_result_api | weak | none | 保留 |
| 管理端绑定池 | POST | /api/integration/mes-qms/sync-trace | sync_trace_chain_api | weak | none | 保留 |
| 管理端绑定池 | POST | /api/integration/mes-qms/trigger-inspection | trigger_qms_inspection_api | weak | none | 保留 |
| 管理端绑定池 | GET | /api/integration/mes-qms/{id} | get_mes_qms_sync_api | weak | none | 保留 |
| 管理端绑定池 | POST | /api/integration/mes-qms/{id}/retry | retry_mes_qms_sync_api | weak | none | 保留 |
| 管理端绑定池 | GET | /api/integration/sync/pending | get_pending | weak | write | 保留 |
| 管理端绑定池 | POST | /api/integration/sync/retry-failed | retry_failed | weak | write | 保留 |
| 管理端绑定池 | GET | /api/integration/sync/statistics | integration_get_statistics | weak | write | 保留 |
| 管理端绑定池 | POST | /api/integration/sync/tasks | create_task | weak | write | 保留 |
| 管理端绑定池 | GET | /api/integration/sync/tasks/{task_id} | integration_get_task | weak | write | 保留 |
| 管理端绑定池 | POST | /api/integration/sync/tasks/{task_id}/status | update_status | weak | write | 保留 |
| 管理端绑定池 | POST | /api/integration/sync/trigger/scm-to-wms | trigger_scm_wms | weak | write | 保留 |
| 管理端绑定池 | POST | /api/integration/sync/trigger/srm-to-scm | trigger_srm_scm | weak | write | 保留 |
| 管理端绑定池 | POST | /api/integration/sync/trigger/wms-to-crm | trigger_wms_crm | weak | write | 保留 |

## lims（6 条）

| 优先级 | 方法 | 路径 | operationId | 前端引用 | 写库 | v73 倾向 |
|---|---|---|---|---|---|---|
| P0 | POST | /lims/instruments | create_instrument | weak | write | 保留 |
| P0 | POST | /lims/reagents | create_reagent | weak | write | 保留 |
| P0 | POST | /lims/samples | register_sample | weak | write | 保留 |
| P0 | GET | /lims/samples/{id} | get_sample | weak | write | 保留 |
| P0 | POST | /lims/tasks | lims_create_task | weak | write | 保留 |
| P0 | GET | /lims/tasks/{id} | lims_get_task | weak | write | 保留 |

## lowcode（1 条）

| 优先级 | 方法 | 路径 | operationId | 前端引用 | 写库 | v73 倾向 |
|---|---|---|---|---|---|---|
| P2 | GET | /api/lowcode/designer/schema | get_designer_schema | weak | none | 保留 |

## master-data（8 条）

| 优先级 | 方法 | 路径 | operationId | 前端引用 | 写库 | v73 倾向 |
|---|---|---|---|---|---|---|
| P1 | POST | /api/master/quality-v51/ai/suggest | generate_suggestions | none | write | 待定 |
| P1 | POST | /api/master/quality-v51/auto-fix/run | apply_auto_fix | none | write | 待定 |
| P1 | GET | /api/master/quality-v51/checks | list_quality_checks | none | write | 待定 |
| P1 | POST | /api/master/quality-v51/checks | run_quality_check | none | write | 待定 |
| P1 | GET | /api/master/quality-v51/dashboard | get_quality_dashboard | none | write | 待定 |
| P1 | GET | /api/master/quality-v51/rules | list_quality_rules | none | write | 待定 |
| P1 | POST | /api/master/quality-v51/rules | create_quality_rule | none | write | 待定 |
| P1 | GET | /api/master/quality-v51/score | get_quality_score | none | write | 待定 |

## mes（2 条）

| 优先级 | 方法 | 路径 | operationId | 前端引用 | 写库 | v73 倾向 |
|---|---|---|---|---|---|---|
| P1 | GET | /api/mes/wips/{wip_id}/transfers | list_wip_transfers | none | write | 待定 |
| P1 | GET | /api/mes/work-reports/today/output | get_today_production_output | none | write | 待定 |

## mobile（10 条）

| 优先级 | 方法 | 路径 | operationId | 前端引用 | 写库 | v73 倾向 |
|---|---|---|---|---|---|---|
| P0 | GET | /mobile-tasks | get_all_tasks | weak | write | 保留 |
| P0 | POST | /mobile-tasks | mobile_create_task | weak | write | 保留 |
| P0 | GET | /mobile-tasks/{id} | mobile_get_task | weak | write | 保留 |
| P0 | PUT | /mobile-tasks/{id} | update_task | weak | write | 保留 |
| P0 | DELETE | /mobile-tasks/{id} | delete_task | weak | write | 保留 |
| P0 | GET | /mobile/patrol-records | get_all_patrol_records | weak | write | 保留 |
| P0 | POST | /mobile/patrol-records | create_patrol_record | weak | write | 保留 |
| P0 | GET | /mobile/patrol-records/{id} | get_patrol_record | weak | write | 保留 |
| P0 | POST | /mobile/scan/barcode | scan_barcode | weak | write | 保留 |
| P0 | GET | /mobile/stats/dashboard | get_dashboard_stats | weak | write | 保留 |

## monitor（38 条）

| 优先级 | 方法 | 路径 | operationId | 前端引用 | 写库 | v73 倾向 |
|---|---|---|---|---|---|---|
| 管理端绑定池 | POST | /api/monitor/alerts/acknowledge | acknowledge_alerts | weak | write | 保留 |
| 管理端绑定池 | POST | /api/monitor/alerts/resolve | resolve_alerts | weak | write | 保留 |
| 管理端绑定池 | GET | /api/monitor/alerts/statistics | get_alert_statistics | weak | write | 保留 |
| 管理端绑定池 | POST | /api/monitor/alerts/{id} | update_alert | weak | write | 保留 |
| 管理端绑定池 | GET | /api/monitor/alerts/{id}/history | get_alert_history | weak | write | 保留 |
| 管理端绑定池 | GET | /api/monitor/alerts/{id}/timeline | get_alert_timeline | weak | write | 保留 |
| 管理端绑定池 | POST | /api/monitor/performance/export | export_performance_data | weak | write | 保留 |
| 管理端绑定池 | GET | /api/monitor/performance/services | get_service_performance | weak | write | 保留 |
| 管理端绑定池 | GET | /api/monitor/performance/slow-queries | get_slow_queries | weak | write | 保留 |
| 管理端绑定池 | GET | /api/monitor/performance/summary | get_performance_summary | weak | write | 保留 |
| 管理端绑定池 | GET | /api/monitor/performance/trend | get_performance_trend | weak | write | 保留 |
| 管理端绑定池 | GET | /api/monitor/rules/{id}/advanced | get_advanced_rule | weak | write | 保留 |
| 管理端绑定池 | PUT | /api/monitor/rules/{id}/advanced | update_advanced_rule | weak | write | 保留 |
| 管理端绑定池 | POST | /api/monitor/rules/{id}/disable | disable_rule | weak | write | 保留 |
| 管理端绑定池 | POST | /api/monitor/rules/{id}/enable | enable_rule | weak | write | 保留 |
| 管理端绑定池 | GET | /api/monitor/rules/{id}/escalation | get_escalation | weak | write | 保留 |
| 管理端绑定池 | PUT | /api/monitor/rules/{id}/escalation | update_escalation | weak | write | 保留 |
| 管理端绑定池 | GET | /api/monitor/rules/{id}/routing | get_routing | weak | write | 保留 |
| 管理端绑定池 | PUT | /api/monitor/rules/{id}/routing | update_routing | weak | write | 保留 |
| 管理端绑定池 | GET | /api/monitor/rules/{id}/scheduled-trigger | get_scheduled_trigger | weak | write | 保留 |
| 管理端绑定池 | PUT | /api/monitor/rules/{id}/scheduled-trigger | update_scheduled_trigger | weak | write | 保留 |
| 管理端绑定池 | POST | /api/monitor/slos/violations/{id}/resolve | resolve_slo_violation | weak | write | 保留 |
| 管理端绑定池 | GET | /api/monitor/suppression | list_suppression_rules | none | write | 待定 |
| 管理端绑定池 | POST | /api/monitor/suppression | create_suppression_rule | none | write | 待定 |
| 管理端绑定池 | GET | /api/monitor/suppression/{id} | get_suppression_rule | none | write | 待定 |
| 管理端绑定池 | PUT | /api/monitor/suppression/{id} | update_suppression_rule | none | write | 待定 |
| 管理端绑定池 | DELETE | /api/monitor/suppression/{id} | delete_suppression_rule | none | write | 待定 |
| 管理端绑定池 | GET | /api/monitor/templates | monitor_list_templates | weak | write | 保留 |
| 管理端绑定池 | POST | /api/monitor/templates | monitor_create_template | weak | write | 保留 |
| 管理端绑定池 | GET | /api/monitor/templates/{id} | monitor_get_template | weak | write | 保留 |
| 管理端绑定池 | PUT | /api/monitor/templates/{id} | monitor_update_template | weak | write | 保留 |
| 管理端绑定池 | DELETE | /api/monitor/templates/{id} | monitor_delete_template | weak | write | 保留 |
| 管理端绑定池 | GET | /api/monitor/thresholds | list_thresholds | none | write | 待定 |
| 管理端绑定池 | POST | /api/monitor/thresholds | create_threshold | none | write | 待定 |
| 管理端绑定池 | POST | /api/monitor/thresholds/evaluate | evaluate_thresholds | none | write | 待定 |
| 管理端绑定池 | GET | /api/monitor/thresholds/{id} | get_threshold | none | write | 待定 |
| 管理端绑定池 | PUT | /api/monitor/thresholds/{id} | update_threshold | none | write | 待定 |
| 管理端绑定池 | DELETE | /api/monitor/thresholds/{id} | delete_threshold | none | write | 待定 |

## pdm（22 条）

| 优先级 | 方法 | 路径 | operationId | 前端引用 | 写库 | v73 倾向 |
|---|---|---|---|---|---|---|
| P0 | GET | /api/pdm/statistics/{id} | pdm_get_statistics | weak | write | 保留 |
| P0 | GET | /api/pdm/workflows | pdm_list_workflows | weak | write | 保留 |
| P0 | POST | /api/pdm/workflows | pdm_create_workflow | weak | write | 保留 |
| P0 | GET | /api/pdm/workflows/{id} | pdm_get_workflow | weak | write | 保留 |
| P0 | PUT | /api/pdm/workflows/{id} | pdm_update_workflow | weak | write | 保留 |
| P0 | DELETE | /api/pdm/workflows/{id} | pdm_delete_workflow | weak | write | 保留 |
| P1 | POST | /api/pdm/change-notices/{id}/approve | approve_change_notice | none | write | 待定 |
| P1 | POST | /api/pdm/change-notices/{id}/reject | reject_change_notice | none | write | 待定 |
| P1 | POST | /api/pdm/change-notices/{id}/submit | submit_change_notice | none | write | 待定 |
| P1 | GET | /api/pdm/documents/pending-approval | list_pending_documents | none | write | 待定 |
| P1 | GET | /api/pdm/documents/{id}/approval-history | get_document_approval_history | none | write | 待定 |
| P1 | POST | /api/pdm/documents/{id}/approve | start_document_approval | none | write | 待定 |
| P1 | GET | /api/pdm/versions | pdm_list_versions_api_pdm_versions | none | write | 待定 |
| P1 | POST | /api/pdm/versions | pdm_create_version_api_pdm_versions | none | write | 待定 |
| P1 | GET | /api/pdm/versions/{id} | pdm_get_version_api_pdm_versions_{id} | none | write | 待定 |
| P1 | PUT | /api/pdm/versions/{id} | pdm_update_version_api_pdm_versions_{id} | none | write | 待定 |
| P1 | DELETE | /api/pdm/versions/{id} | pdm_delete_version_api_pdm_versions_{id} | none | write | 待定 |
| P1 | GET | /api/pdm/workflow-instances | list_workflow_instances | none | write | 待定 |
| P1 | GET | /api/pdm/workflow-instances/{id} | get_workflow_instance | none | write | 待定 |
| P1 | POST | /api/pdm/workflow-instances/{id}/advance | advance_workflow | none | write | 待定 |
| P1 | POST | /api/pdm/workflows/start | start_workflow | none | write | 待定 |
| P2 | GET | /pdm/ | pdm__home | weak | none | 保留 |

## portal（9 条）

| 优先级 | 方法 | 路径 | operationId | 前端引用 | 写库 | v73 倾向 |
|---|---|---|---|---|---|---|
| P0 | GET | /portal/announcements | get_announcements | weak | write | 保留 |
| P0 | POST | /portal/announcements | portal_create_announcement | weak | write | 保留 |
| P0 | GET | /portal/dashboard/stats | portal_get_dashboard_stats | weak | write | 保留 |
| P0 | GET | /portal/todos | get_todos | weak | write | 保留 |
| P0 | POST | /portal/todos | add_todo | weak | write | 保留 |
| P2 | GET | /portal/navigation/menu | get_navigation_menu | weak | none | 保留 |
| P2 | GET | /portal/notifications | portal_get_notifications | weak | none | 保留 |
| P2 | GET | /portal/services | list_services | weak | none | 保留 |
| P2 | GET | /portal/user | get_user_info | weak | none | 保留 |

## rd（1 条）

| 优先级 | 方法 | 路径 | operationId | 前端引用 | 写库 | v73 倾向 |
|---|---|---|---|---|---|---|
| 管理端绑定池 | GET | /rd/audit-logs | rd_list_audit_logs | weak | write | 保留 |

## scm（1 条）

| 优先级 | 方法 | 路径 | operationId | 前端引用 | 写库 | v73 倾向 |
|---|---|---|---|---|---|---|
| P0 | POST | /scm/purchase-orders/{id}/reject | reject_order | weak | write | 保留 |

## search（1 条）

| 优先级 | 方法 | 路径 | operationId | 前端引用 | 写库 | v73 倾向 |
|---|---|---|---|---|---|---|
| 管理端绑定池 | GET | /api/search | search_handler | weak | write | 保留 |

## ticket（10 条）

| 优先级 | 方法 | 路径 | operationId | 前端引用 | 写库 | v73 倾向 |
|---|---|---|---|---|---|---|
| P0 | GET | /ticket/sla-policies | list_sla_policies_handler | weak | write | 保留 |
| P0 | POST | /ticket/sla-policies | create_sla_policy_handler | weak | write | 保留 |
| P0 | GET | /tickets | list_tickets_handler | weak | write | 保留 |
| P0 | POST | /tickets | create_ticket_handler | weak | write | 保留 |
| P0 | GET | /tickets/stats | get_stats_handler | weak | write | 保留 |
| P0 | GET | /tickets/{id} | get_ticket_handler | weak | write | 保留 |
| P0 | PUT | /tickets/{id} | update_ticket_handler | weak | write | 保留 |
| P0 | DELETE | /tickets/{id} | delete_ticket_handler | weak | write | 保留 |
| P0 | GET | /tickets/{id}/comments | list_comments_handler | weak | write | 保留 |
| P0 | POST | /tickets/{id}/comments | add_comment_handler | weak | write | 保留 |

## unified-core（22 条）

| 优先级 | 方法 | 路径 | operationId | 前端引用 | 写库 | v73 倾向 |
|---|---|---|---|---|---|---|
| 管理端绑定池 | POST | /api/core/doc/documents | unified-core_create_document | weak | write | 保留 |
| 管理端绑定池 | PUT | /api/core/doc/documents/{document_id} | unified-core_update_document | weak | write | 保留 |
| 管理端绑定池 | GET | /api/core/file/download/{id} | download_file | weak | write | 保留 |
| 管理端绑定池 | GET | /api/core/file/files | list_files | weak | write | 保留 |
| 管理端绑定池 | GET | /api/core/file/files/received | get_received_files | weak | write | 保留 |
| 管理端绑定池 | GET | /api/core/file/files/search | search_files | weak | write | 保留 |
| 管理端绑定池 | GET | /api/core/file/files/starred | list_starred_files | weak | write | 保留 |
| 管理端绑定池 | PUT | /api/core/file/files/{id} | update_file | weak | write | 保留 |
| 管理端绑定池 | POST | /api/core/file/files/{id}/copy | copy_file | weak | write | 保留 |
| 管理端绑定池 | POST | /api/core/file/files/{id}/move | move_file | weak | write | 保留 |
| 管理端绑定池 | POST | /api/core/file/files/{id}/permission | set_file_permission | weak | write | 保留 |
| 管理端绑定池 | POST | /api/core/file/files/{id}/permissions | set_file_permissions | weak | write | 保留 |
| 管理端绑定池 | GET | /api/core/file/files/{id}/shares | get_file_shares | weak | write | 保留 |
| 管理端绑定池 | POST | /api/core/file/files/{id}/star | star_file | weak | write | 保留 |
| 管理端绑定池 | POST | /api/core/file/files/{id}/unstar | unstar_file | weak | write | 保留 |
| 管理端绑定池 | GET | /api/core/file/preview/{id} | preview_file | weak | write | 保留 |
| 管理端绑定池 | DELETE | /api/core/file/shares/{id} | delete_share | weak | write | 保留 |
| 管理端绑定池 | GET | /api/core/file/stats | get_file_stats | weak | write | 保留 |
| 管理端绑定池 | GET | /api/core/file/thumbnail/{id} | get_thumbnail | weak | write | 保留 |
| 管理端绑定池 | POST | /api/core/file/upload/multiple | upload_multiple | weak | write | 保留 |
| 管理端绑定池 | POST | /unified-core/iam/auth/login | login | weak | write | 保留 |
| 管理端绑定池 | POST | /unified-core/iam/auth/register | register | weak | write | 保留 |

## wms（3 条）

| 优先级 | 方法 | 路径 | operationId | 前端引用 | 写库 | v73 倾向 |
|---|---|---|---|---|---|---|
| P1 | GET | /api/wms/inventory-alerts | wms_list_alerts | none | write | 待定 |
| P1 | GET | /api/wms/inventory-alerts/{id} | wms_get_alert | none | write | 待定 |
| P1 | POST | /api/wms/inventory-alerts/{id}/acknowledge | acknowledge_alert | none | write | 待定 |

## 汇总

| 服务 | 条数 |
|---|---|
| ehs | 102 |
| monitor | 38 |
| finance | 27 |
| integration | 22 |
| pdm | 22 |
| unified-core | 22 |
| flow | 12 |
| ai | 10 |
| gis | 10 |
| mobile | 10 |
| ticket | 10 |
| portal | 9 |
| billing | 8 |
| master-data | 8 |
| lims | 6 |
| analytics | 4 |
| wms | 3 |
| communication | 2 |
| mes | 2 |
| erp | 1 |
| lowcode | 1 |
| rd | 1 |
| scm | 1 |
| search | 1 |

## 优先级分布

- 管理端绑定池：123 条
- P1：101 条
- P0：98 条
- P2：10 条

## 排期建议

1. **第一批（P0）**：前端按服务逐条接 CRUD 页（复用 ListPageTemplate/FormPageTemplate/CrudPage），每服务 1 批、每批独立 commit + typecheck + WCS。
2. **第二批（P1）**：后端路由已真，前端补页即可（优先核心域：scm/crm/erp/hrm/finance）。
3. **第三批（P2）**：列表/详情接线（占位页或导航入口补挂）。
4. **管理端绑定池（ai 9 条）**：AI 平台管理页接线（connectors 配置 + agent 工具/运行）。
5. 绑定进度回填本文件（勾选即核销）。
