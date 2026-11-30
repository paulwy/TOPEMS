#!/usr/bin/env node
/**
 * Token 分层冲突检查（P2-11：设计源收敛的门禁部分）
 *
 * 背景：前端有两层 CSS 变量
 *   1) apps/web/src/theme/generated-tokens.css —— 由 packages/tokens/src/tokens.ts 生成，
 *      经 index.css 全局引入，是**亮色基础层**（唯一生成源）。
 *   2) apps/web/src/theme/redesign-tokens.css —— 重设计层，:root 给暗色默认值、
 *      [data-theme='light'] 给亮色覆盖，被 25 个页面按需 import。
 *
 * 两层同名变量若取值不同，谁生效取决于文件加载顺序，属隐性漂移。
 * 本脚本把冲突固化成基线：**冲突数量只允许下降，不允许新增**。
 *
 * 用法：
 *   node scripts/check-token-layers.mjs                 # 打印冲突清单
 *   node scripts/check-token-layers.mjs --check         # 只校验不写文件
 *   node scripts/check-token-layers.mjs --gate          # 冲突数 > 基线即失败（CI/钩子）
 *   node scripts/check-token-layers.mjs --update        # 重写基线（仅在下调冲突后使用）
 *
 * 退出码：0 通过 / 1 失败
 */
import fs from 'fs';
import path from 'path';
import { fileURLToPath } from 'url';

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const rootDir = path.resolve(__dirname, '..');
const THEME_DIR = path.join(rootDir, 'apps/web/src/theme');
const GENERATED = path.join(THEME_DIR, 'generated-tokens.css');
const REDESIGN = path.join(THEME_DIR, 'redesign-tokens.css');
const BASELINE = path.join(rootDir, 'scripts/ci/token-layer-conflicts.json');

/** 抽出 css 文本中的 `--name: value;` 映射（同名取最后一次声明，符合 CSS 层叠） */
function parseVars(file) {
  const text = fs.readFileSync(file, 'utf8').replace(/\/\*[\s\S]*?\*\//g, '');
  const map = new Map();
  const re = /(--[\w-]+)\s*:\s*([^;]+);/g;
  let m;
  while ((m = re.exec(text)) !== null) {
    map.set(m[1], m[2].replace(/\s+/g, ' ').trim());
  }
  return map;
}

const generated = parseVars(GENERATED);
const redesign = parseVars(REDESIGN);

const shared = [...generated.keys()].filter((k) => redesign.has(k)).sort();
const conflicts = [];
for (const name of shared) {
  const a = generated.get(name);
  const b = redesign.get(name);
  if (a !== b) conflicts.push({ name, generated: a, redesign: b });
}

const report = {
  updated_at: new Date().toISOString().slice(0, 10),
  generated_total: generated.size,
  redesign_total: redesign.size,
  shared_total: shared.length,
  conflict_total: conflicts.length,
  conflicts,
};

const args = process.argv.slice(2);
const isGate = args.includes('--gate');
const isCheck = args.includes('--check');
const isUpdate = args.includes('--update');

console.log('========================================');
console.log('Token 分层冲突检查');
console.log('========================================');
console.log(`generated-tokens.css 变量: ${generated.size}`);
console.log(`redesign-tokens.css  变量: ${redesign.size}`);
console.log(`同名变量: ${shared.length}`);
console.log(`取值冲突: ${conflicts.length}`);

if (conflicts.length > 0) {
  console.log('\n冲突清单（同名不同值，加载顺序决定生效值）:');
  for (const c of conflicts.slice(0, 40)) {
    console.log(`  ${c.name}`);
    console.log(`    generated: ${c.generated.slice(0, 80)}`);
    console.log(`    redesign : ${c.redesign.slice(0, 80)}`);
  }
  if (conflicts.length > 40) console.log(`  ... 还有 ${conflicts.length - 40} 条`);
}

if (isUpdate) {
  fs.writeFileSync(BASELINE, `${JSON.stringify(report, null, 2)}\n`);
  console.log(`\n已写入基线：${path.relative(rootDir, BASELINE)}`);
  process.exit(0);
}

if (!isCheck && !isGate) {
  process.exit(0);
}

let baselineTotal = 0;
try {
  baselineTotal = JSON.parse(fs.readFileSync(BASELINE, 'utf8')).conflict_total ?? 0;
} catch {
  baselineTotal = 0;
}

if (conflicts.length > baselineTotal) {
  console.error(
    `\n[Gate TOKEN-LAYERS] FAIL：冲突 ${conflicts.length} > 基线 ${baselineTotal}`,
  );
  console.error('  新增同名不同值请二选一：');
  console.error('  a) 值应随 token 走 → 改 redesign-tokens.css 引用 var(--同名) 或删除该行；');
  console.error('  b) 是 redesign 独有的暗色语义 → 起独立变量名（如 --rd-*），不要复用基础层名字。');
  process.exit(1);
}
console.log(`\n[Gate TOKEN-LAYERS] PASS：冲突 ${conflicts.length} ≤ 基线 ${baselineTotal}`);
