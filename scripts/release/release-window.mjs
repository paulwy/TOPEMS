#!/usr/bin/env node
// =====================================================================
// release-window.mjs — 破坏性迁移「已批准开窗」记忆（ops/release-window.json）
// =====================================================================
// 为什么存在：fastlane 的迁移闸门只自动应用非破坏性迁移，命中破坏性守卫就停
// 下等人工窗口（--allow-destructive 只接受单版本 + 变更单票据）。人工开过几次
// 窗口后，同一版本仍会在每轮闸门里再次阻塞，直到有人把版本应用完。本文件把
// 「哪些破坏性迁移已经批准、凭哪张票据、有效到哪天」固化进仓库，闸门按版本查，
// 命中即自动开窗应用，未命中仍然 fail-closed 停下等人。
//
// 用法：
//   node scripts/release/release-window.mjs --check --version 20261230092258
//       批准：stdout 打印 JSON（version/ticket/expires/reason），exit 0
//       未批准：stderr 打印原因，exit 3
//   node scripts/release/release-window.mjs --check --version <v> --print-ticket
//       批准：stdout 只打印票据号（便于 shell 取值），exit 0
//   node scripts/release/release-window.mjs --list      列出所有窗口及其状态
//   node scripts/release/release-window.mjs --validate  只校验文件结构与票据格式
//   node scripts/release/release-window.mjs --selftest  内置反证（CI 可直接跑）
//
// 结构（version=1）：
//   { "version": 1, "windows": [
//       { "version": "20261230092258", "ticket": "IAM-TENANT-MENU-20261230",
//         "expires": "2027-03-31", "approved_by": "air",
//         "approved_at": "2027-01-02T09:30:00+08:00", "reason": "菜单租户码回填 1 行" } ] }
//
// 授权面（2027-01-02 评审补强）：本文件不是普通配置，而是一张「生产破坏性变更的
// 自动授权单」。为免「谁改 JSON 谁就能给生产发通行证」，--check 做四重交叉校验，
// 任何一条不满足都按「未批准」处理（fail-closed）：
//   1) approved_by 必须在人工 owner 名单内（MANUAL_APPROVERS），机器身份 topmap163 永不在列；
//   2) approved_at 必须是可解析时间且不晚于当前时间；expires 不得晚于 approved_at + 45 天
//      （防「expires: 2099-12-31」式一劳永逸）；
//   3) 票据必须能在该版本迁移文件的 `-- destructive-ticket:` 头里找到——迁移文件属
//      database/migrations/**（只审不合的禁区），JSON 里的票据因此不能自说自话；
//   4) 同一版本只能有一条窗口（重复即结构错误），过期当天仍有效、次日失效。
// 只读：本脚本不改仓库文件；新增/延期窗口一律手改 JSON 走 PR，便于审计。
// =====================================================================

import fs from 'node:fs';
import path from 'node:path';
import os from 'node:os';
import { fileURLToPath } from 'node:url';

const HERE = path.dirname(fileURLToPath(import.meta.url));
const REPO = path.resolve(HERE, '..', '..');
const VERSION_RE = /^\d{14}$/;
const DATE_RE = /^\d{4}-\d{2}-\d{2}$/;
const REQUIRED = ['version', 'ticket', 'expires', 'approved_by', 'reason'];
// 可签发窗口的人工 owner。topmap163 是自动化提交/批准身份，故意不在列：
// 一旦列进去，「自动 PR 批准器 + 一条 JSON」就能让生产自动跑破坏性迁移。
const MANUAL_APPROVERS = ['paulwy', 'hbtykj', 'sqchc2'];
// 窗口有效期上限：批准后 45 天内必须执行，过期重新评审。
const MAX_HORIZON_DAYS = 45;

function defaultFile() {
  return path.join(REPO, 'ops', 'release-window.json');
}

