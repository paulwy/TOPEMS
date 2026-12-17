#!/usr/bin/env node
/**
 * check-soft-delete-precedence.cjs — 软删谓词 AND/OR 优先级门禁
 *
 * 背景（2026-11-27，B365）：
 *   `svc/unified-core/src/modules/tenant/handlers.rs` 与 `svc/gis/src/modules/location.rs`
 *   写过这样的搜索条件：
 *
 *     WHERE deleted_at IS NULL AND name ILIKE $1 OR code ILIKE $1
 *
 *   SQL 里 AND 比 OR 结合更紧，真实语义是 `(deleted_at IS NULL AND name ILIKE $1) OR code ILIKE $1`，
 *   于是只要 code 命中，软删行照样被返回——软删过滤被 OR 旁路。
 *
 * 规则：同一个 WHERE 子句里，若 `deleted_at IS NULL` 与同层级的 `OR` 共存，即判违规。
 *   - 括号内的 OR（`AND (a OR b)`）不影响软删谓词，不算违规；
 *   - `deleted_at IS NULL` 出现在子查询里时按该子查询自身层级判定。
 *
 * 判据 B（2026-12-16，第 177 批）：
 *   同一个函数里，如果「COUNT」查询带了 `deleted_at IS NULL`，而同一张表的「取行」
 *   查询（带 LIMIT、分页）没带，就会导出「总数 10、列表 7 行」这类对不上的分页。
 *   表清单取 `scripts/ci/data/prod_cols.psv`（含 deleted_at 列的表），避免把无软删
 *   的表算进来；函数里出现 include_deleted 开关的整段跳过（口径由调用方决定）。
 *
 * 用法：
 *   node scripts/ci/check-soft-delete-precedence.cjs                # 全仓扫描 svc/ + lib/
 *   node scripts/ci/check-soft-delete-precedence.cjs --changed-only # 只扫 git 暂存区改动的 .rs
 */

'use strict';

const fs = require('fs');
const path = require('path');
const { execSync } = require('child_process');

const REPO_ROOT = path.resolve(__dirname, '../..');
const SCAN_ROOTS = ['svc', 'lib'];
const CLAUSE_END = /\b(ORDER\s+BY|GROUP\s+BY|LIMIT|OFFSET|RETURNING|FOR\s+UPDATE|UNION)\b/i;

const changedOnly = process.argv.includes('--changed-only');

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

