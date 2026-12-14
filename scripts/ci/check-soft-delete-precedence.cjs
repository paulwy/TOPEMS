#!/usr/bin/env node
/**
 * check-soft-delete-precedence.cjs — 软删谓词两道判据
 *
 * 判据 A：同层 OR 旁路（2026-11-27，B365）
 *   `svc/unified-core/src/modules/tenant/handlers.rs` 与 `svc/gis/src/modules/location.rs`
 *   写过这样的搜索条件：
 *
 *     WHERE deleted_at IS NULL AND name ILIKE $1 OR code ILIKE $1
 *
 *   SQL 里 AND 比 OR 结合更紧，真实语义是 `(deleted_at IS NULL AND name ILIKE $1) OR code ILIKE $1`，
 *   于是只要 code 命中，软删行照样被返回——软删过滤被 OR 旁路。
 *   规则：同一个 WHERE 子句里，若 `deleted_at IS NULL` 与同层级的 `OR` 共存，即判违规。
 *     - 括号内的 OR（`AND (a OR b)`）不影响软删谓词，不算违规；
 *     - `deleted_at IS NULL` 出现在子查询里时按该子查询自身层级判定。
 *
 * 判据 B：列表与计数口径不一致（2026-12-14，第 177 批）
 *   分页端点普遍是「取行查一次 + COUNT 查一次」，两段 SQL 各写一遍 WHERE。实测 25 个模块里
 *   计数带了 `deleted_at IS NULL`、取行没带（crm.tags / rs.experiments / pdm.pdm_documents 等），
 *   症状是分页 total 比实际返回行数小，翻到最后一页还能看到已删除数据。
 *   这类不一致是**同一函数内的自相矛盾**，比「漏写软删」更好机械判定，误报也少。
 *   规则：同一函数内，若针对同一张表（`schema.table`，且该表确有 `deleted_at` 列）同时存在
 *     ① 带软删过滤的 COUNT 查询，② 不带软删过滤的取行查询（含 LIMIT），即判违规。
 *   豁免：文件里出现 `include_deleted` / `includeDeleted`（动态拼接软删条件）时跳过——
 *     这类写法列表与计数的谓词在运行时拼装，静态看不到 `deleted_at` 属正常。
 *
 * 用法：
 *   node scripts/ci/check-soft-delete-precedence.cjs                # 全仓扫描 svc/ + lib/
 *   node scripts/ci/check-soft-delete-precedence.cjs --changed-only # 只扫 git 暂存区改动的 .rs
 *   node scripts/ci/check-soft-delete-precedence.cjs --selftest     # 自证（判红 + 判绿双向）
 */

'use strict';

const fs = require('fs');
const os = require('os');
const path = require('path');
const { execSync } = require('child_process');

const REPO_ROOT = path.resolve(__dirname, '../..');
const SCAN_ROOTS = ['svc', 'lib'];
const CLAUSE_END = /\b(ORDER\s+BY|GROUP\s+BY|LIMIT|OFFSET|RETURNING|FOR\s+UPDATE|UNION)\b/i;

/** 含 deleted_at 列的表清单（schema.table 小写）。来源：prod_cols.psv 权威列快照。 */
const COLS_PSV = process.env.SOFT_DELETE_COLS_PSV
  ? path.resolve(process.env.SOFT_DELETE_COLS_PSV)
  : path.join(REPO_ROOT, 'scripts/ci/data/prod_cols.psv');

function loadSoftDeleteTables(psvPath) {
  const tables = new Set();
  if (!fs.existsSync(psvPath)) return tables;
  for (const line of fs.readFileSync(psvPath, 'utf8').split('\n')) {
    const parts = line.split('|');
    if (parts.length < 5) continue;
    if (parts[2] === 'deleted_at') tables.add(`${parts[0]}.${parts[1]}`.toLowerCase());
  }
  return tables;
}

