#!/usr/bin/env node
/**
 * 行尾守卫：字节敏感资产不允许出现 CRLF。
 *
 * 背景（2026-12-14 实测）
 * ----------------------
 * `database/checksums.txt` 记录迁移文件的 SHA-256。Windows 上 `core.autocrlf=true`
 * 会把工作区写成 CRLF，账本里的路径键带上 `\r` 后，gen-manifest 的 565 条登记全部
 * 匹配失败，本机门禁红、Linux CI 绿。修过一次之后，需要一条门禁防止复发。
 *
 * 用法
 * ----
 *   node scripts/ci/check-eol.mjs            # 全仓巡检（默认）
 *   node scripts/ci/check-eol.mjs --staged   # 只查暂存文件（pre-commit 用）
 *   node scripts/ci/check-eol.mjs --selftest # 自证：反向样本必须判红
 *
 * 退出码：0 通过 / 1 命中 CRLF / 2 执行错误
 */

import { execFileSync } from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';

const ROOT = execFileSync('git', ['rev-parse', '--show-toplevel'], { encoding: 'utf8' }).trim();

// 与 scripts/dev/normalize-eol.py 的 TARGETS 保持一致
const PROTECTED = [
  { dir: 'database', exts: ['.sql', '.txt', '.yaml', '.yml', '.json'], recursive: true },
  { dir: 'scripts/ci', exts: ['.json'], recursive: false },
  { dir: 'docs/database', exts: ['.json', '.md'], recursive: false },
  { dir: '.github/workflows', exts: ['.yml', '.yaml'], recursive: false },
  { dir: '.', exts: ['.sh'], recursive: false },
];

const MAX_BYTES = 4 * 1024 * 1024;

function isProtected(rel) {
  const p = rel.split(path.sep).join('/');
  for (const rule of PROTECTED) {
    const ext = path.extname(p).toLowerCase();
    if (!rule.exts.includes(ext)) continue;
    if (rule.dir === '.') {
      if (!p.includes('/')) return true;
      continue;
    }
    if (p === rule.dir || p.startsWith(rule.dir + '/')) {
      if (rule.recursive) return true;
      // 非递归：只认该目录下一层，且排除更深目录
      const rest = p.slice(rule.dir.length + 1);
      if (rest && !rest.includes('/')) return true;
    }
  }
  return false;
}

function filesFromGit(args) {
  const out = execFileSync('git', args, { cwd: ROOT, encoding: 'utf8', maxBuffer: 64 * 1024 * 1024 });
  return out.split('\0').filter(Boolean);
}

function scan(relPaths) {
  const hits = [];
  for (const rel of relPaths) {
    if (!isProtected(rel)) continue;
    const abs = path.join(ROOT, rel);
    let st;
    try {
      st = fs.statSync(abs);
    } catch {
      continue; // 已删除
    }
    if (!st.isFile() || st.size > MAX_BYTES) continue;
    const buf = fs.readFileSync(abs);
    let n = 0;
    for (let i = 1; i < buf.length; i += 1) {
      if (buf[i] === 0x0a && buf[i - 1] === 0x0d) n += 1;
    }
    if (n > 0) hits.push({ rel, n });
  }
  return hits;
}

function report(hits, scope) {
  if (hits.length === 0) {
    console.log(`[eol] PASS：${scope}未发现 CRLF`);
    return 0;
  }
  console.error(`[eol] FAIL：${scope}${hits.length} 个字节敏感文件含 CRLF`);
  for (const { rel, n } of hits.slice(0, 40)) console.error(`  ${String(n).padStart(6)}  ${rel}`);
  if (hits.length > 40) console.error(`  ... 其余 ${hits.length - 40} 个略`);
  console.error('[eol] 处置：python3 scripts/dev/normalize-eol.py --apply，然后重新生成账本');
  return 1;
}

function selftest() {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'eol-selftest-'));
  const lf = path.join(dir, 'ok.sql');
  const crlf = path.join(dir, 'bad.sql');
  fs.writeFileSync(lf, 'select 1;\nselect 2;\n');
  fs.writeFileSync(crlf, 'select 1;\r\nselect 2;\r\n');

  // 直接对临时文件做字节判断，验证判据本身，而不是验证 git 列表
  const count = (p) => {
    const b = fs.readFileSync(p);
    let n = 0;
    for (let i = 1; i < b.length; i += 1) if (b[i] === 0x0a && b[i - 1] === 0x0d) n += 1;
    return n;
  };
  const okClean = count(lf) === 0;
  const okDetect = count(crlf) === 2;
  fs.rmSync(dir, { recursive: true, force: true });

  if (okClean && okDetect) {
    console.log('[eol][selftest] 自证通过：LF 样本判绿、CRLF 样本判红（2 处命中）');
    return 0;
  }
  console.error(`[eol][selftest] 自证失败：clean=${okClean} detect=${okDetect}`);
  return 1;
}

function main() {
  const args = process.argv.slice(2);
  if (args.includes('--selftest')) return selftest();
  if (args.includes('--staged')) {
    const staged = filesFromGit(['diff', '--cached', '--name-only', '--diff-filter=ACM', '-z']);
    return report(scan(staged), '暂存区');
  }
  const tracked = filesFromGit(['ls-files', '-z']);
  return report(scan(tracked), '工作区');
}

try {
  process.exit(main());
} catch (err) {
  console.error(`[eol] 执行错误：${err.message}`);
  process.exit(2);
}