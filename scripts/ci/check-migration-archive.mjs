#!/usr/bin/env node
/**
 * scripts/ci/check-migration-archive.mjs
 *
 * 迁移账本空档归档表（database/migrations-archive.tsv）的门禁。
 *
 * 背景：本机账本与 schema 已脱钩，43 条历史空档永不补记账本，见
 * docs/database/ledger-triage-20261125.md。归档表用于「解释 pending 噪声」，
 * 必须防止它腐化成"把新迁移藏起来"的白名单。
 *
 * 规则（命中即阻断）：
 *   1) 表头必须含 version/description/status/reason_category/reason/evidence/decided_on；
 *   2) version 必须是 14 位时间戳，且 database/migrations 下存在 `version_*.sql`；
 *   3) status 仅允许 archived / replayable-not-applied；
 *   4) reason_category 仅允许固定枚举；reason 非空；decided_on 为 YYYY-MM-DD；
 *   5) version 不得重复；
 *   6) 冻结线：任何条目 version 必须 < FROZEN_CUTOFF（新增迁移不得进归档表）；
 *   7) 判读表 database/migrations-triage.tsv（本库不适用、prod 仍需跑）：class 枚举、
 *      version 有对应文件、与归档表版本互斥；--db 时判读版本不得已记账；
 *   8) 互斥（需 DB）：给出 --db 且能连 MIGRATE_URL/DATABASE_URL 时，归档版本不得出现在
 *      public._sqlx_migrations 中（归档 = 明确不记账，二者互斥）。
 *
 * 用法：
 *   node scripts/ci/check-migration-archive.mjs
 *   node scripts/ci/check-migration-archive.mjs --db          # 额外做账本互斥校验
 *   node scripts/ci/check-migration-archive.mjs --json
 *   ARCHIVE_PATH=/tmp/x.tsv node scripts/ci/check-migration-archive.mjs   # 自测用
 */

import { readFileSync, existsSync, readdirSync, mkdtempSync, mkdirSync, writeFileSync, rmSync } from 'node:fs';
import { spawnSync } from 'node:child_process';
import { tmpdir } from 'node:os';
import { fileURLToPath } from 'node:url';
const fsExtra = { mkdtempSync, mkdirSync, writeFileSync, rmSync };
const childProcess = { spawnSync };
const tmpdirExtra = tmpdir;
const fileURLToPathExtra = fileURLToPath;
import { join } from 'node:path';
import { execFileSync } from 'node:child_process';

const ROOT = process.cwd();
const ARCHIVE = process.env.ARCHIVE_PATH || join(ROOT, 'database/migrations-archive.tsv');
const MIGRATIONS_DIR = join(ROOT, 'database/migrations');
// 归档/判读表引用的历史空档，文件已退役隔离在 migrations/retired/、演练隔离在
// database/drills/（与 migrations 平级）；存在性检索需覆盖这两个隔离子目录
// （迁移执行链仍只扫顶层 migrations/*.sql，不在此放宽）。
const ARCHIVE_EXTRA_DIRS = [join(MIGRATIONS_DIR, 'retired'), join(ROOT, 'database/drills')];

const REQUIRED_COLS = ['version', 'description', 'status', 'reason_category', 'reason', 'evidence', 'decided_on'];
const STATUSES = new Set(['archived', 'replayable-not-applied']);
const CATEGORIES = new Set([
    'legacy-hole',          // 历史空档（幂等通过但效果已在库中，未执行）
    'dep-moved',            // 依赖对象已搬迁
    'data-precondition',    // 历史数据前置不满足
    'enum-converged',       // 枚举值已收敛
    'policy-conflict',      // 与既有 RLS 策略冲突
    'perm-revoked',         // 需要已收回的角色权限
    'rls-seed-conflict',    // 种子写入被 RLS 拒绝
    'fk-precondition',      // 外键前置数据缺失
    'other',                // 未归类（需人工复核，应在 reason 里写清）
]);
// 冻结线：归档表只解释「2026-11-25 之前的 43 条历史空档」；新增迁移一律不得进表。
const FROZEN_CUTOFF = 20261201000000;

const args = process.argv.slice(2);

/**
 * 自证（--selftest）：ARCHIVE_PATH / TRIAGE_PATH 可被 env 覆盖，承载整跑依赖
 * database/migrations；故在临时目录里 cwd + 自建 migrations 与归档/判读表，
 * 反证「非法 status / 越过冻结线 / 找不到文件 / 归档与判读重复」都会置红。
 */
