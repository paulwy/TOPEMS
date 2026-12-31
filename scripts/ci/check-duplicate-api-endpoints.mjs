#!/usr/bin/env node
/**
 * 前端 API 端点重复绑定棘轮门禁
 *
 * 问题：同一个后端端点（同一 apiClient 分组 + HTTP 方法 + 路径）在前端被两个以上
 * API 模块各绑定一次，就等于同一份契约有两个真相源——一边改路径、一边补类型，
 * 页面调到哪个模块全凭运气，后端改契约时必然漏改一处。
 *
 *
 * 覆盖范围（刻意收窄，别当全量门禁）：只认 apps/web/src/api/** 下的绑定声明，
 * 且只认 `apiClient.<group>.<method>('<path>')` 这一种形态；页面里直连
 * `apiClient.get(...)`、裸 `request({...})`、以及经工厂/断言生成的绑定都不在
 * 扫描面内——那几类由 P6/P7 API Audit Gate 负责。
 * 判据：扫 apps/web/src/api/**\/*.ts（跳过 __tests__），抓
 *   apiClient.<group>.<method>('<path>')  /  "..."  /  `...`
 * 路径里的 `${...}` 归一成 `{}`（动态段视为同一端点），然后按
 *   "<group> <METHOD> <path>"
 * 聚合成键。同一个键出现在两个及以上文件即判重复绑定。
 *
 * 口径：只判跨文件重复。同一文件内多次绑定同一端点（例如列表/详情共用路径）
 * 不算重复真相源，不判。
 *
 * 覆盖边界：
 *   - 只看 apps/web/src/api/**，不含 packages/*、apps/mobile、apps/desktop，也不覆盖
 *     页面里绕过 API 模块直接用 apiClient 的调用（那些由 api-contract 对账管）。
 *   - 跳过 generated/ 等代码生成目录：生成客户端天然覆盖全量端点，把它核对成「另一个
 *     真相源」只会冻结一大类无法消除的重复，稀释棘轮价值；这里只判「手写 ↔ 手写」。
 *
 * 用法：
 *   node scripts/ci/check-duplicate-api-endpoints.mjs            # 跑门禁，红则 exit 1
 *   node scripts/ci/check-duplicate-api-endpoints.mjs --report   # 只报当前重复清单
 *   node scripts/ci/check-duplicate-api-endpoints.mjs --update-baseline  # 重写基线
 *   node scripts/ci/check-duplicate-api-endpoints.mjs --selftest # 自检（夹具四态）
 *   node scripts/ci/check-duplicate-api-endpoints.mjs --root <dir>
 *
 * 基线只减不增；基线里已经没有重复的键属于陈旧条目，必须核销（否则同样判红）。
 */

import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const HERE = path.dirname(fileURLToPath(import.meta.url));
const REPO_ROOT = path.resolve(HERE, '..', '..');
const BASELINE_REL = 'scripts/ci/api-endpoint-duplicates-baseline.json';
const API_DIR_REL = 'apps/web/src/api';

