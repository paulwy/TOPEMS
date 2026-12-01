#!/usr/bin/env node
/**
 * 认证 Cookie 加固门禁（A2 尾项结案配套）
 *
 * 背景（2026-11-30 实测）：
 *   前端 apps/web/src/lib/csrf.ts 有一套 CSRF 机制：localStorage 本地生成随机 token
 *   → 随请求发 `X-CSRF-Token` header → 响应头回写 cookie。
 *   后端 svc/*.rs 里 **没有任何 CSRF 校验**（grep csrf 只剩注释）。
 *   认证实际是：access_token 走 Authorization: Bearer（浏览器跨站无法自动携带自定义 header），
 *   refresh_token 走 HttpOnly Cookie（POST /api/core/iam/auth/refresh）。
 *
 *   结论：这条前端 CSRF 链路是装饰性的，真正的 CSRF 防线只有一处 ——
 *   refresh cookie 的 `SameSite=Lax` + HttpOnly + Secure。
 *   这一行属性被改成 None 或删掉，防线直接消失，而此前没有任何门禁看它。
 *
 * 本门禁只做两件事：
 *   FAIL：refresh cookie 的构造丢失 HttpOnly / SameSite(Lax|Strict) / Secure 开关，
 *         或仓库任何地方出现 SameSite=None。
 *   WARN：记录「前端有 CSRF 注入、后端无校验」这一事实，防止有人误以为有防护。
 *
 * 2026-12-01 补 `--selftest` / `--root`：这条判据是安全属性，从没被反证过。
 * 自测三份 fixture——三种加固属性齐全（放行）、缺 HttpOnly（必须报）、
 * 另处出现 SameSite=None（必须报）。
 */

import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';

const COOKIE_IMPL = 'svc/unified-core/src/modules/iam/auth.rs';
const FE_CSRF = 'apps/web/src/lib/csrf.ts';
const FE_CLIENT = 'apps/web/src/api/client.ts';

const readIfExists = (root, rel) => {
  const abs = path.join(root, rel);
  if (!fs.existsSync(abs)) return null;
  return fs.readFileSync(abs, 'utf8');
};

const walk = (dir, out = []) => {
  let entries;
  try {
    entries = fs.readdirSync(dir, { withFileTypes: true });
  } catch {
    return out;
  }
  for (const e of entries) {
    if (e.name === 'node_modules' || e.name === 'target' || e.name.startsWith('.')) continue;
    const p = path.join(dir, e.name);
    if (e.isDirectory()) walk(p, out);
    else if (/\.(rs|ts|tsx)$/.test(e.name)) out.push(p);
  }
  return out;
};

