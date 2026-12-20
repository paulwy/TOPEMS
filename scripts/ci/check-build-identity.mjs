#!/usr/bin/env node
// =============================================================================
// check-build-identity.mjs — 构建身份链路的静态一致性门禁
// =============================================================================
// 背景（2026-12-19）：`/api/info` 之前只报服务名与 API 版本，生产跑的是哪个提交
// 无从判断，「新版有没有上线」只能靠业务数字反推。现在身份由
// `lib/shared-core/build.rs` 编译期注入，`install-release.sh` 拿它和包内 VERSION 对账。
// 这条链路横跨 Rust、两个 Dockerfile、三个发布脚本，任何一环漏了都会**静默**退化成
// 「生产不报身份」——那种状态和「老二进制」在外观上完全一样，事后极难分辨。
// 所以用门禁把它钉住，四段逐段验：
//
//   1. 注入端：build.rs 里 `cargo:rustc-env=TOPEMS_BUILD_*` 必须覆盖 api_version.rs
//      里所有 `env!("TOPEMS_BUILD_*")` 读取点（少一个就编译失败或读到空串）；
//   2. 不写假值：注入端不许出现 unknown 之类占位字面量；
//   3. 构建入口：所有会编 Rust 的 Dockerfile 必须声明 ARG GIT_SHA 并转成
//      TOPEMS_BUILD_SHA；CI 的 docker build 必须传这个 build-arg；air 的
//      fastlane-release.sh 必须在 cargo build 前注入 TOPEMS_BUILD_SHA（否则在
//      detached worktree 里编出来的包不带身份，自证永远只能是 absent）；
//   4. 消费端：install-release.sh 必须真的读构建号并对账（函数与账本字段都在）。
//
// 用法：
//   node scripts/ci/check-build-identity.mjs            # 判红/放行
//   node scripts/ci/check-build-identity.mjs --selftest # 双向自证（判绿也要能判红）
// =============================================================================

import { readFileSync, readdirSync, existsSync } from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const HERE = path.dirname(fileURLToPath(import.meta.url));
const ROOT = path.resolve(HERE, '..', '..');

const EMIT_RE = /cargo:rustc-env=(TOPEMS_BUILD_[A-Z_]+)/g;
const READ_RE = /env!\("(TOPEMS_BUILD_[A-Z_]+)"\)/g;
const FAKE_RE = /TOPEMS_BUILD_[A-Z_]+\s*=\s*(?:unknown|<unknown>|n\/a|N\/A)/;

/** 收集所有匹配（Set 去重） */
function collect(text, re) {
  const out = new Set();
  if (!text) return out;
  for (const m of text.matchAll(re)) out.add(m[1]);
  return out;
}

/**
 * 对一份「虚拟仓库」（相对路径 → 内容）做全链路检查。
 * 真实运行与 --selftest 都走这里，保证自证验的是同一套判据。
 */
