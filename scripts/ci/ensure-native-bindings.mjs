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
// 用法：`node scripts/ci/ensure-native-bindings.mjs`（在仓库根目录执行）
//       `node scripts/ci/ensure-native-bindings.mjs --selftest`（gate-selftest 自证，不碰真 node_modules）
// 退出码：0 = 绑定齐全（或已自愈）/ 1 = 自愈后仍缺 / 2 = 自证失败。

import { execFileSync } from 'node:child_process'
import { existsSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { createRequire } from 'node:module'
import { hostname, tmpdir } from 'node:os'
import { join, resolve } from 'node:path'

const VIRTUAL_DIR = 'node_modules/.pnpm'
const ROOT = process.env.NATIVE_BINDINGS_ROOT ? resolve(process.env.NATIVE_BINDINGS_ROOT) : process.cwd()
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

function nodeTooOld(version = process.versions.node) {
  return version.startsWith('20.')
    ? cmpVersion(version, '20.19.0') < 0
    : cmpVersion(version, BINDING_MIN_NODE) < 0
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

/** 纯函数：给定平台 / 架构 / 是否有 glibc 运行时，算出绑定后缀 */
function platformSuffixFor(platform, arch, glibcRuntime) {
  if (platform === 'linux') return `linux-${arch}-${glibcRuntime ? 'gnu' : 'musl'}`
  if (platform === 'darwin') return `darwin-${arch}`
  if (platform === 'win32') return `win32-${arch}-msvc`
  return `${platform}-${arch}`
}

/** 当前平台该有的绑定后缀，例如 linux-x64-gnu / darwin-arm64 */
function platformSuffix() {
  return platformSuffixFor(process.platform, process.arch, libcSuffix())
}

/** 把可选依赖名过滤成本平台该装的那几个 */
function expectedBindings(optional = {}, suffix = platformSuffix()) {
  return Object.keys(optional).filter((name) => name.endsWith(`-${suffix}`))
}

function findRolldownCopies(root = ROOT) {
  const dir = join(root, VIRTUAL_DIR)
  if (!existsSync(dir)) return []
  return readdirSync(dir)
    .filter((entry) => entry.startsWith('rolldown@'))
    .map((entry) => join(dir, entry, 'node_modules', 'rolldown'))
    .filter((pkgDir) => existsSync(join(pkgDir, 'package.json')))
}

/** @returns {string[]} 解析不到的包名 */
function missingBindings(root = ROOT) {
  const missing = []
  for (const pkgDir of findRolldownCopies(root)) {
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
        missing.push(`${name}（${pkgDir.replace(`${root}/`, '')}）`)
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

// ---------------------------------------------------------------- 自证

function selftest() {
  const bad = []
  const eq = (name, got, want) => {
    if (JSON.stringify(got) !== JSON.stringify(want)) {
      bad.push(`${name}：得到 ${JSON.stringify(got)}，应为 ${JSON.stringify(want)}`)
    }
  }

  // 1) 后缀：三个平台各自的形态（含 linux glibc / musl 的差异）
  eq('linux+x64+glibc', platformSuffixFor('linux', 'x64', true), 'linux-x64-gnu')
  eq('linux+arm64+musl', platformSuffixFor('linux', 'arm64', false), 'linux-arm64-musl')
  eq('darwin+arm64', platformSuffixFor('darwin', 'arm64', false), 'darwin-arm64')
  eq('win32+x64', platformSuffixFor('win32', 'x64', false), 'win32-x64-msvc')

  // 2) 过滤：只留本平台的绑定，别的平台一个都不能进候选
  const optional = {
    '@rolldown/binding-linux-x64-gnu': '1.1.5',
    '@rolldown/binding-darwin-arm64': '1.1.5',
    '@rolldown/binding-win32-x64-msvc': '1.1.5',
    '@rolldown/binding-linux-x64-musl': '1.1.5',
  }
  eq('expectedBindings(linux-x64-gnu)', expectedBindings(optional, 'linux-x64-gnu'), [
    '@rolldown/binding-linux-x64-gnu',
  ])
  eq('expectedBindings(linux-x64-musl)', expectedBindings(optional, 'linux-x64-musl'), [
    '@rolldown/binding-linux-x64-musl',
  ])
  eq('expectedBindings(darwin-arm64)', expectedBindings(optional, 'darwin-arm64'), [
    '@rolldown/binding-darwin-arm64',
  ])

  // 3) engines 边界：20 系看 20.19，22 系看 22.12
  eq('22.11.0 太旧', nodeTooOld('22.11.0'), true)
  eq('22.12.0 达标', nodeTooOld('22.12.0'), false)
  eq('22.23.5 达标', nodeTooOld('22.23.5'), false)
  eq('20.11.1 太旧', nodeTooOld('20.11.1'), true)
  eq('20.19.0 达标', nodeTooOld('20.19.0'), false)

  // 4) 真读文件系统：临时仓库里造一个 rolldown，缺绑定要报缺，补桩后要归零
  const fake = mkdtempSync(join(tmpdir(), 'nb-selftest-'))
  try {
    const pkgDir = join(fake, VIRTUAL_DIR, 'rolldown@1.1.5', 'node_modules', 'rolldown')
    mkdirSync(pkgDir, { recursive: true })
    writeFileSync(
      join(pkgDir, 'package.json'),
      JSON.stringify({ name: 'rolldown', version: '1.1.5', optionalDependencies: optional }),
    )
    const want = expectedBindings(optional, platformSuffix())
    const missingBefore = missingBindings(fake)
    if (want.length === 0) {
      // 当前平台不在 rolldown 的发布矩阵里（例如 linux-riscv64）：不该误报
      eq('未知平台不误报', missingBefore.length, 0)
    } else {
      eq('缺绑定时报出的条数', missingBefore.length, want.length)
      // 补桩：按 pnpm 的实际布局，绑定链在 rolldown 的兄弟 node_modules 下
      const shortName = want[0].split('/')[1]
      const stub = join(fake, VIRTUAL_DIR, 'rolldown@1.1.5', 'node_modules', '@rolldown', shortName)
      mkdirSync(stub, { recursive: true })
      writeFileSync(join(stub, 'package.json'), JSON.stringify({ name: want[0], version: '1.1.5', main: 'index.js' }))
      writeFileSync(join(stub, 'index.js'), 'module.exports = {}\n')
      eq('补桩后应齐全', missingBindings(fake), [])
    }

    // 5) 空仓库：没有 node_modules 也算齐全（非前端路径不该红）
    const empty = mkdtempSync(join(tmpdir(), 'nb-empty-'))
    eq('无 node_modules 不误报', missingBindings(empty).length, 0)
    rmSync(empty, { recursive: true, force: true })
  } finally {
    rmSync(fake, { recursive: true, force: true })
  }

  if (bad.length > 0) {
    console.error('[native-bindings] SELFTEST FAIL')
    for (const b of bad) console.error(`  - ${b}`)
    return 2
  }
  console.log(
    '[native-bindings] SELFTEST PASS：平台后缀（linux glibc/musl、darwin、win32）/ 可选依赖过滤 / ' +
      'engines 边界（20.19 与 22.12）/ 真读文件系统（缺→补→齐全）/ 无 node_modules 不误报',
  )
  return 0
}

if (process.argv.includes('--selftest')) process.exit(selftest())

// ---------------------------------------------------------------- 主流程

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