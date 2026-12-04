#!/usr/bin/env node
/**
 * 迁移账本 ↔ 磁盘文件 对账
 *
 * 检查 `_sqlx_migrations` 中已应用、但 database/migrations 下无对应文件的版本。
 * 只报告与登记，不生成/修改 SQL（避免伪造迁移）。
 *
 * 用法：
 *   node scripts/ci/check-migration-files.mjs            # 报告
 *   node scripts/ci/check-migration-files.mjs --write    # 另写 docs/database/MISSING-ON-DISK.md
 *   node scripts/ci/check-migration-files.mjs --strict   # 有缺失则退出 1
 */
import fs from 'node:fs';
import path from 'node:path';
import { execFileSync } from 'node:child_process';
import { fileURLToPath } from 'node:url';

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '../..');
const MIGRATIONS = path.join(ROOT, 'database/migrations');
// 报告类文档不放 database/migrations（那里视作迁移文件，禁止内容变更），改落 docs/database
const REPORT_FILE = path.join(ROOT, 'docs/database/MISSING-ON-DISK.md');
const WRITE = process.argv.includes('--write');
const STRICT = process.argv.includes('--strict');

function loadDatabaseUrl() {
  if (process.env.DATABASE_URL) return process.env.DATABASE_URL;
  const envFile = path.join(ROOT, '.env');
  if (!fs.existsSync(envFile)) return null;
  for (const line of fs.readFileSync(envFile, 'utf8').split('\n')) {
    const m = line.match(/^\s*DATABASE_URL\s*=\s*["']?([^"'\s]+)["']?\s*$/);
    if (m) return m[1];
  }
  return null;
}

const files = fs
  .readdirSync(MIGRATIONS)
  .filter((f) => f.endsWith('.sql'))
  .map((f) => ({ file: f, version: (f.match(/^(\d+)/) || [])[1] }))
  .filter((f) => f.version)
  .map((f) => ({ ...f, version: String(BigInt(f.version)) }));
const diskVersions = new Set(files.map((f) => f.version));

const url = loadDatabaseUrl();
if (!url) {
  console.log('[migrations] SKIP：未配置 DATABASE_URL');
  process.exit(0);
}

let rows;
try {
  const out = execFileSync(
    'psql',
    [
      url,
      '-At',
      '-F',
      '\t',
      '-c',
      'select version, description, success, installed_on from _sqlx_migrations order by version',
    ],
    { encoding: 'utf8' }
  );
  rows = out
    .split('\n')
    .filter(Boolean)
    .map((line) => {
      const [version, description, success, installedOn] = line.split('\t');
      return { version: String(BigInt(version)), description, success, installedOn };
    });
} catch (err) {
  console.error('[migrations] 数据库不可用，跳过：', err.message.split('\n')[0]);
  process.exit(0);
}

const missing = rows.filter((r) => !diskVersions.has(r.version));
const ledger = new Set(rows.map((r) => r.version));
const unapplied = files.filter((f) => !ledger.has(f.version));

console.log(
  `[migrations] 账本 ${rows.length} / 磁盘 ${files.length}｜已应用无文件 ${missing.length}｜有文件未应用 ${unapplied.length}`
);
for (const m of missing) console.log(`  MISSING ${m.version}  ${m.description}  success=${m.success}`);

if (WRITE) {
  const lines = [
    '# 迁移账本有记录、磁盘无文件（自动生成）',
    '',
    `生成时间：${new Date().toISOString()}`,
    `账本：\`_sqlx_migrations\` ${rows.length} 条；磁盘 \`database/migrations\` ${files.length} 个 .sql`,
    '',
    '> 这些版本已在库中执行，但仓库没有对应 SQL。空库重建会缺这一段。',
    '> 补档方式：从生产/备份库导出该版本实际执行的 DDL，或由当次发布人补交原文；**不要**凭空重写。',
    '',
    '| version | description | success | installed_on |',
    '|---|---|---|---|',
    ...missing.map((m) => `| ${m.version} | ${m.description} | ${m.success} | ${m.installedOn} |`),
    '',
  ];
  fs.mkdirSync(path.dirname(REPORT_FILE), { recursive: true });
  fs.writeFileSync(REPORT_FILE, lines.join('\n'));
  console.log(`[migrations] 已写 ${path.relative(ROOT, REPORT_FILE)}`);
}

if (STRICT && missing.length) process.exit(1);
