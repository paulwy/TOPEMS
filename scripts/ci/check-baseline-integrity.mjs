#!/usr/bin/env node
/**
 * scripts/ci/check-baseline-integrity.mjs
 *
 * 基线完整性校验（「基线即唯一供给入口」防腐化门禁）。
 *
 * 校验项：
 *   1) 基线资产存在，且 schema/ledger 的 sha256 与基线元数据一致；
 *   2) 参考数据基线（baseline_<anchor>_data.json + .sql.gz）存在，sha256 与
 *      元数据一致，行数清单非空且 total_rows/table_count 自洽；
 *   3) 锚点是 14 位版本号且可解析为合法时间戳（YYYYMMDDHHMMSS）；
 *   4) anchors.json 单调不减，且最新锚点 = 最新 baseline_*.json 锚点；
 *   5) 新增迁移（不在 migrations_at_anchor.json 清单内）版本号必须 > 锚点；
 *      清单内为既存迁移（含 19 条定向 + 16 条跳过项），豁免。
 *
 * 用法：
 *   node scripts/ci/check-baseline-integrity.mjs                 # 全量（CI）
 *   node scripts/ci/check-baseline-integrity.mjs --changed-only  # 仅暂存新增/修改（pre-commit）
 *   node scripts/ci/check-baseline-integrity.mjs --json
 *   node scripts/ci/check-baseline-integrity.mjs --write-manifest # 锚点前移时重生成清单（人工步骤）
 *
 * 退出码：0 通过；1 违规。
 */

import { readFileSync, writeFileSync, existsSync, readdirSync, statSync, mkdtempSync, mkdirSync, copyFileSync, rmSync } from 'node:fs';
import { join, basename, dirname } from 'node:path';
import { tmpdir } from 'node:os';
import { spawnSync } from 'node:child_process';
import { fileURLToPath } from 'node:url';
import { createHash } from 'node:crypto';
import { execSync } from 'node:child_process';

// GATE_REPO_ROOT 覆盖仓库根：自证在临时仓库里复制基线后做扰动
const ROOT = process.env.GATE_REPO_ROOT || process.cwd();
const BASELINE_DIR = join(ROOT, 'database/baseline');
const MIG_DIR = join(ROOT, 'database/migrations');
const ANCHORS_FILE = join(BASELINE_DIR, 'anchors.json');

const args = process.argv.slice(2);
if (args.includes('--selftest')) process.exit(selftest());
const CHANGED_ONLY = args.includes('--changed-only');
const JSON_MODE = args.includes('--json');
const WRITE_MANIFEST = args.includes('--write-manifest');

const violations = [];
const warnings = [];

/**
 * 自证（--selftest）：把真实基线目录与迁移文件名复制到临时 git 仓库，三态断言：
 * 现状一致放行 / 新增迁移版本 ≤ 锚点置红 / 基线资产被篡改（sha256 不匹配）置红。
 */