function listFiles() {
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

/** 抽取源码里的字符串字面量（含 r#"..."# 与普通 "..."），返回 {start, body}。 */
function literals(source) {
  const found = [];
  const seen = new Set();
  const patterns = [/r#*"([\s\S]*?)"#*/g, /"((?:[^"\\]|\\.)*)"/g];
  for (const re of patterns) {
    let m;
    while ((m = re.exec(source)) !== null) {
      if (seen.has(m.index)) continue;
      seen.add(m.index);
      found.push({ start: m.index, body: m[1] });
    }
  }
  return found.sort((a, b) => a.start - b.start);
}

/** 字面量所属的函数名（`<module>` 表示不在函数内）。 */
function enclosingFn(source, index) {
  const pre = source.slice(0, index);
  const m = [...pre.matchAll(/\n(?:pub(?:\([^)]*\))?\s+)?(?:async\s+)?fn\s+(\w+)/g)];
  return m.length ? m[m.length - 1][1] : '<module>';
}

/**
 * 判据 B：同一函数内「COUNT 带软删过滤、取行不带」的不一致。
 * 返回 [{line, fn, table, countLine}]，供扫描与自证共用。
 */
function listCountMismatches(source, tables) {
  const out = [];
  if (/include_deleted|includeDeleted/.test(source)) return out;

  const literalsFound = literals(source);
  const byFn = new Map();
  for (const lit of literalsFound) {
    const m = /FROM\s+([a-z_]+)\.([a-z_]+)/i.exec(lit.body);
    if (!m) continue;
    const table = `${m[1]}.${m[2]}`.toLowerCase();
    if (!tables.has(table)) continue;
    const fn = enclosingFn(source, lit.start);
    if (!byFn.has(fn)) byFn.set(fn, []);
    byFn.get(fn).push({
      table,
      isCount: /SELECT\s+COUNT\s*\(/i.test(lit.body),
      softFiltered: /deleted_at\s+IS\s+NULL/i.test(lit.body),
      paginated: /LIMIT/i.test(lit.body),
      line: lineOf(source, lit.start),
    });
  }

  for (const [fn, entries] of byFn) {
    const byTable = new Map();
    for (const e of entries) {
      if (!byTable.has(e.table)) byTable.set(e.table, { rows: [], counts: [] });
      byTable.get(e.table)[e.isCount ? 'counts' : 'rows'].push(e);
    }
    for (const [table, v] of byTable) {
      const countFiltered = v.counts.find((e) => e.softFiltered);
      const rowsUnfiltered = v.rows.filter((e) => !e.softFiltered && e.paginated);
      if (countFiltered && rowsUnfiltered.length > 0) {
        out.push({ line: rowsUnfiltered[0].line, fn, table, countLine: countFiltered.line });
      }
    }
  }
  return out;
}

/**
 * 判断一个 SQL 字面量是否让软删谓词被同层 OR 旁路。返回违规片段或 null。
 *
 * 双向判定：`deleted_at IS NULL` 与同层 `OR` 无论谁先出现都算旁路。
 * 旧实现只向后（OR 在软删谓词之后）扫描，漏掉了
 * `WHERE a OR b AND deleted_at IS NULL` 这种「OR 在前」的写法——它的真实语义是
 * `a OR (b AND deleted_at IS NULL)`，命中 a 的软删行会照样返回。
 *
 * 判定范围限定在「软删谓词所在的那一个布尔分组」：从 token 向外找到包住它的
 * 最近一层括号（或 WHERE），只在同一层找 OR。这样既不会漏掉同层 OR，也不会把
 * 外层查询或兄弟子查询里的 OR 牵连进来。
 */
function violation(body) {
  const tokenRe = /deleted_at\s+IS\s+NULL/gi;
  let t;
  while ((t = tokenRe.exec(body)) !== null) {
    const whereIdx = body.slice(0, t.index).toLowerCase().lastIndexOf('where');
    if (whereIdx < 0) continue;

    const tokenDepth = depthAt(body, whereIdx + 5, t.index);

    // 分组起点：同层向左扫，遇到开括号（深度跌破 tokenDepth）或 WHERE 为止
    let groupStart = whereIdx + 5;
    let d = tokenDepth;
    for (let i = t.index - 1; i > whereIdx + 4; i -= 1) {
      const ch = body[i];
      if (ch === ')') d += 1;
      else if (ch === '(') {
        d -= 1;
        if (d < tokenDepth) {
          groupStart = i + 1;
          break;
        }
      }
    }

    // 分组终点：同层向右扫，遇到闭括号或子句结束为止
    let groupEnd = body.length;
    d = tokenDepth;
    for (let i = t.index; i < body.length; i += 1) {
      const ch = body[i];
      if (ch === '(') d += 1;
      else if (ch === ')') {
        d -= 1;
        if (d < tokenDepth) {
          groupEnd = i;
          break;
        }
      }
    }
    const tail = body.slice(t.index, groupEnd);
    const clauseEnd = CLAUSE_END.exec(tail);
    if (clauseEnd) groupEnd = t.index + clauseEnd.index;

    const group = body.slice(groupStart, groupEnd);
    // 显式「含已删」开关：`($n::boolean OR deleted_at IS NULL)` 是调用方主动要求带软删行，
    // 语义明确（include_deleted），不算旁路。
    if (/^\s*\$\d+\s*::\s*boolean\s+OR\s+deleted_at\s+IS\s+NULL\s*$/i.test(group)) continue;

    // 只保留本层文本：更深层括号内容（子查询/子条件）不参与判定
    const projected = projectAtDepth(group, tokenDepth - depthAt(body, whereIdx + 5, groupStart));
    if (/\bOR\b/i.test(projected)) {
      return group.replace(/\s+/g, ' ').trim().slice(0, 160);
    }
  }
  return null;
}

/** 从 from（含）到 to（不含）之间的括号净深度变化。 */
function depthAt(body, from, to) {
  let d = 0;
  for (const ch of body.slice(from, to)) {
    if (ch === '(') d += 1;
    else if (ch === ')') d -= 1;
  }
  return d;
}

/** 把文本按括号深度投影：只保留相对深度恰好为 level 的字符。 */
function projectAtDepth(text, level) {
  let d = 0;
  const out = [];
  for (const ch of text) {
    if (ch === '(') {
      d += 1;
      continue;
    }
    if (ch === ')') {
      d -= 1;
      continue;
    }
    if (d === level) out.push(ch);
  }
  return out.join('');
}

function lineOf(source, index) {
  return source.slice(0, index).split('\n').length;
}

if (process.argv.includes('--selftest')) {
  // 自证：正向/反向各 4 条，覆盖「必须报」与「必须放过」两类形状。
  const cases = [
    // 必须报：OR 在软删谓词之后（历史 bug 形状）
    ['WHERE deleted_at IS NULL AND name ILIKE $1 OR code ILIKE $1', true],
    // 必须报：OR 在软删谓词之前（本轮修掉的低库存形状）
    [
      'WHERE (min_quantity IS NOT NULL AND quantity <= min_quantity)\n           OR (reorder_point IS NOT NULL AND available_quantity <= reorder_point)\n          AND deleted_at IS NULL',
      true,
    ],
    // 必须报：列条件 OR 软删谓词，等价于「等于列值或已删」
    ['WHERE status = $1 OR deleted_at IS NULL', true],
    // 必须报：子查询内部同层 OR
    ['WHERE id IN (SELECT id FROM t WHERE a = $1 OR deleted_at IS NULL)', true],
    // 必须放过：OR 被括号包住，软删谓词在外层 AND
    ['WHERE deleted_at IS NULL AND (name ILIKE $1 OR code ILIKE $1)', false],
    // 必须放过：显式 include_deleted 开关
    ['WHERE ($1::uuid IS NULL OR scope_id = $1) AND ($2::boolean OR deleted_at IS NULL)', false],
    // 必须放过：兄弟子查询里的 OR 不应牵连外层
    [
      'WHERE deleted_at IS NULL AND id IN (SELECT id FROM t2 WHERE a = $1 OR b = $2)',
      false,
    ],
    // 必须放过：软删谓词在不同子查询里，各自层级没有 OR
    [
      'SELECT * FROM (SELECT id FROM t WHERE deleted_at IS NULL) x JOIN y ON x.id = y.id WHERE y.a = 1 OR y.b = 2',
      false,
    ],
  ];
  let failed = 0;

  // 判据 B 的自证：COUNT 带软删、取行不带 → 必须报；两边一致 / 有 include_deleted → 必须放过
  const bTables = new Set(['crm.lead']);
  const bCases = [
    [
      'async fn list(&self) {\n  sqlx::query("SELECT COUNT(*) FROM crm.lead WHERE deleted_at IS NULL");\n  sqlx::query("SELECT id FROM crm.lead LIMIT $1 OFFSET $2");\n}',
      true,
    ],
    [
      'async fn list(&self) {\n  sqlx::query("SELECT COUNT(*) FROM crm.lead WHERE deleted_at IS NULL");\n  sqlx::query("SELECT id FROM crm.lead WHERE deleted_at IS NULL LIMIT $1 OFFSET $2");\n}',
      false,
    ],
    [
      'async fn list(&self, include_deleted: bool) {\n  sqlx::query("SELECT COUNT(*) FROM crm.lead WHERE deleted_at IS NULL");\n  sqlx::query("SELECT id FROM crm.lead LIMIT $1 OFFSET $2");\n}',
      false,
    ],
    [
      'async fn detail(&self) {\n  sqlx::query("SELECT COUNT(*) FROM crm.lead WHERE deleted_at IS NULL");\n  sqlx::query("SELECT id FROM crm.lead WHERE id = $1");\n}',
      false,
    ],
  ];
  for (const [src, expectViolation] of bCases) {
    const got = listCountMismatches(src, bTables).length > 0;
    if (got !== expectViolation) {
      failed += 1;
      console.error(`  FAIL[判据B] 期望 ${expectViolation ? '报' : '放过'}，实际 ${got ? '报' : '放过'}`);
    }
  }
  for (const [sql, expectViolation] of cases) {
    const got = Boolean(violation(sql));
    if (got !== expectViolation) {
      failed += 1;
      console.error(`  FAIL 期望 ${expectViolation ? '报' : '放过'}，实际 ${got ? '报' : '放过'}：${sql}`);
    }
  }
  if (failed > 0) {
    console.error(`[soft-delete-precedence][selftest] ${failed}/${cases.length} 条不通过`);
    process.exit(1);
  }
  console.log(`[soft-delete-precedence][selftest] OK：${cases.length + bCases.length} 条用例通过`);
  process.exit(0);
}

const violations = [];
const countViolations = [];
const softDeleteTables = loadSoftDeleteTables(COLS_PSV);
for (const file of listFiles()) {
  const source = fs.readFileSync(file, 'utf8');
  const rel = path.relative(REPO_ROOT, file);
  if (softDeleteTables.size > 0) {
    for (const v of listCountMismatches(source, softDeleteTables)) {
      countViolations.push({ file: rel, ...v });
    }
  }
  if (!/deleted_at\s+IS\s+NULL/i.test(source)) continue;
  for (const lit of literals(source)) {
    if (!/deleted_at\s+IS\s+NULL/i.test(lit.body)) continue;
    const bad = violation(lit.body);
    if (bad) {
      violations.push({
        file: rel,
        line: lineOf(source, lit.start),
        sql: bad,
      });
    }
  }
}

if (countViolations.length > 0) {
  console.error('[soft-delete-precedence] 同一列表的取行与 COUNT 软删口径不一致：');
  for (const v of countViolations) {
    console.error(`  ${v.file}:${v.line}  fn=${v.fn}  table=${v.table}（COUNT 在 ${v.countLine} 行带软删，取行没带）`);
  }
  console.error('');
  console.error('修法：给取行查询补 `AND deleted_at IS NULL`，或把该列表的 include_deleted 开关显式接上。');
}

if (violations.length === 0 && countViolations.length === 0) {
  console.log('[soft-delete-precedence] OK：未发现软删谓词被同层 OR 旁路的 SQL，取行/COUNT 口径一致');
  process.exit(0);
}

console.error('[soft-delete-precedence] 发现软删谓词被 OR 旁路（AND 比 OR 结合更紧）：');
for (const v of violations) {
  console.error(`  ${v.file}:${v.line}`);
  console.error(`    ${v.sql}`);
}
console.error('');
console.error('修法：把 OR 条件整体括起来，例如');
console.error('    WHERE deleted_at IS NULL AND (name ILIKE $1 OR code ILIKE $1)');
process.exit(1);
