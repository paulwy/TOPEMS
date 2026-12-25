#!/usr/bin/env node
/**
 * 租户上下文门禁（W7 第二步配套，2026-11-11）
 *
 * 背景：`get_tenant_id` 的随机 UUID 兜底把「缺租户」变成静默的跨租户读 / 孤儿写。
 * 第二步改造前，先把两类**新增**回归挡住，存量以基线冻结、分批清理：
 *
 *   R1 event_handlers 系统通道
 *      `svc/<svc>/src/**\/event_handlers/**.rs` 里出现 `scope_system` /
 *      `scope_read_system`。事件消费只允许用 payload 里的租户走请求作用域；
 *      系统通道只允许后台任务，且必须显式登记。
 *
 *   R2 modules 裸池回归
 *      `svc/<svc>/src/modules/**.rs` 里直接使用 `state.pool`（绕过 `Db::scope*`，
 *      查询拿不到 `app.tenant_id`）。存量按文件计数冻结，新增即失败。
 *      例外（2026-12-10）：`state.pool` 字段类型本身是 `Db`（pm / mobile / gis 的）
 *      —— 那是受守卫的数据库句柄，`.scope_with(txn)` 走的是 Db 既有 API，不存在
 *      「绕过 Db 直连池」。判据按 handler 的 `State(state): State<X>` 解析 X 的
 *      `pool` 字段类型，只有 `Db` 豁免；解析不出类型时 fail-closed 照旧判红，
 *      `--selftest` 六态反证（见文件末尾 selftest()）。
 *      2026-12-11 判据收紧：删掉「权限校验传池不计 R2」的豁免（`check_permission` /
 *      `check_module_permission` 的 db 参数本就未被使用，权限判定是 claims-only），
 *      mes 205 处与 unified-core 2 处随之改为不传池；此后任何 `state.pool` 进入
 *      modules 都得走 `Db::scope*` 或显式登记。
 *
 *   R3 event_handlers 吞错
 *      `let _ = self...` 或旧 `subscribe_master_data`，错误被日志吞掉后仍 ACK；
 *      纯观测/广播需 `// event-handler-observability|best-effort: <原因>`。
 *
 *   R4 event_handlers 裸池
 *      直接引用 `&self.db`，绕过 `Db::scope_for_tenant`；事件处理器必须按
 *      payload 租户开作用域，存量已清零，新增即失败。
 *
 * 豁免：同一行或上一行有 `// tenant-system: <原因>`。
 * 约定说明见 `lib/shared-db/src/schema.rs` 模块头。
 *
 * 用法：
 *   node scripts/ci/check-tenant-context.cjs                  # 全量 + 基线比对
 *   node scripts/ci/check-tenant-context.cjs --changed-only   # 仅暂存文件（pre-commit）
 *   node scripts/ci/check-tenant-context.cjs --update-baseline
 *   node scripts/ci/check-tenant-context.cjs --json
 *
 * 退出码：0 = 无新增违规（存量基线内）；1 = 有新增违规 / 基线缺失；2 = 运行错误。
 */
'use strict';

const fs = require('fs');
const path = require('path');
const { execSync } = require('child_process');

const ROOT = path.resolve(__dirname, '..', '..');
const BASELINE_PATH = path.join(__dirname, 'tenant-context-baseline.json');
const ANNOTATION = /\/\/\s*tenant-system\s*:/;
// 事件处理器豁免：纯观测日志或明确 best-effort 广播，必须写明原因。
const EVENT_HANDLER_ANNOTATION = /\/\/\s*event-handler-(observability|best-effort)\s*:/;

// W7-B4-EHS 定案（D5）：曾豁免 `Db::new(pool.clone()).scope_with(...)` 这一种形态
// （复用 tenant_middleware 已开启的请求级 RLS 事务）。W7-B4-EHS-FOLLOWUP-1 已把这
// 5 处改为 `state.db.scope_for_tenant(...)` 自开作用域（不再引用 state.pool、也不再
// 预开请求事务），因此白名单清空；本轮起该形态一律计入 R2，命中数不得超过 0。
const SCOPED_CONSTRUCTION_WHITELIST = [];