function analyze(files) {
  const problems = [];

  // ---- 1/2 注入端 ----
  const buildRs = files['lib/shared-core/build.rs'] || '';
  const apiVersion = files['lib/shared-core/src/api_version.rs'] || '';
  if (!buildRs.trim()) {
    problems.push('lib/shared-core/build.rs 不存在或为空：构建身份没有注入点');
  }
  if (!apiVersion.trim()) {
    problems.push('lib/shared-core/src/api_version.rs 不存在或为空：构建身份没有消费点');
  }
  const emitted = collect(buildRs, EMIT_RE);
  const read = collect(apiVersion, READ_RE);
  for (const key of read) {
    if (!emitted.has(key)) {
      problems.push(`api_version.rs 读了 ${key}，但 build.rs 没有 crate:rustc-env 注入它`);
    }
  }
  if (read.size === 0) {
    problems.push('api_version.rs 里读不到任何 TOPEMS_BUILD_* —— 构建身份链路被拆掉了？');
  }
  if (FAKE_RE.test(buildRs)) {
    problems.push('build.rs 出现 unknown/占位字面量：身份允许缺席，不允许写假值');
  }
  if (/TOPEMS_BUILD_SHA/.test(buildRs) && !/is_sha|is_ascii_hexdigit/.test(buildRs)) {
    problems.push('build.rs 未校验提交号形态（缺 is_sha/十六进制判定）');
  }

  // ---- 3 构建入口：Dockerfile ----
  const dockerfiles = Object.keys(files).filter(
    (p) => p.startsWith('deploy/docker/') && /cargo build/.test(files[p] || ''),
  );
  if (dockerfiles.length === 0) {
    problems.push('deploy/docker/ 下找不到任何 cargo build 的 Dockerfile —— 判据失效，先修门禁');
  }
  for (const df of dockerfiles) {
    const text = files[df] || '';
    if (!/^ARG\s+GIT_SHA/m.test(text)) {
      problems.push(`${df} 缺 ARG GIT_SHA：镜像里没有 .git，不传就编不出身份`);
    }
    if (!/TOPEMS_BUILD_SHA=/.test(text)) {
      problems.push(`${df} 没有把 GIT_SHA 转成 TOPEMS_BUILD_SHA`);
    }
  }

  // ---- 3 构建入口：CI docker build ----
  const workflow = files['.github/workflows/docker-build.yml'] || '';
  if (!workflow.trim()) {
    problems.push('.github/workflows/docker-build.yml 缺失或为空');
  } else if (!/GIT_SHA=\$\{\{\s*github\.sha\s*\}\}/.test(workflow)) {
    problems.push('docker-build.yml 没有把 github.sha 作为 GIT_SHA 传给 docker build');
  }

  // ---- 3 构建入口：air 侧 fastlane ----
  const fastlane = files['scripts/release/fastlane-release.sh'] || '';
  if (!fastlane.trim()) {
    problems.push('scripts/release/fastlane-release.sh 缺失或为空');
  } else if (!/TOPEMS_BUILD_SHA="\$MAIN_SHA"/.test(fastlane)) {
    problems.push(
      'fastlane-release.sh 的 cargo build 前没有注入 TOPEMS_BUILD_SHA="$MAIN_SHA"（detached worktree 里编出的包将不带身份）',
    );
  }

  // ---- 4 消费端：install-release ----
  const installer = files['scripts/release/install-release.sh'] || '';
  if (!installer.trim()) {
    problems.push('scripts/release/install-release.sh 缺失或为空');
  } else {
    for (const [re, why] of [
      [/runtime_build\s*\(\)/, '缺 runtime_build()：安装后没有读取进程自报的构建号'],
      [/verified=/, '账本/留痕里没有 verified 字段：对不对得上账无法事后追'],
      [/reported_sha/, '账本里没有 reported_sha：生产实际在跑的提交没有留痕'],
    ]) {
      if (!re.test(installer)) problems.push(`install-release.sh ${why}`);
    }
  }

  return problems;
}

/** 读真实仓库里参与判定的文件 */
function loadRepo() {
  const files = {};
  const list = [
    'lib/shared-core/build.rs',
    'lib/shared-core/src/api_version.rs',
    '.github/workflows/docker-build.yml',
    'scripts/release/fastlane-release.sh',
    'scripts/release/install-release.sh',
  ];
  const dockerDir = path.join(ROOT, 'deploy', 'docker');
  if (existsSync(dockerDir)) {
    for (const name of readdirSync(dockerDir)) {
      if (name.startsWith('Dockerfile')) list.push(`deploy/docker/${name}`);
    }
  }
  for (const rel of list) {
    const abs = path.join(ROOT, rel);
    if (existsSync(abs)) files[rel] = readFileSync(abs, 'utf8');
  }
  return files;
}