function selftest() {
  const { mkdtempSync, mkdirSync, writeFileSync, rmSync } = fsExtra;
  const { spawnSync } = childProcess;
  const dir = mkdtempSync(join(tmpdirExtra(), 'migration-archive-selftest-'));
  const mig = join(dir, 'database', 'migrations');
  mkdirSync(mig, { recursive: true });
  const archive = join(dir, 'archive.tsv');
  const triage = join(dir, 'triage.tsv');
  const HEAD = 'version\tdescription\tstatus\treason_category\treason\tevidence\tdecided_on';
  const TRI = 'version\tdescription\tclass\treason\tevidence\tdecided_on';
  const fails = [];
  const run = (arch, tri = triage) => {
    if (!existsSync(tri)) writeFileSync(tri, TRI + '\n');
    return spawnSync(process.execPath, [fileURLToPathExtra(import.meta.url), '--json'], {
      cwd: dir,
      encoding: 'utf8',
      env: { ...process.env, ARCHIVE_PATH: arch, TRIAGE_PATH: tri },
    });
  };
  const row = (v, status, cat, reason, date) => `${v}\tfixture\t${status}\t${cat}\t${reason}\tevidence\t${date}`;
  try {
    writeFileSync(join(mig, '20260101000000_fixture_ok.sql'), 'SELECT 1;\n');
    writeFileSync(archive, HEAD + '\n' + row('20260101000000', 'archived', 'legacy-hole', '历史空档，效果已在库中', '2026-11-20') + '\n');
    const ok = run(archive);
    if (ok.status !== 0) fails.push(`合法归档表未放行：${(ok.stderr || '').split('\n')[0]}`);

    writeFileSync(archive, HEAD + '\n' + row('20260101000000', 'bogus', 'legacy-hole', '历史空档，效果已在库中', '2026-11-20') + '\n');
    const badStatus = run(archive);
    if (badStatus.status !== 1) fails.push(`非法 status 未置红 exit=${badStatus.status}`);

    writeFileSync(archive, HEAD + '\n' + row('20261202000000', 'archived', 'legacy-hole', '历史空档，效果已在库中', '2026-11-20') + '\n');
    writeFileSync(join(mig, '20261202000000_fixture_new.sql'), 'SELECT 1;\n');
    const frozen = run(archive);
    if (frozen.status !== 1) fails.push(`越过冻结线未置红 exit=${frozen.status}`);

    writeFileSync(archive, HEAD + '\n' + row('20260103000000', 'archived', 'legacy-hole', '历史空档，效果已在库中', '2026-11-20') + '\n');
    const missing = run(archive);
    if (missing.status !== 1) fails.push(`迁移文件缺失未置红 exit=${missing.status}`);

    writeFileSync(archive, HEAD + '\n' + row('20260101000000', 'archived', 'legacy-hole', '历史空档，效果已在库中', '2026-11-20') + '\n');
    writeFileSync(triage, TRI + '\n' + '20260101000000\tfixture\tgated-cleanup\tprod 定向清理\tevidence\t2026-11-20' + '\n');
    const dup = run(archive);
    if (dup.status !== 1) fails.push(`归档与判读版本重复未置红 exit=${dup.status}`);
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
  if (fails.length) {
    console.error('[migration-archive-selftest] SELFTEST FAIL');
    for (const f of fails) console.error('  - ' + f);
    return 1;
  }
  console.log('[migration-archive-selftest] SELFTEST PASS：合法放行 / status 非法·越冻结线·文件缺失·归档判读重复 均置红');
  return 0;
}

if (args.includes('--selftest')) {
  process.exit(selftest());
}

const JSON_MODE = args.includes('--json');
const WITH_DB = args.includes('--db');

// ---- retired 影响面：只读报表（不阻断）----
// database/migrations/retired/ 的 18 个文件永久退役，但其自建对象可能仍被存活迁移引用。
// 新环境的判据是 baseline 快照 + 前向迁移，这些对象来自 prod 实况、不会因此断链；
// 这里只把隐式依赖显式化，供将来重启「零库重放」时当坑表用。任何情况下都不改变退出码。
function retiredCitationReport() {
  const retiredDir = join(MIGRATIONS_DIR, 'retired');
  if (!existsSync(retiredDir)) return { files: 0, anchor: 0, objects: [], citations: [] };
  const createRe = /create\s+table\s+(?:if\s+not\s+exists\s+)?([a-z_][a-z0-9_]*\.[a-z_][a-z0-9_]*)/gi;
  const retiredFiles = readdirSync(retiredDir).filter((f) => f.endsWith('.sql')).sort();
  const owners = new Map();
  for (const f of retiredFiles) {
    const text = readFileSync(join(retiredDir, f), 'utf-8');
    for (const m of text.matchAll(createRe)) {
      const object = m[1].toLowerCase();
      if (!owners.has(object)) owners.set(object, f);
    }
  }
  let anchor = 0;
  const anchorsPath = join(ROOT, 'database/baseline/anchors.json');
  if (existsSync(anchorsPath)) {
    try {
      const parsed = JSON.parse(readFileSync(anchorsPath, 'utf-8'));
      anchor = Math.max(0, ...(parsed.anchors || []).map((a) => Number(a.anchor_version) || 0));
    } catch {
      anchor = 0; // 报表读取失败不影响门禁结论
    }
  }
  const live = readdirSync(MIGRATIONS_DIR)
    .filter((f) => f.endsWith('.sql'))
    .map((f) => ({ f, text: readFileSync(join(MIGRATIONS_DIR, f), 'utf-8').toLowerCase() }));
  const citations = [];
  for (const [object, retiredFile] of owners) {
    const hits = live.filter((x) => x.text.includes(object));
    if (!hits.length) continue;
    const pending = anchor ? hits.filter((x) => Number(x.f.split('_')[0]) > anchor) : [];
    citations.push({
      object,
      retiredFile,
      refs: hits.length,
      pendingRefs: pending.length,
      pendingFiles: pending.map((x) => x.f).sort(),
    });
  }
  citations.sort((a, b) => b.pendingRefs - a.pendingRefs || b.refs - a.refs || a.object.localeCompare(b.object));
  return { files: retiredFiles.length, anchor, objects: [...owners.keys()].sort(), citations };
}
const retiredReport = retiredCitationReport();

const errors = [];
const fail = (msg) => errors.push(msg);

function parseTsv(text) {
    const lines = text.split('\n').filter((l) => l.trim() !== '' && !l.startsWith('#'));
    if (lines.length === 0) return { header: [], rows: [] };
    const header = lines[0].split('\t');
    const rows = lines.slice(1).map((l) => {
        const cells = l.split('\t');
        const obj = {};
        header.forEach((k, i) => (obj[k] = (cells[i] ?? '').trim()));
        return obj;
    });
    return { header, rows };
}

if (!existsSync(ARCHIVE)) {
    fail(`归档表不存在：${ARCHIVE}`);
} else {
    const { header, rows } = parseTsv(readFileSync(ARCHIVE, 'utf-8'));
    const missing = REQUIRED_COLS.filter((c) => !header.includes(c));
    if (missing.length) fail(`表头缺列：${missing.join(', ')}`);
    if (rows.length === 0) fail('归档表无数据行');

    const fileVersions = new Set();
  const collectSqlVersions = (dir) => {
    if (!existsSync(dir)) return;
    for (const f of readdirSync(dir)) {
      if (f.endsWith('.sql')) fileVersions.add(f.split('_')[0]);
    }
  };
  collectSqlVersions(MIGRATIONS_DIR);
  for (const dir of ARCHIVE_EXTRA_DIRS) collectSqlVersions(dir);
    const seen = new Set();

    for (const r of rows) {
        const tag = r.version || '<空版本>';
        if (!/^\d{14}$/.test(r.version)) fail(`${tag}: version 不是 14 位时间戳`);
        if (Number(r.version) >= FROZEN_CUTOFF) {
            fail(`${tag}: 越过冻结线（>= ${FROZEN_CUTOFF}）；新增迁移不得进归档表`);
        }
        if (seen.has(r.version)) fail(`${tag}: version 重复`);
        seen.add(r.version);
        if (!fileVersions.has(r.version)) {
            fail(`${tag}: database/migrations 下找不到 ${r.version}_*.sql`);
        }
        if (!STATUSES.has(r.status)) fail(`${tag}: status 非法（${r.status}）`);
        if (!CATEGORIES.has(r.reason_category)) fail(`${tag}: reason_category 非法（${r.reason_category}）`);
        if (!r.reason) fail(`${tag}: reason 为空`);
        if (!/^\d{4}-\d{2}-\d{2}$/.test(r.decided_on)) fail(`${tag}: decided_on 非 YYYY-MM-DD`);
        if (r.status === 'archived' && r.reason_category === 'other' && r.reason.length < 10) {
            fail(`${tag}: archived 且归为 other 时必须在 reason 写清原因`);
        }
    }

    // ---- 判读表（database/migrations-triage.tsv）：本库不适用、但目标环境仍需执行 ----
    // 与归档表的分工：归档=永不重放；判读=本库不跑、prod/空库要跑。两者必须互斥，避免被 prod 误跳过。
    const TRIAGE = process.env.TRIAGE_PATH || join(ROOT, 'database/migrations-triage.tsv');
    const TRIAGE_CLASSES = new Set(['gated-cleanup', 'bootstrap-only', 'prod-directed']);
    let triageRows = [];
    if (existsSync(TRIAGE)) {
        const parsed = parseTsv(readFileSync(TRIAGE, 'utf-8'));
        triageRows = parsed.rows;
        const missing = ['version', 'description', 'class', 'reason', 'evidence', 'decided_on'].filter(
            (c) => !parsed.header.includes(c),
        );
        if (missing.length) fail(`triage 表头缺列：${missing.join(', ')}`);
        const tSeen = new Set();
        for (const r of triageRows) {
            const tag = `triage ${r.version || '<空版本>'}`;
            if (!/^\d{14}$/.test(r.version)) fail(`${tag}: version 不是 14 位时间戳`);
            if (tSeen.has(r.version)) fail(`${tag}: version 重复`);
            tSeen.add(r.version);
            if (!TRIAGE_CLASSES.has(r.class)) fail(`${tag}: class 非法（${r.class}）`);
            if (!r.reason) fail(`${tag}: reason 为空`);
            if (!/^\d{4}-\d{2}-\d{2}$/.test(r.decided_on)) fail(`${tag}: decided_on 非 YYYY-MM-DD`);
            if (!fileVersions.has(r.version)) {
                fail(`${tag}: database/migrations 下找不到 ${r.version}_*.sql`);
            }
            if (seen.has(r.version)) fail(`${tag}: 与归档表版本重复（归档与判读互斥）`);
        }
    }

    // 互斥：归档 = 不记账；若账本里已有该版本，说明归档判定与事实矛盾
    if (WITH_DB && errors.length === 0) {
        const dsn = process.env.MIGRATE_URL || process.env.DATABASE_URL;
        if (!dsn) {
            fail('--db 需要 MIGRATE_URL 或 DATABASE_URL');
        } else {
            try {
                const out = execFileSync('psql', [dsn, '-tAc', 'select version from public._sqlx_migrations where success'], {
                    encoding: 'utf-8', stdio: ['pipe', 'pipe', 'pipe'],
                });
                const installed = new Set(out.split('\n').map((s) => s.trim()).filter(Boolean));
                for (const r of rows) {
                    if (installed.has(String(Number(r.version)))) {
                        fail(`${r.version}: 已在 _sqlx_migrations 记账，与归档表互斥（二者只能存其一）`);
                    }
                }
                for (const r of triageRows) {
                    if (installed.has(String(Number(r.version)))) {
                        fail(`${r.version}: 已记账，却仍标为「本库不适用」——判读表需清理该行`);
                    }
                }
            } catch (e) {
                fail(`连库失败，无法做互斥校验：${String(e.message).split('\n')[0]}`);
            }
        }
    }

    if (JSON_MODE) {
        console.log(JSON.stringify({ archive: ARCHIVE, rows: rows.length, errors, retired: retiredReport }, null, 2));
    } else if (errors.length === 0) {
        const archived = rows.filter((r) => r.status === 'archived').length;
        console.log(
            `✔ migration-archive ok：归档 ${rows.length} 行（archived ${archived} / replayable ${rows.length - archived}），` +
                `判读 ${triageRows.length} 行，冻结线 ${FROZEN_CUTOFF}${WITH_DB ? '，已做账本互斥校验' : ''}`,
        );
    }
}

if (!JSON_MODE) {
    console.log(
        `\u2139 retired \u5f71\u54cd\u9762\uff08\u53ea\u8bfb\u62a5\u8868\uff0c\u4e0d\u963b\u65ad\uff09\uff1a\u9000\u5f79 ${retiredReport.files} \u4e2a\u6587\u4ef6\u81ea\u5efa ${retiredReport.objects.length} \u5f20\u8868\uff0c` +
            `\u5176\u4e2d ${retiredReport.citations.length} \u5f20\u4ecd\u88ab\u5b58\u6d3b\u8fc1\u79fb\u5f15\u7528`,
    );
    for (const c of retiredReport.citations) {
        const tail = c.pendingRefs
            ? `\uff1b\u951a\u70b9 ${retiredReport.anchor} \u4e4b\u540e ${c.pendingRefs} \u5904\uff1a${c.pendingFiles.join(', ')}`
            : '\uff1b\u65e0\u951a\u70b9\u4e4b\u540e\u7684\u5f15\u7528';
        console.log(`  - ${c.object} \u2190 ${c.retiredFile}\uff08\u5b58\u6d3b\u5f15\u7528 ${c.refs} \u5904${tail}\uff09`);
    }
}

if (errors.length && !JSON_MODE) {
    console.error('✗ migration-archive 校验失败：');
    for (const e of errors) console.error(`  - ${e}`);
}
process.exit(errors.length ? 1 : 0);