const CALL_RE =
  /apiClient\.([A-Za-z_$][\w$]*)\.(get|post|put|patch|delete)\(\s*(?:`([^`]*)`|'([^']*)'|"([^"]*)")/g;

function normalizePath(raw) {
  const trimmed = raw.trim();
  const collapsed = trimmed.replace(/\$\{[^}]*\}/g, '{}');
  if (collapsed.length > 1 && collapsed.endsWith('/')) return collapsed.slice(0, -1);
  return collapsed;
}

function walk(dir, out = []) {
  for (const entry of fs.readdirSync(dir, { withFileTypes: true })) {
    const full = path.join(dir, entry.name);
    if (entry.isDirectory()) {
      // generated/ 是代码生成的客户端，天然覆盖全量端点，不参与「手写 ↔ 手写」重复判定
      if (entry.name === '__tests__' || entry.name === 'node_modules' || entry.name === 'generated')
        continue;
      walk(full, out);
    } else if (entry.isFile() && /\.(ts|tsx)$/.test(entry.name)) {
      out.push(full);
    }
  }
  return out;
}

function collect(rootDir) {
  const apiDir = path.join(rootDir, API_DIR_REL);
  if (!fs.existsSync(apiDir)) return { bindings: new Map(), files: 0 };
  const bindings = new Map();
  const files = walk(apiDir);
  for (const file of files) {
    const rel = path.relative(rootDir, file).split(path.sep).join('/');
    const source = fs.readFileSync(file, 'utf8');
    CALL_RE.lastIndex = 0;
    let match = CALL_RE.exec(source);
    while (match !== null) {
      const [, group, method, tpl, single, dbl] = match;
      const raw = tpl ?? single ?? dbl ?? '';
      const key = `${group} ${method.toUpperCase()} ${normalizePath(raw)}`;
      if (!bindings.has(key)) bindings.set(key, []);
      bindings.get(key).push(rel);
      match = CALL_RE.exec(source);
    }
  }
  return { bindings, files: files.length };
}

function duplicatesOf(bindings) {
  const dups = new Map();
  for (const [key, files] of bindings) {
    const unique = [...new Set(files)].sort();
    if (unique.length > 1) dups.set(key, unique);
  }
  return dups;
}

function loadBaseline(rootDir) {
  const file = path.join(rootDir, BASELINE_REL);
  if (!fs.existsSync(file)) return null;
  try {
    const parsed = JSON.parse(fs.readFileSync(file, 'utf8'));
    if (!Array.isArray(parsed.entries)) return null;
    return new Set(parsed.entries.map((entry) => entry.key));
  } catch {
    return null;
  }
}

function writeBaseline(rootDir, dups) {
  const entries = [...dups.keys()].sort().map((key) => ({ key, files: dups.get(key) }));
  const payload = {
    version: 1,
    note: '前端 API 端点重复绑定基线：同一 apiClient 分组 + 方法 + 路径在多个模块各绑一次。只减不增，陈旧条目必须核销。',
    entries,
  };
  const file = path.join(rootDir, BASELINE_REL);
  fs.mkdirSync(path.dirname(file), { recursive: true });
  fs.writeFileSync(file, `${JSON.stringify(payload, null, 2)}\n`);
  return entries.length;
}

function runCheck(rootDir, { reportOnly = false } = {}) {
  const { bindings, files } = collect(rootDir);
  const dups = duplicatesOf(bindings);
  const baseline = loadBaseline(rootDir);

  if (reportOnly) {
    console.log(`扫描 ${files} 个 API 模块文件，${bindings.size} 个端点绑定，跨文件重复 ${dups.size} 个：`);
    for (const [key, dupFiles] of [...dups.entries()].sort()) {
      console.log(`  ${key}`);
      for (const f of dupFiles) console.log(`      ${f}`);
    }
    return 0;
  }

  if (baseline === null) {
    console.error(`✗ 缺少基线 ${BASELINE_REL}，先跑 --update-baseline 生成并提交`);
    return 1;
  }

  const fresh = [...dups.keys()].filter((key) => !baseline.has(key)).sort();
  const stale = [...baseline].filter((key) => !dups.has(key)).sort();

  if (fresh.length === 0 && stale.length === 0) {
    console.log(`✓ API 端点无新增重复绑定（扫描 ${files} 个文件，${bindings.size} 个绑定，基线内 ${baseline.size} 个）`);
    return 0;
  }

  if (fresh.length > 0) {
    console.error(`✗ 新增 ${fresh.length} 处跨文件重复端点绑定（同一端点只允许一个 API 模块负责）：`);
    for (const key of fresh) {
      console.error(`  ${key}`);
      for (const f of dups.get(key)) console.error(`      ${f}`);
    }
    console.error('  处理：把重复绑定合并到在用模块（或删除零引用模块），再跑 --update-baseline 收缩基线。');
  }

  if (stale.length > 0) {
    console.error(`✗ 基线里有 ${stale.length} 条陈旧条目（已不再重复），必须核销：`);
    for (const key of stale) console.error(`  ${key}`);
    console.error('  处理：确认对应模块已收口后跑 --update-baseline 收缩基线。');
  }

  return 1;
}

function writeTempRoot(rootDir, files) {
  const apiDir = path.join(rootDir, API_DIR_REL);
  for (const [rel, content] of Object.entries(files)) {
    const full = path.join(apiDir, rel);
    fs.mkdirSync(path.dirname(full), { recursive: true });
    fs.writeFileSync(full, content);
  }
}

let tmpRoot = process.env.TMPDIR || '/tmp';
try {
  fs.accessSync(tmpRoot, fs.constants.W_OK);
} catch {
  console.error(`✗ 自证无法创建临时目录（${tmpRoot} 不可写），换 TMPDIR 后重跑 --selftest`);
  process.exit(1);
}

function withTempRoot(fn) {
  const tmp = fs.mkdtempSync(path.join(tmpRoot, 'dupe-api-'));
  try {
    return fn(tmp);
  } finally {
    fs.rmSync(tmp, { recursive: true, force: true });
  }
}

function runSelftest() {
  const cases = [];

  // 1) 两个模块绑同一端点 → 判重复
  cases.push(
    withTempRoot((root) => {
      writeTempRoot(root, {
        'wms/a.ts': "apiClient.wms.get('/smart-replenishment/rules');\n",
        'wms/b.ts': 'apiClient.wms.get(`/smart-replenishment/rules`);\n',
      });
      const dups = duplicatesOf(collect(root).bindings);
      return { name: '跨模块重复端点', ok: dups.size === 1, detail: [...dups.keys()].join(',') };
    })
  );

  // 2) 不同模块各管各的端点 → 放行
  cases.push(
    withTempRoot((root) => {
      writeTempRoot(root, {
        'wms/a.ts': "apiClient.wms.get('/smart-replenishment/rules');\n",
        'wms/b.ts': "apiClient.wms.get('/smart-replenishment/orders');\n",
      });
      const dups = duplicatesOf(collect(root).bindings);
      return { name: '互不相干的端点', ok: dups.size === 0, detail: [...dups.keys()].join(',') };
    })
  );

  // 3) 同一文件内多次绑定同一路径 → 放行（不算跨文件重复真相源）
  cases.push(
    withTempRoot((root) => {
      writeTempRoot(root, {
        'wms/a.ts':
          "apiClient.wms.get('/orders');\napiClient.wms.post('/orders');\napiClient.wms.get('/orders');\n",
      });
      const dups = duplicatesOf(collect(root).bindings);
      return { name: '同文件内多次绑定', ok: dups.size === 0, detail: [...dups.keys()].join(',') };
    })
  );

  // 4) 动态段归一：/x/${id} 与 /x/${code} 视为同一端点 → 判重复
  cases.push(
    withTempRoot((root) => {
      writeTempRoot(root, {
        'wms/a.ts': 'apiClient.wms.get(`/orders/${id}`);\n',
        'wms/b.ts': 'apiClient.wms.get(`/orders/${code}`);\n',
      });
      const dups = duplicatesOf(collect(root).bindings);
      return { name: '动态段归一', ok: dups.size === 1, detail: [...dups.keys()].join(',') };
    })
  );

  let failed = 0;
  for (const c of cases) {
    if (c.ok) {
      console.log(`  PASS（selftest 自证） ${c.name}`);
    } else {
      failed += 1;
      console.error(`  FAIL（selftest 自证判红） ${c.name}（实际：${c.detail}）`);
    }
  }
  if (failed > 0) {
    console.error(`✗ 自证失败 ${failed}/${cases.length} 项（夹具判据与实现不一致）`);
    return 1;
  }
  console.log(
    `✓ 自证通过 ${cases.length}/${cases.length}（跨模块重复判红 / 互不相干放行 / 同文件多次放行 / 动态段归一判红）`
  );
  return 0;
}

function main() {
  const argv = process.argv.slice(2);
  const rootIdx = argv.indexOf('--root');
  const rootDir = rootIdx >= 0 && argv[rootIdx + 1] ? path.resolve(argv[rootIdx + 1]) : REPO_ROOT;

  if (argv.includes('--selftest')) return runSelftest();
  if (argv.includes('--report')) return runCheck(rootDir, { reportOnly: true });
  if (argv.includes('--update-baseline')) {
    const { bindings, files } = collect(rootDir);
    const dups = duplicatesOf(bindings);
    const count = writeBaseline(rootDir, dups);
    console.log(`✓ 已写基线 ${BASELINE_REL}：${count} 条（扫描 ${files} 个文件，${bindings.size} 个绑定）`);
    return 0;
  }
  return runCheck(rootDir);
}

process.exit(main());