// ============================ 自证 ============================
// 判绿只是必要条件：必须在「故意改坏」的样本上也能判红，否则门禁等于没有。
function selftest(baselineFiles) {
  const cases = [];
  const clone = () => structuredClone(baselineFiles);

  // 基线必须绿
  cases.push({ name: '基线（真实仓库内容）', expect: [], files: clone() });

  // 反证 A：注入端少一个变量（读取点没人喂）
  {
    const f = clone();
    const before = f['lib/shared-core/build.rs'];
    f['lib/shared-core/build.rs'] = before.replace(
      /^.*cargo:rustc-env=TOPEMS_BUILD_SHORT_SHA.*$/m,
      '',
    );
    if (f['lib/shared-core/build.rs'] === before) {
      console.error('[selftest] 反证 A 的样本没改成功（正则没命中）——自证本身失效，先修门禁');
      process.exit(1);
    }
    cases.push({
      name: '反证 A：build.rs 漏注入 TOPEMS_BUILD_SHORT_SHA',
      expect: ['TOPEMS_BUILD_SHORT_SHA'],
      files: f,
    });
  }

  // 反证 B：注入端写 unknown 占位
  {
    const f = clone();
    f['lib/shared-core/build.rs'] = `${f['lib/shared-core/build.rs']}\nconst FALLBACK: &str = "TOPEMS_BUILD_SHA=unknown";\n`;
    cases.push({ name: '反证 B：build.rs 写 unknown 占位', expect: ['占位'], files: f });
  }

  // 反证 C：Dockerfile 少了 GIT_SHA（镜像构建永远编不出身份）
  {
    const f = clone();
    const key = Object.keys(f).find((p) => p.startsWith('deploy/docker/') && /cargo build/.test(f[p]));
    if (key) f[key] = f[key].replace(/^ARG\s+GIT_SHA.*$/m, '');
    cases.push({ name: '反证 C：Dockerfile 删掉 ARG GIT_SHA', expect: ['ARG GIT_SHA'], files: f });
  }

  // 反证 D：fastlane 不再注入提交号
  {
    const f = clone();
    f['scripts/release/fastlane-release.sh'] = f['scripts/release/fastlane-release.sh'].replace(
      /TOPEMS_BUILD_SHA="\$MAIN_SHA"/,
      '',
    );
    cases.push({ name: '反证 D：fastlane 不再注入 TOPEMS_BUILD_SHA', expect: ['fastlane-release.sh'], files: f });
  }

  let bad = 0;
  for (const c of cases) {
    const got = analyze(c.files);
    const hit = c.expect.length === 0 ? got.length === 0 : c.expect.every((k) => got.some((g) => g.includes(k)));
    const mark = hit ? 'OK  ' : 'FAIL';
    if (!hit) bad += 1;
    console.log(`[selftest] ${mark} ${c.name} → ${got.length} 条问题`);
    if (!hit) for (const g of got) console.log(`           · ${g}`);
  }
  if (bad > 0) {
    console.error(`\n[selftest] 自证失败：${bad}/${cases.length} 条反证未按预期判红/判绿`);
    process.exit(1);
  }
  console.log(`\n[selftest] 自证通过：${cases.length} 条样本（1 绿 + ${cases.length - 1} 条反证）双向符合预期`);
  process.exit(0);
}

// ============================ 主流程 ============================
const files = loadRepo();

if (process.argv.includes('--selftest')) {
  selftest(files);
}

const problems = analyze(files);
if (problems.length > 0) {
  console.error(`[build-identity] 判红：${problems.length} 条`);
  for (const p of problems) console.error(`  · ${p}`);
  console.error('\n这条链路断了不会让编译失败，只会让生产静默不报构建号 —— 必须修，不许绕。');
  process.exit(1);
}
const emitted = collect(files['lib/shared-core/build.rs'] || '', EMIT_RE);
const read = collect(files['lib/shared-core/src/api_version.rs'] || '', READ_RE);
console.log(
  `[build-identity] 放行：注入 ${emitted.size} 个变量 / 读取 ${read.size} 个 / Dockerfile 与发布脚本入口齐全`,
);