function selftest() {
  const dir = mkdtempSync(join(tmpdir(), 'baseline-integrity-selftest-'));
  const realRoot = join(dirname(dirname(dirname(fileURLToPath(import.meta.url)))), '');
  const fails = [];
  const run = () =>
    spawnSync(process.execPath, [fileURLToPath(import.meta.url), '--json'], {
      encoding: 'utf8',
      env: { ...process.env, GATE_REPO_ROOT: dir },
    });
  try {
    mkdirSync(join(dir, 'database/baseline'), { recursive: true });
    mkdirSync(join(dir, 'database/migrations'), { recursive: true });
    for (const f of readdirSync(join(realRoot, 'database/baseline'))) {
      copyFileSync(join(realRoot, 'database/baseline', f), join(dir, 'database/baseline', f));
    }
    // 迁移只认文件名（内容不读），用空文件占位即可
    for (const f of readdirSync(join(realRoot, 'database/migrations')).filter((x) => x.endsWith('.sql'))) {
      writeFileSync(join(dir, 'database/migrations', f), '');
    }
    const git = (cmd) => execSync(cmd, { cwd: dir, stdio: 'ignore' });
    git('git init -q && git add -A');

    // 1) 现状 → 放行
    if (run().status !== 0) fails.push('复制现状后未放行（基线或清单口径变了？）');

    // 2) 新增一条版本号 ≤ 锚点的迁移 → 置红
    writeFileSync(join(dir, 'database/migrations/20250101000000_selftest_backdate.sql'), '');
    git('git add -A');
    const back = run();
    if (back.status !== 1) fails.push(`回填版本号迁移未置红 exit=${back.status}`);
    else if (!/新增迁移版本必须 > 锚点/.test(back.stdout)) fails.push('未报版本号 ≤ 锚点');
    rmSync(join(dir, 'database/migrations/20250101000000_selftest_backdate.sql'), { force: true });

    // 3) 篡改基线资产 → sha256 不匹配置红
    const meta = readdirSync(join(dir, 'database/baseline'))
      .filter((f) => /^baseline_[0-9]{14}\.json$/.test(f))
      .sort()
      .pop();
    const m = JSON.parse(readFileSync(join(dir, 'database/baseline', meta), 'utf8'));
    const asset = join(dir, 'database/baseline', m.schema_file);
    writeFileSync(asset, readFileSync(asset, 'utf8') + '-- tampered\n');
    const tampered = run();
    if (tampered.status !== 1) fails.push(`基线资产篡改未置红 exit=${tampered.status}`);
    else if (!/sha256 不匹配/.test(tampered.stdout)) fails.push('未报 sha256 不匹配');
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
  if (fails.length) {
    console.error('[baseline-integrity-selftest] SELFTEST FAIL');
    for (const f of fails) console.error('  - ' + f);
    return 1;
  }
  console.log('[baseline-integrity-selftest] SELFTEST PASS：现状放行 / 回填迁移置红 / 资产篡改置红');
  return 0;
}

function rel(p) {
  return p.replace(`${ROOT}/`, '');
}

function readJson(p, label) {
  try {
    return JSON.parse(readFileSync(p, 'utf-8'));
  } catch (e) {
    violations.push(`${label} 读取/解析失败：${rel(p)}（${e.message}）`);
    return null;
  }
}

function sha256(p) {
  return createHash('sha256').update(readFileSync(p)).digest('hex');
}

function isLegalAnchor(v) {
  if (!/^\d{14}$/.test(String(v))) return false;
  const s = String(v);
  const y = Number(s.slice(0, 4));
  const mo = Number(s.slice(4, 6));
  const d = Number(s.slice(6, 8));
  const h = Number(s.slice(8, 10));
  const mi = Number(s.slice(10, 12));
  const se = Number(s.slice(12, 14));
  if (y < 2000 || y > 2100) return false;
  if (mo < 1 || mo > 12 || d < 1 || d > 31) return false;
  if (h > 23 || mi > 59 || se > 59) return false;
  return true;
}

function migrationFiles() {
  const tracked = execSync('git ls-files database/migrations', { cwd: ROOT, encoding: 'utf-8' })
    .split('\n').map((s) => s.trim()).filter(Boolean);
  let extra = [];
  try {
    extra = execSync('git ls-files --others --exclude-standard database/migrations', { cwd: ROOT, encoding: 'utf-8' })
      .split('\n').map((s) => s.trim()).filter(Boolean);
  } catch { /* ignore */ }
  return [...new Set([...tracked, ...extra])].filter((p) => p.endsWith('.sql'));
}

function changedMigrationFiles() {
  const out = new Set();
  for (const cmd of [
    'git diff --cached --name-only --diff-filter=ACMR',
    'git ls-files --others --exclude-standard',
  ]) {
    try {
      const lines = execSync(`${cmd} database/migrations`, { cwd: ROOT, encoding: 'utf-8', stdio: ['pipe', 'pipe', 'ignore'] })
        .split('\n').map((s) => s.trim()).filter(Boolean);
      for (const l of lines) if (l.endsWith('.sql')) out.add(l);
    } catch { /* ignore */ }
  }
  return [...out];
}

// ── 1) anchors.json 与单调性 ───────────────────────────────────────────────
const anchorsDoc = existsSync(ANCHORS_FILE) ? readJson(ANCHORS_FILE, 'anchors.json') : null;
if (!existsSync(ANCHORS_FILE)) {
  violations.push('anchors.json 不存在：database/baseline/anchors.json（基线必须登记历史锚点）');
}
const anchors = anchorsDoc && Array.isArray(anchorsDoc.anchors) ? anchorsDoc.anchors : [];

let prev = 0;
for (const [i, a] of anchors.entries()) {
  if (!isLegalAnchor(a.anchor_version)) {
    violations.push(`anchors[${i}] 锚点非法（需 14 位合法时间戳）：${a.anchor_version}`);
    continue;
  }
  const cur = Number(a.anchor_version);
  if (cur < prev) violations.push(`anchors[${i}] 锚点回退：${a.anchor_version} < 上一锚点 ${prev}`);
  prev = cur;
}

// ── 1b) 锚点只增不减（提交阶段拦截“下移锚点”） ──────────────────────────────
// anchors.json 是锚点历史的唯一账本。已提交锚点在暂存版本中消失、或最大锚点变小，
// 都视为「下移锚点」，直接阻断。CI 中 HEAD 即当前提交，此处自然为 no-op。
try {
  const prevRaw = execSync('git show HEAD:database/baseline/anchors.json', {
    cwd: ROOT,
    encoding: 'utf-8',
    stdio: ['pipe', 'pipe', 'ignore'],
  });
  const prevDoc = JSON.parse(prevRaw);
  const prevAnchors = Array.isArray(prevDoc.anchors) ? prevDoc.anchors : [];
  const curSet = new Set(anchors.map((a) => String(a.anchor_version)));
  const removed = prevAnchors
    .map((a) => String(a.anchor_version))
    .filter((v) => !curSet.has(v));
  if (removed.length > 0) {
    violations.push(`anchors.json 删除了已登记锚点（禁止下移/重写历史）：${removed.join(', ')}`);
  }
  const prevMax = prevAnchors.reduce((m, a) => Math.max(m, Number(a.anchor_version) || 0), 0);
  const curMax = anchors.reduce((m, a) => Math.max(m, Number(a.anchor_version) || 0), 0);
  if (prevMax > 0 && curMax < prevMax) {
    violations.push(`anchors.json 最新锚点下移：${curMax} < 上一提交 ${prevMax}`);
  }
} catch { /* 首次提交或无 git 历史：跳过 */ }

// ── 2) 最新锚点 = 最新 baseline 元数据 ─────────────────────────────────────
const metaFiles = existsSync(BASELINE_DIR)
  ? readdirSync(BASELINE_DIR).filter((f) => /^baseline_\d{14}\.json$/.test(f))
  : [];
let latestMeta = null;
for (const f of metaFiles) {
  const m = readJson(join(BASELINE_DIR, f), `基线元数据 ${f}`);
  if (m && (!latestMeta || Number(m.anchor_version) > Number(latestMeta.anchor_version))) latestMeta = m;
}

const latestAnchorEntry = anchors.length ? anchors[anchors.length - 1] : null;
if (latestMeta) {
  if (!isLegalAnchor(latestMeta.anchor_version)) {
    violations.push(`基线元数据锚点非法：${latestMeta.anchor_version}`);
  }
  if (latestAnchorEntry && Number(latestAnchorEntry.anchor_version) !== Number(latestMeta.anchor_version)) {
    violations.push(
      `anchors.json 最新锚点 ${latestAnchorEntry.anchor_version} 与最新基线元数据 ${latestMeta.anchor_version} 不一致（基线更新后必须登记 anchors）`,
    );
  }

  // ── 3) 资产存在 + sha256 一致 ───────────────────────────────────────────
  for (const key of ['schema', 'ledger']) {
    const file = latestMeta[`${key}_file`];
    const expected = latestMeta[`${key}_sha256`];
    if (typeof file !== 'string' || !file) {
      violations.push(`基线元数据缺少 ${key}_file`);
      continue;
    }
    const p = join(BASELINE_DIR, file);
    if (!existsSync(p)) {
      violations.push(`基线资产缺失：database/baseline/${file}`);
      continue;
    }
    if (!expected || !/^[a-f0-9]{64}$/i.test(expected)) {
      violations.push(`基线元数据 ${key}_sha256 缺失/格式非法`);
      continue;
    }
    const actual = sha256(p);
    if (actual !== expected.toLowerCase()) {
      violations.push(`基线资产 sha256 不匹配：${file}（实际 ${actual} ≠ 元数据 ${expected}）`);
    }
  }
  if (latestAnchorEntry) {
    for (const key of ['schema', 'ledger']) {
      const f = `${key}_file`;
      const s = `${key}_sha256`;
      if (latestAnchorEntry[f] && latestAnchorEntry[f] !== latestMeta[f]) {
        violations.push(`anchors.json 最新条目的 ${f} 与基线元数据不一致`);
      }
      if (latestAnchorEntry[s] && latestAnchorEntry[s] !== latestMeta[s]) {
        violations.push(`anchors.json 最新条目的 ${s} 与基线元数据不一致`);
      }
    }
  }

  // ── 3.5) 参考数据基线（存在 / sha256 / 行数清单） ────────────────────────
  const dataMetaFile = `baseline_${latestMeta.anchor_version}_data.json`;
  const dataMetaPath = join(BASELINE_DIR, dataMetaFile);
  if (!existsSync(dataMetaPath)) {
    violations.push(`参考数据基线元数据缺失：database/baseline/${dataMetaFile}（provision-env 默认 --with-reference-data）`);
  } else {
    const dataMeta = readJson(dataMetaPath, `参考数据元数据 ${dataMetaFile}`);
    if (dataMeta) {
      if (Number(dataMeta.anchor_version) !== Number(latestMeta.anchor_version)) {
        violations.push(`参考数据锚点 ${dataMeta.anchor_version} 与结构基线锚点 ${latestMeta.anchor_version} 不一致`);
      }
      const df = dataMeta.data_file;
      const ds = dataMeta.data_sha256;
      if (typeof df !== 'string' || !df) {
        violations.push('参考数据元数据缺少 data_file');
      } else {
        const dp = join(BASELINE_DIR, df);
        if (!existsSync(dp)) {
          violations.push(`参考数据资产缺失：database/baseline/${df}`);
        } else if (!ds || !/^[a-f0-9]{64}$/i.test(ds)) {
          violations.push('参考数据元数据 data_sha256 缺失/格式非法');
        } else if (sha256(dp) !== ds.toLowerCase()) {
          violations.push(`参考数据资产 sha256 不匹配：${df}（实际 ${sha256(dp)} ≠ 元数据 ${ds}）`);
        }
      }
      const rc = dataMeta.row_counts;
      if (!rc || typeof rc !== 'object' || Array.isArray(rc) || Object.keys(rc).length === 0) {
        violations.push('参考数据行数清单为空或格式非法（row_counts 必须为非空对象）');
      } else {
        const keys = Object.keys(rc);
        const bad = keys.filter((k) => !Number.isInteger(rc[k]) || rc[k] < 0);
        if (bad.length) violations.push(`参考数据行数非法：${bad.join(', ')}`);
        const sum = keys.reduce((s, k) => s + Number(rc[k] || 0), 0);
        if (Number(dataMeta.total_rows) !== sum) {
          violations.push(`参考数据 total_rows=${dataMeta.total_rows} 与逐表行数之和 ${sum} 不一致`);
        }
        if (Number(dataMeta.table_count) !== keys.length) {
          violations.push(`参考数据 table_count=${dataMeta.table_count} 与 row_counts 表数 ${keys.length} 不一致`);
        }
        if (sum < 1) violations.push('参考数据总行数为 0（快照不应为空）');
        for (const k of ['public.core_permissions', 'public.core_menus']) {
          if (!(k in rc)) violations.push(`参考数据行数清单缺少关键表：${k}`);
          else if (Number(rc[k]) < 1) violations.push(`关键表行数为 0：${k}`);
        }
        if (Array.isArray(dataMeta.tables)) {
          const listed = new Set(dataMeta.tables);
          for (const k of keys) if (!listed.has(k)) violations.push(`row_counts 表 ${k} 不在 tables 清单`);
          for (const t of dataMeta.tables) if (!(t in rc)) violations.push(`tables 清单表 ${t} 缺少行数`);
        } else {
          violations.push('参考数据元数据缺少 tables 清单');
        }
      }
      if (dataMeta.pii_review && Array.isArray(dataMeta.pii_review.findings) && dataMeta.pii_review.findings.length) {
        violations.push(`参考数据脱敏审查存在 findings：${JSON.stringify(dataMeta.pii_review.findings)}`);
      }
      if (latestAnchorEntry) {
        const pairs = [
          ['data_file', dataMeta.data_file],
          ['data_sha256', dataMeta.data_sha256],
          ['data_table_count', dataMeta.table_count],
          ['data_rows', dataMeta.total_rows],
        ];
        for (const [k, v] of pairs) {
          if (latestAnchorEntry[k] != null && String(latestAnchorEntry[k]) !== String(v)) {
            violations.push(`anchors.json 最新条目的 ${k} 与参考数据元数据不一致`);
          }
        }
      }
    }
  }
// ── 3.6) 锚点与账本自洽：账本里不得有「快照之后才应用、版本号却 <= 锚点」的迁移 ──
// 判据按 installed_on（生产真实应用时刻，+08）对比元数据 generated_at_utc，不按版本号：
// 按版本号取锚点正是失真的来源。2026-12-11 实证——生产在 11-30 一次补跑 26 个版本号更小的
// 迁移，此后每次用旧锚点重建都静默缺 26 段结构（10 个域经理角色、mdm_suppliers 等）。
// 独立版本：scripts/baseline/check-anchor-integrity.py（同一判据，供离线/手工排查）。
if (latestMeta) {
  const ledgerFile = latestMeta.ledger_file;
  const generated = String(latestMeta.generated_at_utc || '').replace('T', ' ').replace('Z', '').slice(0, 19);
  const ledgerPath = typeof ledgerFile === 'string' && ledgerFile ? join(BASELINE_DIR, ledgerFile) : '';
  if (!ledgerPath || !existsSync(ledgerPath)) {
    violations.push(`锚点自洽检查无法执行：账本文件缺失 ${ledgerFile}`);
  } else if (!generated) {
    violations.push('锚点自洽检查无法执行：元数据缺少 generated_at_utc');
  } else {
    const rowRe = /\((\d+),\s*'([^']*)',\s*'(\d{4}-\d{2}-\d{2} \d{2}:\d{2}:\d{2})(?:\.\d+)?\+08'/g;
    const late = [];
    const text = readFileSync(ledgerPath, 'utf-8');
    for (const m of text.matchAll(rowRe)) {
      const cst = Date.parse(`${m[3].replace(' ', 'T')}+08:00`);
      const utc = new Date(cst - 8 * 3600 * 1000).toISOString().slice(0, 19).replace('T', ' ');
      if (utc > generated) late.push(`${m[1]} ${m[3]} ${m[2]}`);
    }
    if (late.length) {
      violations.push(
        `账本里有 ${late.length} 个迁移在快照之后才应用、版本号却 <= 锚点 ${latestMeta.anchor_version}` +
        `（它们不在快照产物里，前向重放也不会执行，重建库会静默缺结构）：${late.slice(0, 5).join('；')}` +
        `${late.length > 5 ? ` …等 ${late.length} 条` : ''}。处理：重新生成基线快照（scripts/migration/gen-baseline.sh，需生产只读）`,
      );
    }
  }
}

}

