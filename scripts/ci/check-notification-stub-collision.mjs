#!/usr/bin/env node
/**
 * 兜底路由（STUB）与真 handler 的启动期 panic 守卫。
 *
 * 为什么需要它
 * ------------
 * 2026-12-22 生产发布卡在最后一步：快车道构建成功，但 BFF 启动冒烟直接 panic
 *
 *     panicked at svc/server/src/modules/communication_real_module.rs:610:23:
 *     Overlapping method route. Handler for GET /digests already exists
 *
 * 根因：`notification_extra_router`（真 handler）在 12-17 合并进 `notification_router`
 * 之后，四组 `NOTIF_STUB_*` 兜底清单没跟着剪枝。axum 对「同方法 + 同路径」重复注册
 * 直接在启动期 panic —— 这不是运行期 500，是进程起不来，只能靠快车道冒烟挡住。
 *
 * 那次是靠人肉扫一遍 + 括号配对脚本发现 52 条冲突。下次新增真 handler 又忘剪枝，
 * 同样只会在启动期炸。所以把「同一 Router 内 STUB ∩ 真路由 = 0」固化成判据。
 *
 * 判据口径
 * --------
 * 1. 只看语义，不看字面：路径参数一律归一化成 `{}`
 *    （`/webhooks/events/{id}/deliveries` 与 `{event_id}` 是同一条路由形态）。
 *    这正是 2026-12-22 用字面 diff 漏掉 3 条的形态。
 * 2. 只在**同一个 Router** 内判：`.merge()` 进来的子 router 算同一棵树
 *    （axum 就是这么合并的）；`.nest()` 出去的是不同树，不互相影响。
 * 3. fail-closed：常量改名/被删、Router 块解析不出来、一条真路由都没扫到，
 *    一律退出码 2（判据失效），不许静默放行。
 *
 * 覆盖边界（避免后来人把它当成全量保证）
 * ----------------------------
 * - 只认**字面量**注册：`.route("<literal>", …)` 与 `for p in *_STUB_*` 的清单展开。
 *   宏生成的路由、`include!` / 另一个文件里拼装好的 Router，本条判据不覆盖；
 *   这类改动仍需在评审里人工确认是否剪掉了同名 STUB。
 * - 不跳过注释：注释里残留的 `.route("/x", get(h))` 会被当成真路由。
 *   方向是 fail-closed（宁可误红，不要漏检）——真遇上误红，说明那段注释该删。
 * - `orphan_stub_sets`（清单里已死、无真路由可撞的组）只提示、不判红。
 *   这是有意的：孤儿清单本身不 panic，只占注册位；要更严可另设告警期限。
 *
 * 用法::
 *
 *     node scripts/ci/check-notification-stub-collision.mjs            # 判当前树
 *     node scripts/ci/check-notification-stub-collision.mjs --json     # 机读
 *     node scripts/ci/check-notification-stub-collision.mjs --selftest # 自证
 *
 * 退出码：0 = 无冲突 / 1 = 发现冲突 / 2 = 判据失效（解析失败，视为红）
 */

import { readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import path from 'node:path';
import os from 'node:os';
import fs from 'node:fs';

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '../..');
const DEFAULT_TARGET = 'svc/server/src/modules/communication_real_module.rs';

/** 支持的 HTTP 方法（axum MethodRouter 上的方法名）。 */
const METHODS = ['get', 'post', 'put', 'delete', 'patch', 'head', 'options'];

/** STUB 常量命名：NOTIF_STUB_GET / IM_STUB_PUT / MAIL_STUB_DELETE … */
const STUB_RE = /\b([A-Z][A-Z0-9_]*_STUB_(?:GET|POST|PUT|DELETE|PATCH))\b/g;

/** `const NAME: &[&str] = &[ ... ];` 定义 */
const STUB_DEF_RE =
    /\bconst\s+([A-Z][A-Z0-9_]*_STUB_(?:GET|POST|PUT|DELETE|PATCH))\s*:\s*&\[&str\]\s*=\s*&\[([\s\S]*?)\];/g;