function parseArgs(argv) {
  const out = {
    mode: '',
    file: defaultFile(),
    version: '',
    today: '',
    printTicket: false,
    migDir: path.join(REPO, 'database', 'migrations'),
  };
  for (let i = 0; i < argv.length; i += 1) {
    const a = argv[i];
    if (a === '--check') out.mode = 'check';
    else if (a === '--list') out.mode = 'list';
    else if (a === '--validate') out.mode = 'validate';
    else if (a === '--selftest') out.mode = 'selftest';
    else if (a === '--print-ticket') out.printTicket = true;
    else if (a === '--version') out.version = argv[++i] || '';
    else if (a === '--file') out.file = argv[++i] || '';
    else if (a === '--today') out.today = argv[++i] || '';
    else if (a === '--mig-dir') out.migDir = argv[++i] || '';
    else if (a === '--help' || a === '-h') out.mode = 'help';
    else {
      console.error(`未知参数: ${a}`);
      process.exit(2);
    }
  }
  return out;
}

function todayLocal() {
  const d = new Date();
  const p = (n) => String(n).padStart(2, '0');
  return `${d.getFullYear()}-${p(d.getMonth() + 1)}-${p(d.getDate())}`;
}

// 读取并结构化校验；任何结构问题都返回 error 列表（不抛异常，便于 --validate 复用到闸门）
function load(file) {
  const errors = [];
  if (!fs.existsSync(file)) {
    return { errors: [`窗口文件不存在：${file}`], windows: [] };
  }
  let raw;
  try {
    raw = JSON.parse(fs.readFileSync(file, 'utf8'));
  } catch (e) {
    return { errors: [`窗口文件不是合法 JSON：${e.message}`], windows: [] };
  }
  if (!raw || typeof raw !== 'object') return { errors: ['窗口文件顶层必须是对象'], windows: [] };
  if (raw.version !== 1) errors.push(`version 必须为 1（收到：${JSON.stringify(raw.version)}）`);
  if (!Array.isArray(raw.windows)) {
    errors.push('windows 必须是数组');
    return { errors, windows: [] };
  }
  const seen = new Map();
  const windows = [];
  raw.windows.forEach((w, idx) => {
    const at = `windows[${idx}]`;
    if (!w || typeof w !== 'object' || Array.isArray(w)) {
      errors.push(`${at} 必须是对象`);
      return;
    }
    for (const k of REQUIRED) {
      if (typeof w[k] !== 'string' || w[k].trim() === '') errors.push(`${at}.${k} 必须是非空字符串`);
    }
    if (typeof w.version === 'string' && !VERSION_RE.test(w.version)) {
      errors.push(`${at}.version 必须是 14 位数字（收到：${w.version}）`);
    }
    if (typeof w.expires === 'string' && !DATE_RE.test(w.expires)) {
      errors.push(`${at}.expires 必须是 YYYY-MM-DD（收到：${w.expires}）`);
    }
    if (typeof w.ticket === 'string' && /\s/.test(w.ticket)) {
      errors.push(`${at}.ticket 不得含空白（多张票据用英文逗号分隔）`);
    }
    if (typeof w.version === 'string' && seen.has(w.version)) {
      errors.push(`${at}.version 与 windows[${seen.get(w.version)}] 重复（同一版本只能有一条窗口记录）`);
    } else if (typeof w.version === 'string') {
      seen.set(w.version, idx);
    }
    windows.push(w);
  });
  return { errors, windows };
}

function findWindow(windows, version) {
  return windows.find((w) => w.version === version);
}

// 迁移文件里声明的票据（destructive-ticket 头，可能多张、逗号分隔）
function migrationTickets(migDir, version) {
  let names = [];
  try {
    names = fs.readdirSync(migDir).filter((n) => n.startsWith(`${version}_`) && n.endsWith('.sql'));
  } catch {
    return { ok: false, reason: `迁移目录不可读：${migDir}` };
  }
  if (!names.length) return { ok: false, reason: `迁移目录里没有版本 ${version} 的迁移文件（${migDir}）` };
  const file = path.join(migDir, names[0]);
  const text = fs.readFileSync(file, 'utf8');
  const tickets = new Set();
  for (const line of text.split('\n')) {
    const m = /^--\s*destructive-ticket:\s*(.+)$/.exec(line.trim());
    if (m) m[1].split(',').forEach((t) => tickets.add(t.trim()));
  }
  return { ok: true, file: names[0], tickets };
}

function daysBetween(a, b) {
  return Math.round((Date.parse(b) - Date.parse(a)) / 86400000);
}