function listFiles(changedOnly) {
  if (changedOnly) {
    const out = execSync('git diff --cached --name-only --diff-filter=ACM', {
      cwd: REPO_ROOT,
      encoding: 'utf8',
    });
    return out
      .split('\n')
      .map((l) => l.trim())
      .filter((l) => l.endsWith('.rs'))
      .filter((l) => SCAN_ROOTS.some((r) => l.startsWith(`${r}/`)))
      .map((l) => path.join(REPO_ROOT, l));
  }
  const files = [];
  const walk = (dir) => {
    for (const entry of fs.readdirSync(dir, { withFileTypes: true })) {
      const full = path.join(dir, entry.name);
      if (entry.isDirectory()) {
        if (entry.name === 'target' || entry.name.startsWith('.')) continue;
        walk(full);
      } else if (entry.name.endsWith('.rs')) {
        files.push(full);
      }
    }
  };
  for (const root of SCAN_ROOTS) {
    const abs = path.join(REPO_ROOT, root);
    if (fs.existsSync(abs)) walk(abs);
  }
  return files;
}

/**
 * 抽取源码里的字符串字面量（含 r#"..."# 与普通 "..."），返回 {start, end, body}。
 * 两种正则都会命中原始串，按区间去重——否则同一段 SQL 被抽两次，下游按位置改写就会改两遍
 * （第 176 批把 `deleted_at IS NULL` 插成两行就是这么来的）。
 */
function literals(source) {
  const found = [];
  const ranges = [];
  const patterns = [/r#*"([\s\S]*?)"#*/g, /"((?:[^"\\]|\\.)*)"/g];
  for (const re of patterns) {
    let m;
    while ((m = re.exec(source)) !== null) {
      const start = m.index;
      const end = m.index + m[0].length;
      if (ranges.some(([s, e]) => start < e && end > s)) continue;
      ranges.push([start, end]);
      found.push({ start, end, body: m[1] });
    }
  }
  return found.sort((a, b) => a.start - b.start);
}

/** 判断一个 SQL 字面量是否让软删谓词被同层 OR 旁路。返回违规片段或 null。 */
function orBypass(body) {
  const tokenRe = /deleted_at\s+IS\s+NULL/gi;
  let t;
  while ((t = tokenRe.exec(body)) !== null) {
    const whereIdx = body.slice(0, t.index).toLowerCase().lastIndexOf('where');
    if (whereIdx < 0) continue;

    // 计算 token 处相对 WHERE 之后的括号深度
    let depth = 0;
    for (const ch of body.slice(whereIdx + 5, t.index)) {
      if (ch === '(') depth += 1;
      else if (ch === ')') depth -= 1;
    }
    const tokenDepth = depth;

    // 从句尾前扫描同层 OR
    let d = tokenDepth;
    let i = t.index;
    while (i < body.length) {
      const ch = body[i];
      if (ch === '(') d += 1;
      else if (ch === ')') {
        d -= 1;
        if (d < tokenDepth) break;
      }
      if (d === tokenDepth) {
        const rest = body.slice(i);
        if (CLAUSE_END.test(rest.slice(0, 24))) break;
        const orMatch = /^\s+OR\s+/i.exec(rest);
        if (orMatch) {
          return body.slice(whereIdx, Math.min(body.length, i + 24)).replace(/\s+/g, ' ').trim();
        }
      }
      i += 1;
    }
  }
  return null;
}

/** 取字面量所属函数名（近似：源码中位于其前、最近的一个 `fn name`）。 */
function enclosingFn(source, index) {
  const pre = source.slice(0, index);
  const m = [...pre.matchAll(/\n(?:pub(?:\([^)]*\))?\s+)?(?:async\s+)?fn\s+(\w+)/g)];
  return m.length ? m[m.length - 1][1] : '<module>';
}

