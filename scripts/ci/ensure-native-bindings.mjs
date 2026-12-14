#!/usr/bin/env node
// 装完依赖后立刻自证：vite 8 用的 rolldown 把平台原生绑定放在 optionalDependencies。
//
// 为什么需要（2026-12-14 WS03 实测）：`pnpm install --frozen-lockfile` 打印 `Done in 7.9s`，
// 紧接着 vitest 启动就 `Cannot find native binding`（`@rolldown/binding-linux-x64-gnu` 没链上）。
// 成因是 `node_modules` 里 `.modules.yaml` 记着「已装」、而虚拟 store 那条是残的，
// 安装于是变成 no-op，每次 job 都红在这个点上，且报错只说「npm 有 optional 依赖的 bug」，
// 完全指不到宿主。这里把这段做成可自证、可自愈的一步：
//   1. 找到 node_modules/.pnpm 下所有 rolldown 副本，按当前平台算出该有的绑定包名；
//   2. 逐个 `require.resolve`，全能解析就 0 退出；
//   3. 有缺的：跑一次 `pnpm install --frozen-lockfile --force` 强制重链，再验一次；
//   4. 还缺就带上主机名/平台/缺失包名退出 1，让人一眼看出是哪台机器坏了。
//
// 用法：`node scripts/ci/ensure-native-bindings.mjs`（在仓库根目录执行）。
// 退出码：0 = 绑定齐全（或已自愈）/ 1 = 自愈后仍缺。

import { execFileSync } from 'node:child_process'
import { existsSync, readdirSync, readFileSync } from 'node:fs'
import { createRequire } from 'node:module'
import { hostname } from 'node:os'
import { join, resolve } from 'node:path'

const VIRTUAL_DIR = 'node_modules/.pnpm'
const ROOT = process.cwd()
// @rolldown/binding-* 的 engines 是 `^20.19.0 || >=22.12.0`；宿主 node 低于它时，
// pnpm 会**按 engines 静默跳过**这些 optionalDependencies（2026-12-14 WS03 实测：
// node v22.11.0 上一个绑定都不装，升到 v22.23.5 后同一份 lockfile 立刻装上）。
const BINDING_MIN_NODE = '22.12.0'

function cmpVersion(a, b) {
  const pa = a.split('.').map(Number)
  const pb = b.split('.').map(Number)
  for (let i = 0; i < 3; i += 1) {
    const d = (pa[i] || 0) - (pb[i] || 0)
    if (d !== 0) return d
  }
  return 0
}

function nodeTooOld() {
  const v = process.versions.node
  return v.startsWith('20.')
    ? cmpVersion(v, '20.19.0') < 0
    : cmpVersion(v, BINDING_MIN_NODE) < 0
}

function libcSuffix() {
  if (process.platform !== 'linux') return ''
  try {
    // glibc 运行时会出现在 report 里；musl（alpine）没有这一项
    const report = process.report?.getReport()
    return report?.header?.glibcVersionRuntime ? 'gnu' : 'musl'
  } catch {
    return 'gnu'
  }
}

/** 当前平台该有的绑定后缀，例如 linux-x64-gnu / darwin-arm64 */
function platformSuffix() {
  const { platform, arch } = process
  if (platform === 'linux') return `linux-${arch}-${libcSuffix()}`
  if (platform === 'darwin') return `darwin-${arch}`
  if (platform === 'win32') return `win32-${arch}-msvc`
  return `${platform}-${arch}`
}

/** 把可选依赖名过滤成本平台该装的那几个 */
function expectedBindings(optional = {}) {
  const suffix = platformSuffix()
  return Object.keys(optional).filter((name) => name.endsWith(`-${suffix}`))
}

function findRolldownCopies() {
  const dir = join(ROOT, VIRTUAL_DIR)
  if (!existsSync(dir)) return []
  return readdirSync(dir)
    .filter((entry) => entry.startsWith('rolldown@'))
    .map((entry) => join(dir, entry, 'node_modules', 'rolldown'))
    .filter((pkgDir) => existsSync(join(pkgDir, 'package.json')))
}

/** @returns {string[]} 解析不到的包名 */
function missingBindings() {
  const missing = []
  for (const pkgDir of findRolldownCopies()) {
    let manifest
    try {
      manifest = JSON.parse(readFileSync(join(pkgDir, 'package.json'), 'utf8'))
    } catch {
      continue
    }
    const want = expectedBindings(manifest.optionalDependencies)
    if (want.length === 0) continue
    const req = createRequire(join(pkgDir, 'package.json'))
    for (const name of want) {
      try {
        req.resolve(name)
      } catch {
        missing.push(`${name}（${pkgDir.replace(`${ROOT}/`, '')}）`)
      }
    }
  }
  return missing
}

function heal() {
  console.log('[native-bindings] 缺平台绑定，强制重链一次：pnpm install --frozen-lockfile --force')
  try {
    execFileSync('pnpm', ['install', '--frozen-lockfile', '--force'], {
      cwd: ROOT,
      stdio: 'inherit',
    })
  } catch {
    // 让后续校验统一报错，这里不单独处理
  }
}

const before = missingBindings()
if (before.length === 0) {
  console.log(`[native-bindings] ✓ 平台绑定齐全（${platformSuffix()}）`)
  process.exit(0)
}

console.log(`[native-bindings] ✗ 解析不到 ${before.length} 个绑定（node ${process.versions.node}）：`)
for (const item of before) console.log(`  - ${item}`)
if (nodeTooOld()) {
  console.log(`[native-bindings] ! 宿主 node 低于 ${BINDING_MIN_NODE}：pnpm 会按 engines 静默跳过 rolldown 原生绑定。`)
  console.log('  根治：把宿主 node 升级到 >= 22.12（CI 口径 22.23.5）；--force 重链只是绕过。')
}
heal()

const after = missingBindings()
if (after.length === 0) {
  console.log('[native-bindings] ✓ 强制重链后已恢复')
  process.exit(0)
}

console.error('[native-bindings] ✗ 重链后仍缺，需在宿主上清 node_modules 重装')
console.error(`  host=${hostname()} node=${process.versions.node} platform=${process.platform} arch=${process.arch} suffix=${platformSuffix()}`)
for (const item of after) console.error(`  - ${item}`)
console.error(`  处置：rm -rf node_modules && pnpm install --frozen-lockfile（在 ${resolve(ROOT)} 执行）`)
process.exit(1)