function isScopedConstruction(lines, idx) {
  const line = lines[idx];
  if (!/Db\s*::\s*new\s*\(/.test(line) || !/state\s*\.\s*pool\s*\.\s*clone\s*\(\s*\)/.test(line)) {
    return false;
  }
  const end = Math.min(lines.length, idx + 16);
  for (let k = idx; k < end; k++) {
    if (/\.\s*scope_with\s*\(/.test(lines[k])) return true;
  }
  return false;
}

const args = new Set(process.argv.slice(2));
const changedOnly = args.has('--changed-only');
const updateBaseline = args.has('--update-baseline');
const asJson = args.has('--json');

/** 判据自证：受守卫 Db 池豁免必须只对 `pool: Db` 生效，解析不出类型时仍判红，权限校验传池不再豁免。 */
function selftest() {
  const rel = 'svc/selftest-a/src/modules/demo.rs';
  const handler = (stateTy, body) => `
async fn handler_${stateTy.toLowerCase()}(
    State(state): State<${stateTy}>,
    Extension(txn): Extension<RlsTxnCell>,
) -> Response {
${body}
}
`;
  const cases = [
    {
      name: '① state.pool 是 Db（受守卫句柄）→ 不判 R2',
      text: `pub struct DemoState {
    pub pool: Db,
    pub event_publisher: Option<Arc<X>>,
}
${handler('DemoState', '    let mut scope = match state.pool.scope_with(txn).await {\n        Ok(s) => s,\n        Err(_) => return e(),\n    };')}`,
      expect: 0,
    },
    {
      name: '② state.pool 是 PgPool（裸池）→ 判 R2',
      text: `pub struct DemoState {
    pub pool: PgPool,
}
${handler('DemoState', '    let cnt = sqlx::query("x").fetch_all(&state.pool).await;')}`,
      expect: 1,
    },
    {
      name: '③ 同文件两个 state：Db 的不计、PgPool 的计（按 handler 解析，非文件级）',
      text: `pub struct DbState {
    pub pool: Db,
}
pub struct RawState {
    pub pool: PgPool,
}
${handler('DbState', '    let mut s = state.pool.scope_with(txn).await;')}
${handler('RawState', '    let n = sqlx::query("x").fetch_all(&state.pool).await;')}`,
      expect: 1,
    },
    {
      name: '④ State 类型解析不出 → fail-closed 判 R2',
      text: handler('Unknown', '    let n = sqlx::query("x").fetch_all(&state.pool).await;'),
      expect: 1,
    },
    {
      name: '⑤ 有 // tenant-system: 登记 → 不判 R2',
      text: `pub struct DemoState {
    pub pool: PgPool,
}
${handler(
  'DemoState',
  '    // tenant-system: 后台任务按租户显式开事务\n    let n = sqlx::query("x").fetch_all(&state.pool).await;',
)}`,
      expect: 0,
    },
    {
      name: '⑥ 权限校验把裸池传进去 → 仍判 R2（不再豁免 check_permission/&state.pool）',
      text: `pub struct DemoState {
    pub pool: PgPool,
}
${handler(
  'DemoState',
  '    if let Err(e) = check_permission(&state.pool, &claims, &perm).await {\n        return e;\n    }',
)}`,
      expect: 1,
    },
    {
      name: '⑦ CRLF 文本：注释里的 state.pool 不计，真实代码仍计',
      // 仓库存在 CRLF 存储的 .rs；早期版本用 `//.*$` 剥注释，`\r` 导致整行未剥离，
      // 注释文案里出现 `state.pool.begin()` 就假红（2026-12-25 unified-core 命中）。
      text: `pub struct DemoState {
    pub pool: PgPool,
}
${handler(
  'DemoState',
  '    // 此前这里又 state.pool.begin() 开了第二条事务\n    let n = sqlx::query("x").fetch_all(&state.pool).await;',
)}`.replace(/\n/g, '\r\n'),
      expect: 1,
    },
    {
      name: '⑧ CRLF 文本：只有注释提到 state.pool → 不判 R2',
      text: `pub struct DemoState {
    pub pool: PgPool,
}
${handler('DemoState', '    // 此前这里又 state.pool.begin() 开了第二条事务')}`.replace(/\n/g, '\r\n'),
      expect: 0,
    },
  ];
  let failed = 0;
  for (const c of cases) {
    const r = scanText(rel, c.text);
    const got = r.r2.length;
    const ok = got === c.expect;
    if (!ok) failed++;
    console.log(`  ${ok ? 'OK' : 'FAIL'} ${c.name} → R2=${got}（期望 ${c.expect}）`);
  }
  if (failed) {
    console.error(`SELFTEST FAIL（${failed}/${cases.length}）`);
    process.exit(1);
  }
  console.log(`SELFTEST PASS（${cases.length} 态）`);
  process.exit(0);
}

if (args.has('--selftest')) selftest();

function gitList(filesArgs) {
  return execSync(`git ls-files ${filesArgs}`, { cwd: ROOT, encoding: 'utf8' })
    .split('\n')
    .map((s) => s.trim())
    .filter(Boolean);
}
function stagedFiles() {
  // merge commit 上「暂存区」含整批上游文件，会把上游代码当本次新增。
  // 口径交给 scripts/ci/diff-base.sh：有 MERGE_HEAD 时只取本分支自有改动。
  let cmd = 'git diff --cached --name-only --diff-filter=ACM';
  try {
    execSync('test -f "$(git rev-parse --git-dir)/MERGE_HEAD"', { cwd: ROOT, shell: '/bin/bash' });
    cmd = 'bash scripts/ci/diff-base.sh';
  } catch (e) {
    // 非 merge：维持原口径
  }
  return execSync(cmd, {
    cwd: ROOT,
    encoding: 'utf8',
  })
    .split('\n')
    .map((s) => s.trim())
    .filter(Boolean);
}

function loadBaseline() {
  if (!fs.existsSync(BASELINE_PATH)) return null;
  try {
    return JSON.parse(fs.readFileSync(BASELINE_PATH, 'utf8'));
  } catch (e) {
    console.error(`[tenant-context] 基线解析失败: ${e.message}`);
    process.exit(2);
  }
}

/** 去掉行尾注释，仅用于规则匹配（避免把说明文字当成违规）。 */
function stripLineComment(line) {
  // 不用 `$` 锚点：CRLF 文件的行尾残留 `\r`，而 `.` 不匹配 `\r`，
  // 带 `$` 的写法会整行匹配失败，注释内容被当成代码（2026-12-25 假红）。
  return line.replace(/(^|\s)\/\/.*/, '$1').replace(/\r$/, '');
}

function hasAnnotation(lines, idx) {
  if (ANNOTATION.test(lines[idx])) return true;
  return idx > 0 && ANNOTATION.test(lines[idx - 1]);
}

function hasEventHandlerAnnotation(lines, idx) {
  if (EVENT_HANDLER_ANNOTATION.test(lines[idx])) return true;
  return idx > 0 && EVENT_HANDLER_ANNOTATION.test(lines[idx - 1]);
}

/**
 * 解析一段源码里 `struct X { … }` 的 `pool` 字段类型（`Db` / `PgPool` / 其它）。
 * 只认本文件内定义的结构体；跨文件的那一层交给 `poolKindForStruct`。
 */
function collectStructPoolKinds(text) {
  const kinds = new Map();
  const re = /(?:pub\s+)?struct\s+([A-Za-z0-9_]+)\s*\{/g;
  let m;
  while ((m = re.exec(text)) !== null) {
    const name = m[1];
    const start = text.indexOf('{', m.index);
    let depth = 0;
    let end = -1;
    for (let i = start; i < text.length; i++) {
      if (text[i] === '{') depth++;
      else if (text[i] === '}') {
        depth--;
        if (depth === 0) {
          end = i;
          break;
        }
      }
    }
    if (end < 0) continue;
    const body = text.slice(start + 1, end);
    const fm = /(?:pub\s+)?pool\s*:\s*([A-Za-z0-9_:<> ]+)/.exec(body);
    if (fm) kinds.set(name, fm[1].trim());
    re.lastIndex = end + 1;
  }
  return kinds;
}

const serviceKindsCache = new Map();
/** 服务级 state 结构体（`svc/<svc>/src/shared*`）里的 pool 字段类型。 */
function serviceStructPoolKinds(svc) {
  if (serviceKindsCache.has(svc)) return serviceKindsCache.get(svc);
  const candidates = [
    `svc/${svc}/src/shared/mod.rs`,
    `svc/${svc}/src/shared.rs`,
    `svc/${svc}/src/app_state.rs`,
    `svc/${svc}/src/main.rs`,
  ];
  const kinds = new Map();
  for (const rel of candidates) {
    try {
      const text = fs.readFileSync(path.join(ROOT, rel), 'utf8');
      for (const [k, v] of collectStructPoolKinds(text)) {
        if (!kinds.has(k)) kinds.set(k, v);
      }
    } catch {
      /* 文件不存在：忽略 */
    }
  }
  serviceKindsCache.set(svc, kinds);
  return kinds;
}

function scanFile(rel) {
  let text;
  try {
    text = fs.readFileSync(path.join(ROOT, rel), 'utf8');
  } catch {
    return null;
  }
  return scanText(rel, text);
}

function scanText(rel, text) {
  // 按 `\r?\n` 切行：仓库里确有 CRLF 存储的 .rs（如 unified-core 的
  // user_permission.rs），只按 `\n` 切会让每行尾部带 `\r`，行尾锚点与
  // 「整行是否为空」这类判断全部失真。
  const lines = text.split(/\r?\n/);
  const localKinds = collectStructPoolKinds(text);
  // handler 级解析：`State(state): State<X>` 里 X 的 pool 字段若是 `Db`（受守卫的
  // 数据库句柄，pm/mobile/gis 的 AppState 就是这种形态），`state.pool` 本身就是 Db，
  // `.scope_with(txn)` 走的是 Db 既有 API，不存在「绕过 Db 直连池」。
  // 解析不出类型时 fail-closed：照旧计入 R2。
  const guardedDbPool = (stateTy) => {
    if (!stateTy) return false;
    const name = stateTy.split('::').pop();
    if (localKinds.has(name)) return localKinds.get(name) === 'Db';
    const svc = serviceOf(rel);
    if (svc === '(other)' || rel.startsWith('svc/selftest-')) return false;
    const svcKinds = serviceStructPoolKinds(svc);
    return svcKinds.has(name) && svcKinds.get(name) === 'Db';
  };
  let stateTy = null;
  // 文件内置了会 set_config('app.tenant_id') 的事务 helper 时，`begin(&state.pool, &scope)`
  // 这类调用已经把租户写进事务级 GUC，属已作用域化，不计 R2（2026-12-03）。
  const hasScopedTxHelper = /set_config\(\s*'app\.tenant_id'/.test(text);
  const isScopedTxCall = (idx) => {
    if (!hasScopedTxHelper) return false;
    const snippet = lines.slice(Math.max(0, idx - 4), Math.min(lines.length, idx + 5)).join('\n');
    return /\bbegin\s*\(/.test(snippet) && /&\s*scope\b/.test(snippet);
  };
  const isEventHandler = /^svc\/[^/]+\/src\/.*\/?event_handlers\//.test(rel);
  const isModule = /^svc\/[^/]+\/src\/modules\//.test(rel);
  const r1 = [];
  const r2 = [];
  const r3 = [];
  const r4 = [];
  const scopedHits = [];
  for (let i = 0; i < lines.length; i++) {
    const raw = lines[i];
    const code = stripLineComment(raw);
    // 换到新函数就重置 State 类型，避免跨 handler 串类型。
    if (/^\s*(?:pub\s+)?(?:async\s+)?fn\s/.test(raw)) stateTy = null;
    const sm = /State\(\w+\)\s*:\s*State<\s*([A-Za-z0-9_:]+)\s*>/.exec(code);
    if (sm) stateTy = sm[1];
    if (isEventHandler && /\.scope(?:_read)?_system\s*\(/.test(code) && !hasAnnotation(lines, i)) {
      r1.push({ line: i + 1, text: raw.trim() });
    }
    if (isModule && /\bstate\s*\.\s*pool\b/.test(code) && !hasAnnotation(lines, i)) {
      const key = `${rel}:${i + 1}`;
      if (SCOPED_CONSTRUCTION_WHITELIST.includes(key) && isScopedConstruction(lines, i)) {
        scopedHits.push(key);
      } else if (!isScopedTxCall(i) && !guardedDbPool(stateTy)) {
        r2.push({ line: i + 1, text: raw.trim() });
      }
    }
    if (
      isEventHandler &&
      /\blet\s+_\s*=\s*self\b/.test(code) &&
      !hasEventHandlerAnnotation(lines, i)
    ) {
      r3.push({ line: i + 1, text: raw.trim() });
    }
    if (
      isEventHandler &&
      /\.subscribe_master_data(?:_employee|_organization)?\s*\(/.test(code) &&
      !hasEventHandlerAnnotation(lines, i)
    ) {
      r3.push({ line: i + 1, text: raw.trim() });
    }
    if (isEventHandler && /&self\.db\b/.test(code) && !hasEventHandlerAnnotation(lines, i)) {
      r4.push({ line: i + 1, text: raw.trim() });
    }
  }
  return { rel, r1, r2, r3, r4, scopedHits };
}

function serviceOf(rel) {
  const m = rel.match(/^svc\/([^/]+)\//);
  return m ? m[1] : '(other)';
}

function main() {
  const baseline = loadBaseline();

  let rels;
  try {
    const candidates = changedOnly
      ? stagedFiles().filter((f) => f.endsWith('.rs'))
      : gitList('svc').filter((f) => f.endsWith('.rs'));
    rels = candidates.filter(
      (f) => /^svc\/[^/]+\/src\/.*\/?event_handlers\//.test(f) || /^svc\/[^/]+\/src\/modules\//.test(f),
    );
  } catch (e) {
    console.error(`[tenant-context] 文件枚举失败: ${e.message}`);
    process.exit(2);
  }

  const results = [];
  for (const rel of rels) {
    const r = scanFile(rel);
    if (r) results.push(r);
  }

  const current = { r1: {}, r2: {}, r3: {}, r4: {} };
  const total = { r1: 0, r2: 0, r3: 0, r4: 0 };

  // 上限断言：5 处白名单必须逐一命中（形态/行号漂移即红），且命中数不得超出白名单。
  const scopedHits = results.flatMap((r) => r.scopedHits || []);
  // changed-only 只扫描暂存文件：仅校验本次扫描覆盖到的白名单条目，
  // 否则部分提交时未暂存文件的白名单条目会被误判为"行号漂移"。
  // 全量模式 scanned 覆盖全部 svc，5 条仍须逐一命中（语义不变）。
  const scanned = new Set(results.map((r) => r.rel));
  const staleWhitelist = SCOPED_CONSTRUCTION_WHITELIST.filter(
    (k) => !scopedHits.includes(k) && (!changedOnly || scanned.has(k.split(':')[0])),
  );
  if (staleWhitelist.length) {
    console.error('[tenant-context] 作用域构造白名单失效（行号漂移或形态变更）:');
    for (const k of staleWhitelist) console.error(`  - ${k}`);
    process.exit(1);
  }
  if (scopedHits.length > SCOPED_CONSTRUCTION_WHITELIST.length) {
    console.error(
      `[tenant-context] 作用域构造命中数 ${scopedHits.length} 超过上限 ${SCOPED_CONSTRUCTION_WHITELIST.length}`,
    );
    process.exit(1);
  }

  for (const r of results) {
    for (const rule of ['r1', 'r2', 'r3', 'r4']) {
      if (r[rule].length) {
        current[rule][r.rel] = r[rule].length;
        total[rule] += r[rule].length;
      }
    }
  }

  // 全量扫描时才更新基线；--changed-only 只比对。
  if (updateBaseline) {
    if (changedOnly) {
      console.error('[tenant-context] --update-baseline 必须全量运行（不能与 --changed-only 同用）');
      process.exit(2);
    }
    const payload = {
      _comment:
        '存量基线（按文件计数）。只允许下降；新增违规必须改代码或加 // tenant-system: 说明。',
      generated_at: new Date().toISOString(),
      rules: {
        r1: 'event_handlers 内使用 scope_system / scope_read_system（无登记注释）',
        r2: 'modules 内直接使用 state.pool（无登记注释）',
        r3: 'event_handlers 内 let _ = self 吞错或使用旧 subscribe_master_data（无登记注释）',
        r4: 'event_handlers 内直接引用 &self.db 裸池（无登记注释）',
      },
      r1: current.r1,
      r2: current.r2,
      r3: current.r3,
      r4: current.r4,
    };
    fs.writeFileSync(BASELINE_PATH, JSON.stringify(payload, null, 2) + '\n');
    console.log(
      `[tenant-context] 基线已更新: R1 ${total.r1} 处 / R2 ${total.r2} 处 / R3 ${total.r3} 处 / R4 ${total.r4} 处（${BASELINE_PATH}）`,
    );
    return;
  }

  const baseTotals = {
    r1: baseline ? Object.values(baseline.r1 || {}).reduce((a, b) => a + b, 0) : 0,
    r2: baseline ? Object.values(baseline.r2 || {}).reduce((a, b) => a + b, 0) : 0,
    r3: baseline ? Object.values(baseline.r3 || {}).reduce((a, b) => a + b, 0) : 0,
    r4: baseline ? Object.values(baseline.r4 || {}).reduce((a, b) => a + b, 0) : 0,
  };
  const baseFiles = {
    r1: baseline ? Object.keys(baseline.r1 || {}).length : 0,
    r2: baseline ? Object.keys(baseline.r2 || {}).length : 0,
    r3: baseline ? Object.keys(baseline.r3 || {}).length : 0,
    r4: baseline ? Object.keys(baseline.r4 || {}).length : 0,
  };

  const newViolations = [];
  for (const rule of ['r1', 'r2', 'r3', 'r4']) {
    for (const [rel, count] of Object.entries(current[rule])) {
      const base = baseline?.[rule]?.[rel] ?? 0;
      if (count > base) {
        newViolations.push({ rule, rel, base, count, delta: count - base });
      }
    }
  }

  // 按服务汇总存量，便于分批。
  const byService = {};
  for (const rule of ['r1', 'r2', 'r3', 'r4']) {
    for (const [rel, count] of Object.entries(current[rule])) {
      const svc = serviceOf(rel);
      byService[svc] = byService[svc] || { r1: 0, r2: 0, r3: 0, r4: 0 };
      byService[svc][rule] += count;
    }
  }

  if (asJson) {
    console.log(
      JSON.stringify(
        {
          scanned_files: results.length,
          changed_only: changedOnly,
          baseline: { files: baseFiles, sites: baseTotals },
          current: { ...total, by_service: byService },
          new_violations: newViolations,
        },
        null,
        2,
      ),
    );
    process.exit(newViolations.length ? 1 : 0);
  }

  console.log(
    `[tenant-context] 扫描 ${results.length} 个文件${changedOnly ? '（仅暂存）' : ''}；` +
      `存量基线 R1 ${baseTotals.r1} 处/${baseFiles.r1} 文件，R2 ${baseTotals.r2} 处/${baseFiles.r2} 文件，R3 ${baseTotals.r3} 处/${baseFiles.r3} 文件，R4 ${baseTotals.r4} 处/${baseFiles.r4} 文件`,
  );
  console.log(
    `[tenant-context] 本次 R1 ${total.r1} 处，R2 ${total.r2} 处，R3 ${total.r3} 处，R4 ${total.r4} 处`,
  );

  if (!baseline && (total.r1 || total.r2 || total.r3 || total.r4)) {
    console.error(
      '[tenant-context] 基线缺失。请先全量运行 --update-baseline 冻结存量，再启用门禁。',
    );
    process.exit(1);
  }

  if (newViolations.length === 0) {
    console.log('[tenant-context] PASS：无新增违规');
    return;
  }

  console.error(`[tenant-context] FAIL：新增违规 ${newViolations.length} 个文件`);
  for (const v of newViolations) {
    const label =
      v.rule === 'r1'
        ? 'R1 事件消费使用了系统通道'
        : v.rule === 'r2'
          ? 'R2 模块绕过 Db 作用域直连池'
          : v.rule === 'r3'
            ? 'R3 事件处理器吞错或使用旧 MDM 订阅'
            : 'R4 事件处理器直接引用裸池';
    console.error(`  - [${v.rule}] ${v.rel}: ${v.base} → ${v.count}（+${v.delta}）${label}`);
    const r = results.find((x) => x.rel === v.rel);
    const sites =
      v.rule === 'r1' ? r?.r1 : v.rule === 'r2' ? r?.r2 : v.rule === 'r3' ? r?.r3 : r?.r4;
    for (const site of sites || []) {
      console.error(`      L${site.line}: ${site.text}`);
    }
  }
  console.error(
    '  修法：改用 Db::scope_read/scope（请求路径）或补齐租户绑定；系统通道加 `// tenant-system: <原因>`；' +
      '事件处理器纯观测/广播豁免加 `// event-handler-observability: <原因>` 或 `// event-handler-best-effort: <原因>`。',
  );
  process.exit(1);
}

main();