/**
 * 路径归一化：`{id}` / `{event_id}` / `{*rest}` 统一成 `{}`。
 * 只动花括号参数，其余字符原样比对（含大小写与末尾斜杠）。
 */
export function normalizePath(p) {
    return p.replace(/\{[^}]*\}/g, '{}');
}

/**
 * 从 `start` 处的 `{` 开始做括号配对（跳过字符串字面量与注释），返回配对 `}` 的下标。
 * 不处理 raw string（本文件没有 r#"…"#）。
 */
export function matchBrace(text, start) {
    if (text[start] !== '{') return -1;
    let depth = 0;
    for (let i = start; i < text.length; i += 1) {
        const c = text[i];
        if (c === '"') {
            i += 1;
            while (i < text.length) {
                if (text[i] === '\\') i += 2;
                else if (text[i] === '"') break;
                else i += 1;
            }
            continue;
        }
        if (c === '/' && text[i + 1] === '/') {
            while (i < text.length && text[i] !== '\n') i += 1;
            continue;
        }
        if (c === '/' && text[i + 1] === '*') {
            i += 2;
            while (i < text.length && !(text[i] === '*' && text[i + 1] === '/')) i += 1;
            i += 1;
            continue;
        }
        if (c === '{') depth += 1;
        else if (c === '}') {
            depth -= 1;
            if (depth === 0) return i;
        }
    }
    return -1;
}

/** 从 `(` 起做括号配对，返回配对 `)` 的下标（同上跳过字符串/注释）。 */
function matchParen(text, start) {
    let depth = 0;
    for (let i = start; i < text.length; i += 1) {
        const c = text[i];
        if (c === '"') {
            i += 1;
            while (i < text.length) {
                if (text[i] === '\\') i += 2;
                else if (text[i] === '"') break;
                else i += 1;
            }
            continue;
        }
        if (c === '/' && text[i + 1] === '/') {
            while (i < text.length && text[i] !== '\n') i += 1;
            continue;
        }
        if (c === '(') depth += 1;
        else if (c === ')') {
            depth -= 1;
            if (depth === 0) return i;
        }
    }
    return -1;
}

/**
 * 抽取 `.route("<path>", <handlers>)` 的真路由。
 * 路径不是字符串字面量的（如 `r.route(p, get(stub))` 的 STUB 注册）跳过。
 */
export function extractRoutes(text) {
    const routes = [];
    const re = /\.route\s*\(/g;
    let m;
    while ((m = re.exec(text)) !== null) {
        const open = text.indexOf('(', m.index);
        const close = matchParen(text, open);
        if (close < 0) continue;
        const args = text.slice(open + 1, close);
        const lit = args.match(/^\s*"((?:[^"\\]|\\.)*)"/);
        if (!lit) continue;
        const rawPath = lit[1];
        const verbs = new Set();
        for (const verb of METHODS) {
            if (new RegExp(`(^|[^A-Za-z0-9_])${verb}\\s*\\(`).test(args)) verbs.add(verb);
        }
        for (const verb of verbs) routes.push({ verb, path: normalizePath(rawPath), rawPath });
    }
    return routes;
}

/**
 * 抽取本文件里所有 `let <name> = …` 的 Router 绑定。
 *
 * 两种写法都要认（本文件并存）：
 *   let notification_extra_router = Router::new()…;   ← 表达式直到深度 0 的 `;`
 *   let notification_router = { … };                  ← 花括号块
 * 只认内容里出现 `Router` 的，避免把普通变量算进来。
 */