// ── 4) 新增迁移版本号必须 > 锚点 ────────────────────────────────────────────
const anchorNum = latestMeta ? Number(latestMeta.anchor_version) : (latestAnchorEntry ? Number(latestAnchorEntry.anchor_version) : 0);
const manifestRel = latestAnchorEntry?.migrations_manifest || (latestMeta ? `migrations_at_anchor.json` : '');
const manifestPath = manifestRel ? join(BASELINE_DIR, manifestRel) : '';
const manifest = manifestPath && existsSync(manifestPath) ? readJson(manifestPath, 'migrations_at_anchor.json') : null;
let manifestSet = new Set();
if (manifest && Array.isArray(manifest.files)) manifestSet = new Set(manifest.files);
else if (existsSync(MIG_DIR)) warnings.push('迁移清单缺失或非法：新增迁移检查将无豁免依据');

if (WRITE_MANIFEST) {
  const files = migrationFiles().map((p) => basename(p)).sort();
  const out = {
    anchor_version: anchorNum,
    generated_at_utc: new Date().toISOString().replace(/\.\d+Z$/, 'Z'),
    files,
  };
  writeFileSync(manifestPath || join(BASELINE_DIR, 'migrations_at_anchor.json'), `${JSON.stringify(out, null, 2)}\n`);
  console.log(`[baseline] 已重生成迁移清单：${rel(manifestPath || 'database/baseline/migrations_at_anchor.json')}（${files.length} 条，锚点 ${anchorNum}）`);
  process.exit(0);
}

