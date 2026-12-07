#!/usr/bin/env node
/**
 * Dependency Security Gate (V515)
 *
 * Runs `pnpm audit` against the official npm registry and fails the build when
 * a CRITICAL advisory appears that is not on the allowlist.
 *
 * Rationale:
 *  - Local default registry (npmmirror) lacks the audit endpoint, so the
 *    official registry is forced explicitly.
 *  - Critical advisories on the allowlist are known, dev-only build-chain
 *    issues (decompress / tar / vitest) with no runtime exposure; see
 *    dependency-audit-allowlist.json.
 *  - Any NEW critical advisory (not on the allowlist) blocks CI so newly
 *    introduced vulnerabilities cannot slip through.
 *
 * Usage: node scripts/ci/check-dependency-audit.cjs
 * Exit codes: 0 = pass, 1 = blocking advisories found
 */
'use strict';

const { execSync } = require('node:child_process');
const fs = require('node:fs');
const path = require('node:path');

const ALLOWLIST = new Set(
  JSON.parse(
    fs.readFileSync(
      path.resolve(process.env.GATE_AUDIT_ALLOWLIST || path.join(__dirname, 'dependency-audit-allowlist.json')),
      'utf8'
    )
  ).advisories
);

/**
 * 自证（--selftest）：用 GATE_AUDIT_JSON 喂审计输出（不起 pnpm / 不联网），
 * 反证「critical 且在 allowlist 放行 / 新 critical 阻断 / 只有 high 也算通过」。
 */
function selftest() {
  const os = require('node:os');
  const { spawnSync } = require('node:child_process');
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'dependency-audit-selftest-'));
  const jsonPath = path.join(dir, 'audit.json');
  const allowPath = path.join(dir, 'allow.json');
  const fails = [];
  const run = () =>
    spawnSync(process.execPath, [__filename], {
      encoding: 'utf8',
      env: { ...process.env, GATE_AUDIT_JSON: jsonPath, GATE_AUDIT_ALLOWLIST: allowPath },
    });
  const writeAudit = (advisories, meta) =>
    fs.writeFileSync(jsonPath, JSON.stringify({ advisories, metadata: { vulnerabilities: meta } }));
  try {
    fs.writeFileSync(allowPath, JSON.stringify({ advisories: ['1111'] }));

    // 1) critical 但已在 allowlist → 放行
    writeAudit({ '1111': { severity: 'critical', module_name: 'tar' } }, { critical: 1, total: 1 });
    if (run().status !== 0) fails.push('allowlist 内 critical 未放行');

    // 2) 新 critical（不在 allowlist）→ 阻断
    writeAudit({ '2222': { severity: 'critical', module_name: 'decompress' } }, { critical: 1, total: 1 });
    const blocked = run();
    if (blocked.status !== 1) fails.push(`新 critical 未阻断 exit=${blocked.status}`);
    else if (!/BLOCKS/.test(blocked.stderr)) fails.push('未标出 BLOCKS');

    // 3) 只有 high/moderate → 通过（本门禁只挡 critical）
    writeAudit({ '3333': { severity: 'high', module_name: 'x' } }, { high: 1, total: 1 });
    if (run().status !== 0) fails.push('仅 high 未放行');
  } finally {
    fs.rmSync(dir, { recursive: true, force: true });
  }
  if (fails.length) {
    console.error('[dependency-audit-selftest] SELFTEST FAIL');
    for (const f of fails) console.error('  - ' + f);
    return 1;
  }
  console.log('[dependency-audit-selftest] SELFTEST PASS：allowlist 内放行 / 新 critical 阻断 / 仅 high 通过');
  return 0;
}

function main() {
  if (process.argv.includes('--selftest')) process.exit(selftest());
  let raw = '';
  if (process.env.GATE_AUDIT_JSON) {
    raw = fs.readFileSync(process.env.GATE_AUDIT_JSON, 'utf8');
  } else try {
    raw = execSync('pnpm audit --registry https://registry.npmjs.org --json', {
      encoding: 'utf8',
      maxBuffer: 64 * 1024 * 1024,
      stdio: ['ignore', 'pipe', 'pipe'],
    }).toString();
  } catch (err) {
    // pnpm audit exits non-zero when vulnerabilities exist; stdout still holds JSON
    raw = (err.stdout ? err.stdout.toString() : '') || raw;
    if (!raw) {
      console.error('❌ pnpm audit failed to produce output:', err.message || err);
      process.exit(1);
    }
  }

  let data;
  try {
    data = JSON.parse(raw);
  } catch (e) {
    console.error('❌ Failed to parse pnpm audit JSON output');
    process.exit(1);
  }

  const advisories = data.advisories || {};
  const critical = Object.entries(advisories)
    .filter(([, v]) => v && v.severity === 'critical')
    .sort((a, b) => a[0].localeCompare(b[0]));

  const blockers = critical.filter(([id]) => !ALLOWLIST.has(id));

  // ── Summary ──────────────────────────────────────────────────────────────
  const lines = ['## Dependency Security Audit (pnpm audit @ npmjs)', ''];
  const meta = (data.metadata || {}).vulnerabilities || {};
  const total =
    meta.total ??
    (meta.critical ?? 0) + (meta.high ?? 0) + (meta.moderate ?? 0) + (meta.low ?? 0);
  lines.push(
    `| severity | count |`,
    `| --- | --- |`,
    `| critical | ${meta.critical ?? 0} |`,
    `| high | ${meta.high ?? 0} |`,
    `| moderate | ${meta.moderate ?? 0} |`,
    `| low | ${meta.low ?? 0} |`,
    `| total | ${total} |`,
    ''
  );

  if (critical.length === 0) {
    lines.push('✅ No critical advisories.');
  } else {
    lines.push('**Critical advisories:**');
    lines.push('', '| advisory | package | allowlisted |', '| --- | --- | --- |');
    for (const [id, v] of critical) {
      const allowed = ALLOWLIST.has(id) ? '✅ yes' : '⛔ NO — BLOCKS';
      lines.push(`| ${id} | ${v.module_name} | ${allowed} |`);
    }
    lines.push('');
  }

  if (blockers.length > 0) {
    lines.push('⛔ **New critical advisory(ies) not on the allowlist — CI blocked.**');
    lines.push(
      'Action: upgrade the dependency or add the advisory id to ' +
        '`scripts/ci/dependency-audit-allowlist.json` only after verifying it is ' +
        'a dev-only, accepted-risk issue.'
    );
    console.error(lines.join('\n'));
    process.exit(1);
  }

  lines.push('✅ Gate passed: no un-allowlisted critical advisories.');
  console.log(lines.join('\n'));
  process.exit(0);
}

main();