export function extractRouterBlocks(text) {
    const blocks = [];
    const re = /\blet\s+([a-z_][A-Za-z0-9_]*)\s*(?::[^=]+)?=\s*/g;
    let m;
    while ((m = re.exec(text)) !== null) {
        const from = re.lastIndex;
        let end;
        let start = from;
        if (text[from] === '{') {
            end = matchBrace(text, from);
            start = from + 1;
        } else {
            // 扫到深度 0 的 `;`
            let depth = 0;
            end = -1;
            for (let i = from; i < text.length; i += 1) {
                const c = text[i];
                if (c === '"') {
                    i += 1;
                    while (i < text.length) {
                        if (text[i] === '\\') i += 2;
                        else if (text[i] === '"') break;
                        else i += 1;
                    }
                    continue;
                }
                if (c === '/' && text[i + 1] === '/') {
                    while (i < text.length && text[i] !== '\n') i += 1;
                    continue;
                }
                if (c === '{' || c === '(' || c === '[') depth += 1;
                else if (c === '}' || c === ')' || c === ']') {
                    depth -= 1;
                    if (depth < 0) break;
                } else if (c === ';' && depth === 0) {
                    end = i;
                    break;
                }
            }
        }
        if (end < 0) continue;
        const body = text.slice(start, end);
        if (!/\bRouter\b/.test(body)) continue;
        blocks.push({ name: m[1], body, start, end });
    }
    return blocks;
}

/** 块内 `.merge(<ident>)` 引用的其他 Router 块名。 */
export function extractMerges(body) {
    const names = [];
    const re = /\.merge\s*\(\s*([a-z_][A-Za-z0-9_]*)\s*\)/g;
    let m;
    while ((m = re.exec(body)) !== null) names.push(m[1]);
    return names;
}

/** 块内 `for p in <STUB_SET>` 注册的 STUB 常量名。 */
export function extractStubRegistrations(body) {
    const names = new Set();
    const re = /for\s+\w+\s+in\s+([A-Z][A-Z0-9_]*_STUB_(?:GET|POST|PUT|DELETE|PATCH))\b/g;
    let m;
    while ((m = re.exec(body)) !== null) names.add(m[1]);
    return [...names];
}

/** 抽取 STUB 常量定义：name → ["/a", "/b"] + 行号。 */
export function extractStubDefs(text) {
    const defs = new Map();
    let m;
    STUB_DEF_RE.lastIndex = 0;
    while ((m = STUB_DEF_RE.exec(text)) !== null) {
        const list = [...m[2].matchAll(/"((?:[^"\\]|\\.)*)"/g)].map((x) => x[1]);
        const line = text.slice(0, m.index).split('\n').length;
        defs.set(m[1], { paths: list, line });
    }
    return defs;
}

/**
 * 核心判据：同一 Router 树（含 .merge() 进来的子 router）内，
 * STUB 的 (方法, 归一化路径) 与真路由不得重复。
 */
export function analyze(text) {
    const defs = extractStubDefs(text);
    if (defs.size === 0) {
        return { ok: false, parseError: '未找到任何 *_STUB_* 常量定义（常量改名/被删？判据失效）' };
    }

    const blocks = extractRouterBlocks(text);
    if (blocks.length === 0) {
        return { ok: false, parseError: '未解析出任何 Router 块（结构变了？判据失效）' };
    }
    const byName = new Map(blocks.map((b) => [b.name, b]));

    // 每个 Router 块的真路由（含 .merge 进来的子树，递归）
    const realCache = new Map();
    const collectReal = (name, seen = new Set()) => {
        if (realCache.has(name)) return realCache.get(name);
        if (seen.has(name)) return [];
        seen.add(name);
        const block = byName.get(name);
        if (!block) return [];
        const out = [...extractRoutes(block.body)];
        for (const merged of extractMerges(block.body)) {
            if (!byName.has(merged)) continue;
            out.push(...collectReal(merged, seen));
        }
        realCache.set(name, out);
        return out;
    };

    const collisions = [];
    const registered = new Set();
    let realRouteCount = 0;
    const usedBlocks = [];

    for (const block of blocks) {
        const stubs = extractStubRegistrations(block.body);
        if (stubs.length === 0) continue;
        const real = new Set(collectReal(block.name).map((r) => `${r.verb} ${r.path}`));
        realRouteCount += real.size;
        usedBlocks.push(block.name);
        for (const stubName of stubs) {
            registered.add(stubName);
            const def = defs.get(stubName);
            if (!def) {
                return {
                    ok: false,
                    parseError: `Router 块 ${block.name} 注册了 ${stubName}，但文件里没有它的定义（判据失效）`,
                };
            }
            const verb = stubName.split('_').pop().toLowerCase();
            for (const p of def.paths) {
                const key = `${verb} ${normalizePath(p)}`;
                if (real.has(key)) {
                    collisions.push({ block: block.name, stub: stubName, verb, path: p, line: def.line });
                }
            }
        }
    }

    if (registered.size === 0) {
        return { ok: false, parseError: '没有找到任何 STUB 注册循环（for p in *_STUB_*），判据失效' };
    }
    if (realRouteCount === 0) {
        return { ok: false, parseError: '注册了 STUB 的 Router 里一条真路由都没扫到（解析器失效）' };
    }

    // 定义了却没被任何 Router 注册的 STUB 常量：不算红，但要提示（避免「清单已死」无人知）
    const orphans = [...defs.keys()].filter((n) => !registered.has(n));

    return { ok: collisions.length === 0, collisions, orphans, blockNames: usedBlocks, realRouteCount, stubCount: registered.size };
}