// 交叉校验：文件结构 → 人工 owner → 时间窗 → 迁移文件票据。任何一步失败都算未批准。
function checkOne(windows, version, today, opts = {}) {
  const migDir = opts.migDir || path.join(REPO, 'database', 'migrations');
  const nowIso = opts.nowIso || new Date().toISOString();
  const w = findWindow(windows, version);
  if (!w) return { approved: false, reason: 'release-window.json 中没有该版本的已批准窗口' };
  if (!DATE_RE.test(today)) return { approved: false, reason: `--today 非法：${today}` };

  // 1) 人工 owner：机器身份签不出窗口
  if (!MANUAL_APPROVERS.includes(w.approved_by)) {
    return {
      approved: false,
      reason: `approved_by=${w.approved_by} 不在人工 owner 名单（${MANUAL_APPROVERS.join('/')}），`
        + '自动化身份签发的窗口一律不认，需人工 owner 亲自写入并合并',
    };
  }

  // 2) 时间窗：批准时间可解析、不在未来；有效期不超过 45 天
  const approvedAtMs = Date.parse(w.approved_at || '');
  if (Number.isNaN(approvedAtMs)) {
    return { approved: false, reason: 'approved_at 缺失或不可解析（必须是 ISO 时间，如 2027-01-02T09:30:00+08:00）' };
  }
  if (approvedAtMs > Date.parse(nowIso)) {
    return { approved: false, reason: `approved_at=${w.approved_at} 晚于当前时间，时间戳不可信` };
  }
  const horizon = daysBetween(w.approved_at, `${w.expires}T23:59:59+08:00`);
  if (horizon > MAX_HORIZON_DAYS) {
    return {
      approved: false,
      reason: `窗口有效期 ${horizon} 天超过上限 ${MAX_HORIZON_DAYS} 天（approved_at=${w.approved_at} → expires=${w.expires}），`
        + '请按 45 天内重新评审',
    };
  }
  if (today > w.expires) {
    return { approved: false, reason: `窗口已于 ${w.expires} 到期（今天 ${today}），需重新评审并新增条目` };
  }

  // 3) 票据必须与迁移文件头一致：迁移文件在 database/migrations/**（只审不合的禁区），
  //    JSON 里的票据因此不能自说自话地凭空签发。
  const mig = migrationTickets(migDir, version);
  if (!mig.ok) return { approved: false, reason: mig.reason };
  const want = w.ticket.split(',').map((t) => t.trim()).filter(Boolean);
  const missing = want.filter((t) => !mig.tickets.has(t));
  if (missing.length) {
    return {
      approved: false,
      reason: `窗口票据 ${missing.join(',')} 未在 ${mig.file} 的 destructive-ticket 头中声明（票据必须与迁移文件一致）`,
    };
  }

  return {
    approved: true,
    window: {
      version: w.version,
      ticket: w.ticket,
      expires: w.expires,
      approved_by: w.approved_by,
      approved_at: w.approved_at || null,
      reason: w.reason,
      migration_file: mig.file,
    },
  };
}