/** 扫描一组文件，返回 {orBypass: [], listCount: []}。 */
function analyze(files, tables) {
  const orViolations = [];
  const listCountViolations = [];

  for (const file of files) {
    const source = fs.readFileSync(file, 'utf8');
    if (!/deleted_at/i.test(source)) continue;
    const rel = path.relative(REPO_ROOT, file);
    const lits = literals(source);

    for (const lit of lits) {
      if (!/deleted_at\s+IS\s+NULL/i.test(lit.body)) continue;
      const bad = orBypass(lit.body);
      if (bad) {
        orViolations.push({
          file: rel,
          line: source.slice(0, lit.start).split('\n').length,
          sql: bad,
        });
      }
    }

    // 判据 B：按函数分组，比较「取行」与「COUNT」的软删口径
    const dynamic = /include_deleted|includeDeleted/.test(source);
    const groups = new Map();
    for (const lit of lits) {
      const m = /FROM\s+([a-z_]+)\.([a-z_]+)/i.exec(lit.body);
      if (!m) continue;
      const table = `${m[1]}.${m[2]}`.toLowerCase();
      if (!tables.has(table)) continue;
      const fn = enclosingFn(source, lit.start);
      if (!groups.has(fn)) groups.set(fn, []);
      groups.get(fn).push({
        table,
        isCount: /SELECT\s+COUNT\s*\(/i.test(lit.body),
        softFiltered: /deleted_at\s+IS\s+NULL/i.test(lit.body),
        paginated: /LIMIT/i.test(lit.body),
        line: source.slice(0, lit.start).split('\n').length,
      });
    }

    if (dynamic) continue;
    for (const [fn, entries] of groups) {
      const byTable = new Map();
      for (const e of entries) {
        if (!byTable.has(e.table)) byTable.set(e.table, { rows: [], counts: [] });
        byTable.get(e.table)[e.isCount ? 'counts' : 'rows'].push(e);
      }
      for (const [table, v] of byTable) {
        const countFiltered = v.counts.find((e) => e.softFiltered);
        const rowsUnfiltered = v.rows.filter((e) => !e.softFiltered && e.paginated);
        if (countFiltered && rowsUnfiltered.length > 0) {
          listCountViolations.push({
            file: rel,
            line: rowsUnfiltered[0].line,
            fn,
            table,
            countLine: countFiltered.line,
          });
        }
      }
    }
  }

  return { orBypass: orViolations, listCount: listCountViolations };
}

// ── 自证：判红与判绿都要有，否则这条门禁可能只是「恒绿」 ────────────────────
function runSelftest() {
  const tmp = fs.mkdtempSync(path.join(os.tmpdir(), 'soft-delete-selftest-'));
  const psv = path.join(tmp, 'cols.psv');
  fs.writeFileSync(
    psv,
    [
      'public|thing|id|uuid|NO|pk',
      'public|thing|deleted_at|timestamptz|YES|soft',
      'public|plain|id|uuid|NO|pk',
    ].join('\n'),
  );
  const tables = loadSoftDeleteTables(psv);
  let failures = 0;
  const check = (name, actual, expected) => {
    const ok = actual === expected;
    console.log(`  [selftest] ${ok ? 'PASS' : 'FAIL'} ${name}（期望 ${expected}，实得 ${actual}）`);
    if (!ok) failures += 1;
  };
  const write = (name, body) => {
    const p = path.join(tmp, name);
    fs.writeFileSync(p, body);
    return p;
  };

  // 1. OR 旁路：同层 OR 判红
  const orBad = write(
    'or_bad.rs',
    'fn list() {\n  let q = "SELECT id FROM public.thing WHERE deleted_at IS NULL AND name ILIKE $1 OR code ILIKE $1";\n}\n',
  );
  check('OR 同层旁路判红', analyze([orBad], tables).orBypass.length, 1);

  // 2. OR 旁路：括号内 OR 判绿
  const orOk = write(
    'or_ok.rs',
    'fn list() {\n  let q = "SELECT id FROM public.thing WHERE deleted_at IS NULL AND (name ILIKE $1 OR code ILIKE $1)";\n}\n',
  );
  check('括号内 OR 判绿', analyze([orOk], tables).orBypass.length, 0);

  // 3. 列表/计数口径不一致判红
  const mismatched = write(
    'mismatch.rs',
    `fn list_things() {
  let _ = sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM public.thing WHERE deleted_at IS NULL");
  let _ = sqlx::query("SELECT id FROM public.thing WHERE name ILIKE $1 ORDER BY created_at DESC LIMIT $2 OFFSET $3");
}
`,
  );
  check('计数带软删、取行不带判红', analyze([mismatched], tables).listCount.length, 1);

  // 4. 两侧都过滤判绿
  const consistent = write(
    'consistent.rs',
    `fn list_things() {
  let _ = sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM public.thing WHERE deleted_at IS NULL");
  let _ = sqlx::query("SELECT id FROM public.thing WHERE deleted_at IS NULL AND name ILIKE $1 LIMIT $2 OFFSET $3");
}
`,
  );
  check('两侧都过滤判绿', analyze([consistent], tables).listCount.length, 0);

  // 5. 表没有 deleted_at 列 → 不参与判定
  const noSoftCol = write(
    'no_col.rs',
    `fn list_plain() {
  let _ = sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM public.plain WHERE flag = true");
  let _ = sqlx::query("SELECT id FROM public.plain WHERE flag = true LIMIT 20");
}
`,
  );
  check('无 deleted_at 列的表不进判定', analyze([noSoftCol], tables).listCount.length, 0);

  // 6. include_deleted 动态拼接 → 整文件豁免
  const dynamic = write(
    'dynamic.rs',
    `fn list_things(include_deleted: bool) {
  let _ = sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM public.thing WHERE deleted_at IS NULL");
  let _ = sqlx::query("SELECT id FROM public.thing WHERE name ILIKE $1 LIMIT $2");
}
`,
  );
  check('include_deleted 动态口径豁免', analyze([dynamic], tables).listCount.length, 0);

  // 7. 原始串与普通串去重：同一段 SQL 只抽一个字面量（防「同一处改两遍」）
  const dup = write('dup.rs', 'fn f() {\n  let q = r#"SELECT 1 FROM public.thing"#;\n}\n');
  check('原始字符串面量不重复抽取', literals(fs.readFileSync(dup, 'utf8')).length, 1);

  fs.rmSync(tmp, { recursive: true, force: true });
  if (failures > 0) {
    console.error(`\n[soft-delete-precedence] 自证失败 ${failures} 项`);
    process.exit(1);
  }
  console.log('\n[soft-delete-precedence] 自证通过：判红 2 项、判绿 5 项');
  process.exit(0);
}

if (process.argv.includes('--selftest')) runSelftest();

const changedOnly = process.argv.includes('--changed-only');
const tables = loadSoftDeleteTables(COLS_PSV);
if (tables.size === 0) {
  console.error(`[soft-delete-precedence] 读不到软删列快照：${COLS_PSV}`);
  console.error('  判据 B 靠它定位哪些表有 deleted_at，缺文件不静默放行。');
  process.exit(1);
}

const { orBypass: orViolations, listCount: listCountViolations } = analyze(
  listFiles(changedOnly),
  tables,
);

if (orViolations.length === 0 && listCountViolations.length === 0) {
  console.log(
    '[soft-delete-precedence] OK：未发现软删谓词被同层 OR 旁路，也未发现列表与计数口径不一致',
  );
  process.exit(0);
}

if (orViolations.length > 0) {
  console.error('[soft-delete-precedence] 发现软删谓词被 OR 旁路（AND 比 OR 结合更紧）：');
  for (const v of orViolations) {
    console.error(`  ${v.file}:${v.line}`);
    console.error(`    ${v.sql}`);
  }
  console.error('');
  console.error('修法：把 OR 条件整体括起来，例如');
  console.error('    WHERE deleted_at IS NULL AND (name ILIKE $1 OR code ILIKE $1)');
}

if (listCountViolations.length > 0) {
  console.error('[soft-delete-precedence] 发现同一函数内列表与计数软删口径不一致：');
  for (const v of listCountViolations) {
    console.error(
      `  ${v.file}:${v.line}  fn=${v.fn}  table=${v.table}（计数在 ${v.countLine} 行，已过滤软删）`,
    );
  }
  console.error('');
  console.error('后果：分页 total 比列表行数小，翻到最后一页仍能看到已删除数据。');
  console.error(
    '修法：给取行查询补同样的 `deleted_at IS NULL`；多表 JOIN 时按别名限定，如 `cr.deleted_at IS NULL`。',
  );
}

process.exit(1);