// ────────────────────────────── CLI ──────────────────────────────

function report(text, target, json) {
    const res = analyze(text);
    if (res.parseError) {
        if (json) console.log(JSON.stringify({ status: 'error', error: res.parseError }));
        else console.error(`❌ 判据失效：${res.parseError}`);
        return 2;
    }
    if (json) {
        console.log(JSON.stringify({
            status: res.ok ? 'pass' : 'fail',
            target,
            routers: res.blockNames,
            real_routes: res.realRouteCount,
            stub_sets: res.stubCount,
            collisions: res.collisions,
            orphan_stub_sets: res.orphans,
        }, null, 2));
    } else if (res.ok) {
        console.log(
            `✔ 无冲突：${res.blockNames.join(' / ')} 内真路由 ${res.realRouteCount} 条，` +
            `STUB 清单 ${res.stubCount} 组，归一化后交集为 0`,
        );
        if (res.orphans.length > 0) {
            console.log(`  提示：已定义但未被注册的 STUB 清单 ${res.orphans.join(', ')}（清单已死，可删）`);
        }
    } else {
        console.error(`❌ 发现 ${res.collisions.length} 条 STUB 与真 handler 的重复路由（启动期会 panic）：`);
        for (const c of res.collisions) {
            console.error(`   ${c.verb.toUpperCase()} ${c.path}  [${c.stub} @ ${target}:${c.line}]`);
        }
        console.error('   修法：从对应 *_STUB_* 清单里删掉这条（真 handler 已在同一 Router 注册）。');
    }
    return res.ok ? 0 : 1;
}