// ── 4b) 锚点后合入但必须保持历史顺序的迁移（冻结）────────────────────────────
// migrations_at_anchor.json 的语义是「锚点时刻已存在的文件」，不能事后追加；
// 但确实存在「为了空库重放顺序，版本号必须早于锚点」的补建迁移（如 qa_lab_tasks 骨架）。
// 这类文件登记在 post-anchor-frozen.json，只 WARN 不阻断，其余新增迁移照旧必须 > 锚点。
const frozenPath = join(BASELINE_DIR, 'post-anchor-frozen.json');
const frozenMap = new Map();
if (existsSync(frozenPath)) {
  try {
    const doc = readJson(frozenPath, 'post-anchor-frozen.json');
    for (const e of doc?.frozen ?? []) if (e?.file) frozenMap.set(e.file, e.reason ?? '');
  } catch {
    warnings.push('post-anchor-frozen.json 解析失败，冻结豁免不生效');
  }
}

const candidates = CHANGED_ONLY ? changedMigrationFiles() : migrationFiles();
const newOnes = [];
for (const p of candidates) {
  const b = basename(p);
  if (manifestSet.has(b)) continue; // 既存迁移（含定向/跳过白名单）豁免
  if (!/^[0-9]{14}_/.test(b)) {
    violations.push(`新增迁移命名非法（需 14 位版本前缀）：${b}`);
    continue;
  }
  const v = Number(b.slice(0, 14));
  if (!(v > anchorNum)) {
    if (frozenMap.has(b)) {
      warnings.push(`FROZEN 锚点前版本：${b}（version=${v} ≤ anchor=${anchorNum}）—— ${frozenMap.get(b)}`);
    } else {
      violations.push(`新增迁移版本必须 > 锚点：${b}（version=${v} ≤ anchor=${anchorNum}）`);
    }
  } else {
    newOnes.push(b);
  }
}