function selftest() {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'relwin-'));
  const file = path.join(dir, 'release-window.json');
  const migDir = path.join(dir, 'migrations');
  fs.mkdirSync(migDir, { recursive: true });
  // 夹具迁移文件：票据必须与窗口一致，才可能被批准
  fs.writeFileSync(
    path.join(migDir, '20261230092258_iam_tenant_menu_codes.sql'),
    '-- destructive-ticket: IAM-TENANT-MENU-20261230\n-- destructive-max-rows: 1\nUPDATE t SET a=1;\n',
    'utf8',
  );
  const NOW = '2027-01-02T09:30:00+08:00';
  const cases = [];
  const entry = (extra = {}) => ({
    version: '20261230092258',
    ticket: 'IAM-TENANT-MENU-20261230',
    expires: '2027-02-10',
    approved_by: 'paulwy',
    approved_at: '2027-01-02T09:00:00+08:00',
    reason: '回填 1 行',
    ...extra,
  });
  const run = (name, windows, expect, mig = migDir) => {
    fs.writeFileSync(file, JSON.stringify({ version: 1, windows }), 'utf8');
    const loaded = load(file);
    let got;
    if (loaded.errors.length) got = 'invalid';
    else got = checkOne(loaded.windows, '20261230092258', '2027-01-02', { migDir: mig, nowIso: NOW }).approved
      ? 'approved'
      : 'denied';
    cases.push({ name, expect, got, ok: got === expect });
  };

  run('有效窗口 → 批准', [entry()], 'approved');
  run('过期窗口 → 拒绝', [entry({ expires: '2027-01-01' })], 'denied');
  run('expires 当天仍有效（含端点）', [entry({ expires: '2027-01-02' })], 'approved');
  run('approved_by=topmap163（自动化身份）→ 拒绝', [entry({ approved_by: 'topmap163' })], 'denied');
  run('有效期超过 45 天 → 拒绝', [entry({ expires: '2027-06-30' })], 'denied');
  run('approved_at 缺失 → 拒绝', [entry({ approved_at: '' })], 'denied');
  run('approved_at 晚于现在 → 拒绝', [entry({ approved_at: '2027-03-01T00:00:00+08:00' })], 'denied');
  run('票据与迁移文件不一致 → 拒绝', [entry({ ticket: 'FINANCE-ACCT-HIER-20261229' })], 'denied');
  run('迁移文件不存在 → 拒绝', [entry()], 'denied', path.join(dir, 'empty'));
  run('版本号非 14 位 → 结构非法', [entry({ version: '2026123009225' })], 'invalid');
  run('票据为空 → 结构非法', [entry({ ticket: '   ' })], 'invalid');
  run('日期格式错 → 结构非法', [entry({ expires: '2027/02/10' })], 'invalid');
  run('窗口列表为空 → 拒绝', [], 'denied');
  run('重复版本 → 结构非法', [entry(), entry({ ticket: 'IAM-TENANT-MENU-20261230' })], 'invalid');
  fs.rmSync(dir, { recursive: true, force: true });

  let failed = 0;
  for (const c of cases) {
    if (!c.ok) failed += 1;
    console.log(`${c.ok ? 'PASS' : 'FAIL'} ${c.name}（期望 ${c.expect}，实际 ${c.got}）`);
  }
  console.log(`selftest: ${cases.length - failed}/${cases.length} 通过`);
  process.exit(failed === 0 ? 0 : 1);
}

const args = parseArgs(process.argv.slice(2));
if (args.mode === 'help' || !args.mode) {
  console.log('用法：--check --version <14位> [--print-ticket] | --list | --validate | --selftest');
  process.exit(args.mode === 'help' ? 0 : 2);
}
if (args.mode === 'selftest') selftest();

const { errors, windows } = load(args.file);
const today = args.today || todayLocal();

if (args.mode === 'validate') {
  if (errors.length) {
    errors.forEach((e) => console.error(`窗口文件结构错误：${e}`));
    process.exit(1);
  }
  console.log(`窗口文件合法：${path.relative(REPO, args.file) || args.file}，共 ${windows.length} 条`);
  process.exit(0);
}

if (args.mode === 'list') {
  if (errors.length) errors.forEach((e) => console.error(`警告：${e}`));
  if (!windows.length) {
    console.log('（无已批准窗口）');
    process.exit(0);
  }
  for (const w of windows) {
    const state = today > w.expires ? 'EXPIRED' : 'ACTIVE';
    console.log(`${state}\t${w.version}\t${w.expires}\t${w.ticket}\t${w.approved_by}\t${w.reason}`);
  }
  process.exit(0);
}

// --check
if (errors.length) {
  // 结构错误一律 fail-closed：宁可停下等人工窗口，也不能凭一份坏文件自动放行
  errors.forEach((e) => console.error(`窗口文件结构错误：${e}`));
  process.exit(3);
}
if (!VERSION_RE.test(args.version)) {
  console.error(`--version 必须是 14 位数字（收到：${args.version || '<空>'}）`);
  process.exit(2);
}
const res = checkOne(windows, args.version, today, { migDir: args.migDir });
if (!res.approved) {
  console.error(`未批准 ${args.version}：${res.reason}`);
  process.exit(3);
}
if (args.printTicket) {
  process.stdout.write(`${res.window.ticket}\n`);
} else {
  process.stdout.write(`${JSON.stringify(res.window)}\n`);
}
process.exit(0);