function selftest() {
    const cases = [];
    const t = (name, src, expect, check) => cases.push({ name, src, expect, check });

    const stub = (get = [], post = []) => `
const NOTIF_STUB_GET: &[&str] = &[${get.map((p) => `"${p}"`).join(', ')}];
const NOTIF_STUB_POST: &[&str] = &[${post.map((p) => `"${p}"`).join(', ')}];
`;

    const router = (routes) => `
fn build() {
    let notification_router = {
        let mut r = Router::new()
${routes.map(([v, p]) => `            .route("${p}", ${v}(h))`).join('\n')};
        for p in NOTIF_STUB_GET { r = r.route(p, get(comm_stub)); }
        for p in NOTIF_STUB_POST { r = r.route(p, post(comm_stub)); }
        r.with_state(db.clone())
    };
}
`;

    t(
        '同方法同路径字面重复 -> 判红',
        stub(['/digests']) + router([['get', '/digests']]),
        1,
        (r) => r.collisions.length === 1 && r.collisions[0].verb === 'get',
    );
    t(
        '路径参数同名不同名 -> 仍判红（归一化 {x}→{}，PUT 同法）',
        `
const NOTIF_STUB_PUT: &[&str] = &["/groups/{id}/members/{sub}"];
fn build() {
    let notification_router = {
        let mut r = Router::new().route("/groups/{id}/members/{user_id}", put(h));
        for p in NOTIF_STUB_PUT { r = r.route(p, put(comm_stub)); }
        r
    };
}
`,
        1,
        (r) => r.collisions.length === 1 && r.collisions[0].stub === 'NOTIF_STUB_PUT',
    );
    t(
        '同名不同方法 -> 放行（axum 按方法区分）',
        stub(['/push-config']) + router([['post', '/push-config']]),
        0,
        (r) => r.ok,
    );
    t(
        '静态段 vs 参数段 -> 放行（/groups 与 /groups/{id} 是两条路由）',
        stub(['/groups']) + router([['get', '/groups/{id}']]),
        0,
        (r) => r.ok,
    );
    t(
        '链式方法拆开逐个比对 -> 判红（get(a).post(b) 里的 post 也算）',
        stub([], ['/channels']) + router([['get', '/channels']]).replace('get(h)', 'get(h).post(h2)'),
        1,
        (r) => r.collisions.length === 1 && r.collisions[0].verb === 'post',
    );
    t(
        '干净文件 -> 放行',
        stub(['/notifications/health/detailed']) + router([['get', '/digests']]),
        0,
        (r) => r.ok && r.orphans.length === 0,
    );
    t(
        '常量改名/删除 -> 判据失效（不许静默放行）',
        `const NOTIF_STUBED_GET: &[&str] = &["/x"];\n` + router([['get', '/digests']]),
        2,
        () => true,
    );
    t(
        'STUB 被注册但没有定义 -> 判据失效',
        stub([]).replace(/const NOTIF_STUB_POST.*\n/, '') + router([['get', '/digests']]),
        2,
        () => true,
    );
    t(
        'Router 里一条真路由都没有 -> 判据失效（解析器坏了）',
        stub(['/digests']) + router([]),
        2,
        () => true,
    );
    t(
        '.merge() 进来的子 router 算同一棵树 -> 判红',
        stub(['/digests']) + `
fn build() {
    let extra_router = {
        let mut r = Router::new().route("/digests", get(h));
        r
    };
    let notification_router = {
        let mut r = Router::new().route("/other", get(h)).merge(extra_router);
        for p in NOTIF_STUB_GET { r = r.route(p, get(comm_stub)); }
        r
    };
}
`,
        1,
        (r) => r.collisions.length === 1 && r.collisions[0].block === 'notification_router',
    );

    let pass = 0;
    let fail = 0;
    for (const c of cases) {
        const res = analyze(c.src);
        let rc;
        if (res.parseError) rc = 2;
        else rc = res.ok ? 0 : 1;
        const ok = rc === c.expect && c.check(res);
        if (ok) {
            pass += 1;
            console.log(`  [ok]   ${c.name} -> rc=${rc}`);
        } else {
            fail += 1;
            console.log(`  [FAIL] ${c.name} -> rc=${rc} (want ${c.expect}) ${JSON.stringify(res)}`);
        }
    }

    // 真实仓库文件必须能解析且无冲突（自证不碰网络，只读本树）
    const realPath = path.join(ROOT, DEFAULT_TARGET);
    if (fs.existsSync(realPath)) {
        const res = analyze(readFileSync(realPath, 'utf8'));
        if (res.parseError) {
            fail += 1;
            console.log(`  [FAIL] 仓库文件解析 -> ${res.parseError}`);
        } else if (!res.ok) {
            fail += 1;
            console.log(`  [FAIL] 仓库文件存在 ${res.collisions.length} 条冲突`);
        } else {
            pass += 1;
            console.log(`  [ok]   仓库文件（${DEFAULT_TARGET}）无冲突，真路由 ${res.realRouteCount} 条`);
        }
    }

    console.log(`[selftest] check-notification-stub-collision: ${pass + fail} 例，失败 ${fail}`);
    return fail === 0 ? 0 : 1;
}

function main() {
    const argv = process.argv.slice(2);
    if (argv.includes('--selftest')) return selftest();
    const json = argv.includes('--json');
    const fileArg = argv.find((a) => a.startsWith('--file='));
    const target = fileArg ? fileArg.slice('--file='.length) : path.join(ROOT, DEFAULT_TARGET);
    if (!fs.existsSync(target)) {
        // 文件被改名/挪走 = 判据失效，不是「没问题」
        console.error(`❌ 判据失效：目标文件不存在 ${target}`);
        return 2;
    }
    return report(readFileSync(target, 'utf8'), path.relative(ROOT, target), json);
}

if (process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
    process.exit(main());
}

export { selftest };