/** 纯判定：返回 {fail, warn, notes}，不打印、不退出 */
export const evaluate = (root) => {
  const fail = [];
  const warn = [];
  const notes = [];

  // ---------- 1. refresh cookie 构造必须硬化 ----------
  const impl = readIfExists(root, COOKIE_IMPL);
  if (!impl) {
    fail.push(`${COOKIE_IMPL} 不存在（认证实现路径变更？门禁需同步更新）`);
  } else {
    const marker = 'fn build_refresh_token_cookie';
    const start = impl.indexOf(marker);
    if (start < 0) {
      fail.push(`${COOKIE_IMPL} 里找不到 build_refresh_token_cookie（cookie 构造被改名或移除，门禁需同步）`);
    } else {
      // 取函数体：从 marker 起，到下一个顶格 `}` 为止
      const body = impl.slice(start);
      const endIdx = body.indexOf('\n}\n');
      const fnBody = endIdx > 0 ? body.slice(0, endIdx) : body;

      const checks = [
        { label: 'HttpOnly', re: /HttpOnly/, why: '缺少 HttpOnly：JS 可读 refresh_token，XSS 直接窃取' },
        {
          label: 'SameSite=Lax|Strict',
          re: /SameSite\s*=\s*(Lax|Strict)/i,
          why: '缺少或弱化 SameSite：跨站 POST 会携带 refresh_token，CSRF 防线消失',
        },
        {
          label: 'Secure 开关',
          re: /TOPEMS_COOKIE_SECURE|; Secure/,
          why: '缺少 Secure 或其 dev 开关：明文 HTTP 下会传 refresh_token',
        },
      ];

      for (const c of checks) {
        if (!c.re.test(fnBody)) fail.push(`build_refresh_token_cookie ${c.why}`);
      }

      if (/SameSite\s*=\s*None/i.test(fnBody)) {
        fail.push('build_refresh_token_cookie 使用了 SameSite=None（本仓无 CSRF token 校验，等于关闭防护）');
      }

      // Path 必须覆盖 refresh 端点；当前是 /，若改成 /iam 之类会漏带
      if (/Path=/.test(fnBody) && !/Path=\/(;|"|,|\s|$)/.test(fnBody)) {
        warn.push('build_refresh_token_cookie 的 Path 不是 "/"，确认 refresh/logout 仍在覆盖范围内');
      }
      notes.push('refresh cookie: HttpOnly + SameSite=Lax|Strict + Secure 开关 均在位');
    }
  }

  // ---------- 2. 全仓禁止 SameSite=None ----------
  const files = [
    ...walk(path.join(root, 'svc')),
    ...walk(path.join(root, 'lib')),
    ...walk(path.join(root, 'apps', 'web', 'src')),
  ];

  for (const f of files) {
    const text = fs.readFileSync(f, 'utf8');
    if (!/SameSite\s*=\s*None/i.test(text)) continue;
    const rel = path.relative(root, f);
    const lines = text.split('\n');
    lines.forEach((line, i) => {
      if (/SameSite\s*=\s*None/i.test(line) && !/^\s*(\/\/|\*)/.test(line)) {
        fail.push(`${rel}:${i + 1} 出现 SameSite=None：${line.trim().slice(0, 90)}`);
      }
    });
  }

  // ---------- 3. 前端 CSRF 现状：存在即记录事实（不 FAIL） ----------
  const feCsrf = readIfExists(root, FE_CSRF);
  if (feCsrf) {
    const tokenFromLocal = /from '\.\/security'/.test(feCsrf) && /getCsrfToken/.test(feCsrf);
    const backendHasCsrf = files
      .filter((f) => f.endsWith('.rs'))
      .some((f) => {
        const t = fs.readFileSync(f, 'utf8');
        return t.split('\n').some((l) => /csrf/i.test(l) && !/^\s*(\/\/|\*|\/\*)/.test(l));
      });

    if (tokenFromLocal && !backendHasCsrf) {
      warn.push(
        '前端 CSRF 拦截器存在，但后端无任何 CSRF 校验：这条链路是装饰性的，真实防线是 refresh cookie 的 SameSite。' +
          '已在该文件顶部注明；不要把 withCsrf 当作防护依据。'
      );
    }
    if (tokenFromLocal && backendHasCsrf) {
      fail.push(
        '后端出现了 CSRF 校验，但前端 token 仍由 localStorage 本地随机生成（客户端自签），校验可被绕过；' +
          '必须改为服务端下发 token。'
      );
    }
  }

  const client = readIfExists(root, FE_CLIENT);
  if (client) {
    const m = client.match(/withCsrf\s*=\s*(true|false)/);
    if (!m) warn.push(`${FE_CLIENT} 里找不到 withCsrf 默认值，门禁需同步`);
    else notes.push(`withCsrf 默认值 = ${m[1]}`);
  }

  return { fail, warn, notes };
};

const HARDENED = [
  'fn build_refresh_token_cookie(token: &str) -> String {',
  '    let secure = if std::env::var("TOPEMS_COOKIE_SECURE").is_ok() { "; Secure" } else { "" };',
  '    format!("refresh_token={token}; HttpOnly; SameSite=Lax; Path=/; Max-Age=2592000{secure}")',
  '}',
].join('\n');

const NO_HTTPONLY = HARDENED.replace('HttpOnly; ', '');

const selftest = () => {
  const tmp = fs.mkdtempSync(path.join(os.tmpdir(), 'cookie-selftest-'));
  const iam = path.join(tmp, 'svc', 'unified-core', 'src', 'modules', 'iam');
  fs.mkdirSync(iam, { recursive: true });
  const implFile = path.join(iam, 'auth.rs');
  const failures = [];

  const check = (label, implBody, extraFile, wantFail) => {
    fs.writeFileSync(implFile, implBody + '\n', 'utf8');
    if (extraFile) {
      const abs = path.join(tmp, extraFile.rel);
      fs.mkdirSync(path.dirname(abs), { recursive: true });
      fs.writeFileSync(abs, extraFile.body + '\n', 'utf8');
    }
    const { fail } = evaluate(tmp);
    if (wantFail && fail.length === 0) failures.push(`${label}：期望 FAIL，实际 PASS`);
    if (!wantFail && fail.length > 0) failures.push(`${label}：期望 PASS，实际 FAIL（${fail[0]}）`);
    if (extraFile) fs.rmSync(path.join(tmp, extraFile.rel));
  };

  try {
    check('三种属性齐全', HARDENED, null, false);
    check('缺 HttpOnly', NO_HTTPONLY, null, true);
    check('别处 SameSite=None', HARDENED, {
      rel: 'svc/other/src/cookie_none.rs',
      body: 'let c = "a=b; SameSite=None; Path=/";',
    }, true);
  } finally {
    fs.rmSync(tmp, { recursive: true, force: true });
  }

  if (failures.length) {
    console.error('[Gate AUTH-COOKIE] SELFTEST FAIL');
    for (const f of failures) console.error(`  - ${f}`);
    return 1;
  }
  console.log('[Gate AUTH-COOKIE] SELFTEST PASS：加固齐全放行 / 缺 HttpOnly 命中 / 全仓 SameSite=None 命中');
  return 0;
};

const main = () => {
  const argv = process.argv.slice(2);
  if (argv.includes('--selftest')) return selftest();

  const rootIdx = argv.indexOf('--root');
  const root = rootIdx >= 0 && argv[rootIdx + 1] ? path.resolve(argv[rootIdx + 1]) : process.cwd();
  const { fail, warn, notes } = evaluate(root);
  const GATE = argv.includes('--gate');

  if (fail.length) {
    console.error(`[Gate AUTH-COOKIE] FAIL：${fail.length} 项`);
    for (const f of fail) console.error(`  ✗ ${f}`);
    return 1;
  }

  console.log('[Gate AUTH-COOKIE] PASS：认证 cookie 加固未被弱化');
  for (const n of notes) console.log(`  · ${n}`);
  for (const w of warn) console.log(`  ! ${w}`);
  if (GATE && warn.length) console.log(`  （WARN 不阻断：${warn.length} 条事实记录）`);
  return 0;
};

process.exit(main());