// ── 输出 ───────────────────────────────────────────────────────────────────
const result = {
  mode: CHANGED_ONLY ? 'changed-only' : 'full',
  anchor: anchorNum,
  baseline_meta: latestMeta ? latestMeta.anchor_version : null,
  anchors_count: anchors.length,
  manifest_files: manifestSet.size,
  data_asset: latestMeta ? `baseline_${latestMeta.anchor_version}_data.sql.gz` : null,
  checked_migrations: candidates.length,
  new_migrations_ok: newOnes.length,
  warnings,
  violations,
  ok: violations.length === 0,
};

if (JSON_MODE) {
  console.log(JSON.stringify(result, null, 2));
} else {
  console.log(`[baseline-integrity] mode=${result.mode} anchor=${anchorNum} meta=${result.baseline_meta} anchors=${result.anchors_count} manifest=${manifestSet.size} data=${result.data_asset || 'MISSING'} checked=${candidates.length}`);
  for (const w of warnings) console.log(`  ⚠ ${w}`);
  if (violations.length) {
    for (const v of violations) console.log(`  ✗ ${v}`);
    console.log(`[baseline-integrity] FAIL（${violations.length} 项）`);
  } else {
    console.log(`[baseline-integrity] PASS（新增迁移 ${newOnes.length} 条均 > 锚点）`);
  }
}
process.exit(violations.length === 0 ? 0 : 1);
