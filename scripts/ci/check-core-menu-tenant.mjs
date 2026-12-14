#!/usr/bin/env node
/**
 * [Gate CMT] core_menus / core_menu_groups 全局租户键门禁
 *
 * 背景（2026-12-08）：
 *   菜单是「全局基线」：生产 public.core_menus 里 497 行全局菜单、core_menu_groups
 *   130 个组，tenant_id 全部为 NULL；只有 2 行历史零 UUID 残留。
 *   但 20261208400000_menu_backfill_orphan_fe.sql（#827）用
 *   '00000000-0000-0000-0000-000000000001' 当租户键去 JOIN core_menu_groups，
 *   命中 0 行 —— 迁移 success、账本有记录，但一条菜单都没写进去，
 *   orphan_FE 依旧存在、前端入口 404。同类形态在 20261101120000_menu_backfill_orphan_fe.sql
 *   已经出现过一次（CRM/finance/hrm 那批），属复发而非偶发。
 *
 * 判据：
 *   迁移文件里任何一条「引用 core_menus / core_menu_groups 的 SQL 语句」同时出现
 *   零 UUID 租户字面量 → 视为「把零 UUID 当作全局菜单租户」，FAIL（无 WARN 降级）。
 *
 * 两个合法出口：
 *   1) 文件内任意位置加豁免标记（理由 ≥10 字）：
 *        -- core-menu-tenant-allow: 该批为默认租户（非全局）演示菜单，租户行与组行同为该 UUID
 *   2) 已进基线 scripts/ci/core-menu-global-tenant-baseline.json（按文件 sha256 冻结）：
 *      历史已应用迁移不得再改，存量按基线放过；**文件内容一变就不再命中基线**（只减不增）。
 *
 * 用法：
 *   node scripts/ci/check-core-menu-tenant.mjs --gate             # 门禁（默认）
 *   node scripts/ci/check-core-menu-tenant.mjs --write-baseline   # 重写基线（需人工复核 diff）
 *   node scripts/ci/check-core-menu-tenant.mjs --list             # 只列命中，不改任何东西
 *   node scripts/ci/check-core-menu-tenant.mjs --selftest         # 门禁自证（双向探针）
 *   node scripts/ci/check-core-menu-tenant.mjs --root <dir>       # 指定仓库根（自证/演练用）
 *
 * 退出码：0 通过 / 1 命中未登记 / 2 参数或环境错误
 */
import { createHash } from "node:crypto";
import { mkdtempSync, readFileSync, readdirSync, rmSync, statSync, writeFileSync, mkdirSync } from "node:fs";
import { join, relative, dirname } from "node:path";
import { tmpdir } from "node:os";
import { fileURLToPath } from "node:url";

const SELF_PATH = fileURLToPath(import.meta.url);
const REPO_ROOT = dirname(dirname(dirname(SELF_PATH)));
const MIGRATION_DIR = "database/migrations";
const BASELINE_REL = "scripts/ci/core-menu-global-tenant-baseline.json";
const ZERO_TENANT = "00000000-0000-0000-0000-000000000001";
const ALLOW_RE = /--\s*core-menu-tenant-allow:\s*(.*)$/i;
const MIN_ALLOW_REASON = 10;

function sha256(text) {
  return createHash("sha256").update(text, "utf8").digest("hex");
}

/**
 * 把注释（-- 行注释、/* *\/ 块注释）替换为等长空白，保留偏移与换行，
 * 避免「注释里提到零 UUID」造成误报；字符串字面量保持原样（分号边界要靠它）。
 */
function maskComments(sql) {
  let out = "";
  let i = 0;
  const n = sql.length;
  while (i < n) {
    const ch = sql[i];
    if (ch === "-" && sql[i + 1] === "-") {
      const nl = sql.indexOf("\n", i);
      const end = nl === -1 ? n : nl;
      out += " ".repeat(end - i);
      i = end;
      continue;
    }
    if (ch === "/" && sql[i + 1] === "*") {
      const endIdx = sql.indexOf("*/", i + 2);
      const end = endIdx === -1 ? n : endIdx + 2;
      out += sql.slice(i, end).replace(/[^\n]/g, " ");
      i = end;
      continue;
    }
    if (ch === "'" || ch === '"') {
      const quote = ch;
      out += ch;
      i += 1;
      while (i < n) {
        out += sql[i];
        if (sql[i] === quote) {
          if (sql[i + 1] === quote) {
            out += sql[i + 1];
            i += 2;
            continue;
          }
          i += 1;
          break;
        }
        i += 1;
      }
      continue;
    }
    out += ch;
    i += 1;
  }
  return out;
}

/**
 * 把 SQL 切成语句片段并保留偏移，用于「同一语句内共现」判定。
 * 识别行注释、单/双引号、$tag$ 块，避免把注释或字符串里的分号当语句边界。
 */
function splitStatements(sql) {
  const out = [];
  let start = 0;
  let i = 0;
  const n = sql.length;
  while (i < n) {
    const ch = sql[i];
    if (ch === "-" && sql[i + 1] === "-") {
      const nl = sql.indexOf("\n", i);
      i = nl === -1 ? n : nl + 1;
      continue;
    }
    if (ch === "'" || ch === '"') {
      const quote = ch;
      i += 1;
      while (i < n) {
        if (sql[i] === quote) {
          if (sql[i + 1] === quote) {
            i += 2;
            continue;
          }
          i += 1;
          break;
        }
        i += 1;
      }
      continue;
    }
    if (ch === "$") {
      const m = /^\$[A-Za-z0-9_]*\$/.exec(sql.slice(i));
      if (m) {
        const tag = m[0];
        const end = sql.indexOf(tag, i + tag.length);
        i = end === -1 ? n : end + tag.length;
        continue;
      }
    }
    if (ch === ";") {
      out.push({ start, end: i, text: sql.slice(start, i) });
      start = i + 1;
    }
    i += 1;
  }
  out.push({ start, end: n, text: sql.slice(start, n) });
  return out;
}

function lineOf(sql, offset) {
  let line = 1;
  for (let i = 0; i < offset && i < sql.length; i += 1) {
    if (sql[i] === "\n") line += 1;
  }
  return line;
}

/** 返回 [{line, snippet}]：同一语句内 core_menu 与零 UUID 共现的位置 */
function findViolations(sql) {
  const hits = [];
  const masked = maskComments(sql);
  for (const stmt of splitStatements(masked)) {
    if (!/core_menu/i.test(stmt.text)) continue;
    if (!stmt.text.includes(ZERO_TENANT)) continue;
    const idx = stmt.text.indexOf(ZERO_TENANT);
    const abs = stmt.start + idx;
    const snippet = stmt.text
      .slice(Math.max(0, idx - 40), Math.min(stmt.text.length, idx + ZERO_TENANT.length + 20))
      .replace(/\s+/g, " ")
      .trim();
    hits.push({ line: lineOf(sql, abs), snippet });
  }
  return hits;
}

function listMigrations(root) {
  const dir = join(root, MIGRATION_DIR);
  const names = readdirSync(dir).filter((f) => f.endsWith(".sql") && statSync(join(dir, f)).isFile());
  return names.sort();
}

function loadBaseline(root) {
  const p = join(root, BASELINE_REL);
  try {
    const raw = JSON.parse(readFileSync(p, "utf8"));
    return raw && typeof raw.files === "object" ? raw.files : {};
  } catch {
    return {};
  }
}

/** 评估整个仓库，返回 {checked, offenders, baselined, allowed} */
function evaluate(root) {
  const baseline = loadBaseline(root);
  const files = listMigrations(root);
  const offenders = [];
  const baselined = [];
  const allowed = [];
  for (const name of files) {
    const rel = `${MIGRATION_DIR}/${name}`;
    const sql = readFileSync(join(root, rel), "utf8");
    const hits = findViolations(sql);
    if (hits.length === 0) continue;
    const allowLine = sql.split(/\r?\n/).find((l) => ALLOW_RE.test(l));
    if (allowLine) {
      const reason = (ALLOW_RE.exec(allowLine)?.[1] || "").trim();
      if (reason.length >= MIN_ALLOW_REASON) {
        allowed.push({ file: rel, reason, hits });
        continue;
      }
      offenders.push({
        file: rel,
        hits,
        why: `豁免标记理由太短（${reason.length} < ${MIN_ALLOW_REASON} 字），等于没有说明`,
      });
      continue;
    }
    if (baseline[rel] && baseline[rel] === sha256(sql)) {
      baselined.push({ file: rel, hits });
      continue;
    }
    offenders.push({
      file: rel,
      hits,
      why: baseline[rel]
        ? "文件内容已变化（基线按 sha256 冻结，改动即失效）"
        : "未进基线（新增迁移）",
    });
  }
  return { checked: files.length, offenders, baselined, allowed };
}

function writeBaseline(root) {
  const files = listMigrations(root);
  const entries = {};
  for (const name of files) {
    const rel = `${MIGRATION_DIR}/${name}`;
    const sql = readFileSync(join(root, rel), "utf8");
    if (findViolations(sql).length === 0) continue;
    if (sql.split(/\r?\n/).some((l) => ALLOW_RE.test(l))) continue;
    entries[rel] = sha256(sql);
  }
  const payload = {
    version: 1,
    note:
      "core_menus/core_menu_groups 全局租户键门禁用例基线：历史已应用迁移按 sha256 冻结，" +
      "只减不增；新增或改动迁移命中即由 scripts/ci/check-core-menu-tenant.mjs --gate 拦截。",
    generated_at: new Date().toISOString().slice(0, 10),
    files: entries,
  };
  mkdirSync(dirname(join(root, BASELINE_REL)), { recursive: true });
  writeFileSync(join(root, BASELINE_REL), JSON.stringify(payload, null, 2) + "\n", "utf8");
  return Object.keys(entries).length;
}

function printList(result, stream) {
  for (const o of result.offenders) {
    for (const h of o.hits) {
      stream(`  ❌ ${o.file}:${h.line} ${o.why} | ${h.snippet}`);
    }
  }
  for (const b of result.baselined) {
    for (const h of b.hits) stream(`  ·  ${b.file}:${h.line} （基线内，放过）`);
  }
  for (const a of result.allowed) {
    stream(`  ✔  ${a.file} （允许：${a.reason}）`);
  }
}

function runGate(root) {
  const result = evaluate(root);
  printList(result, (s) => console.error(s));
  console.log(
    `[Gate CMT] 扫描 ${result.checked} 个迁移；命中 ${result.offenders.length + result.baselined.length + result.allowed.length} 个文件` +
      `（未登记 ${result.offenders.length} / 基线 ${result.baselined.length} / 允许 ${result.allowed.length}）`,
  );
  if (result.offenders.length > 0) {
    console.log("[Gate CMT] FAIL：全局菜单租户键必须为 NULL，不得用零 UUID 冒充全局");
    console.log(
      "[Gate CMT] 处置：INSERT/JOIN core_menus|core_menu_groups 一律用 `tenant_id IS NULL`（幂等用 NOT EXISTS）；" +
        "确属按租户种菜单时，在该迁移文件内加 `-- core-menu-tenant-allow: <≥10 字理由>`",
    );
    return 1;
  }
  console.log("[Gate CMT] PASS：未发现「零 UUID 冒充全局菜单租户」的新迁移");
  return 0;
}

function runSelftest() {
  const base = mkdtempSync(join(tmpdir(), "gate-cmt-"));
  let failures = 0;
  const probe = (label, expectFail, fn) => {
    const root = join(base, label.replace(/[^a-z0-9-]/gi, "_"));
    mkdirSync(join(root, MIGRATION_DIR), { recursive: true });
    fn(root);
    const rc = runGate(root);
    const ok = expectFail ? rc === 1 : rc === 0;
    console.log(`  selftest probe ${label}: rc=${rc} 期望=${expectFail ? "FAIL" : "PASS"} → ${ok ? "OK" : "BROKEN"}`);
    if (!ok) failures += 1;
  };
  try {
    probe("新迁移用零UUID当全局租户", true, (root) => {
      writeFileSync(
        join(root, `${MIGRATION_DIR}/20261208410000_demo.sql`),
        `INSERT INTO core_menus (tenant_id, code) SELECT '${ZERO_TENANT}', 'x';\n`,
      );
    });
    probe("存量命中后写入基线", false, (root) => {
      writeFileSync(
        join(root, `${MIGRATION_DIR}/20261208410000_demo.sql`),
        `INSERT INTO core_menus (tenant_id, code) SELECT '${ZERO_TENANT}', 'x';\n`,
      );
      writeBaseline(root);
    });
    probe("带允许标记", false, (root) => {
      writeFileSync(
        join(root, `${MIGRATION_DIR}/20261208410000_demo.sql`),
        `-- core-menu-tenant-allow: 默认租户演示菜单，组与菜单同为该 UUID\n` +
          `INSERT INTO core_menus (tenant_id, code) SELECT '${ZERO_TENANT}', 'x';\n`,
      );
    });
    probe("注释里的分号不应制造假语句", false, (root) => {
      writeFileSync(
        join(root, `${MIGRATION_DIR}/20261208410000_demo.sql`),
        `-- 说明；零 UUID ${ZERO_TENANT} 只是历史注释，不含 core_menu\nSELECT 1;\n`,
      );
    });
    probe("基线文件被改动后失效", true, (root) => {
      const f = `${MIGRATION_DIR}/20261208410000_demo.sql`;
      writeFileSync(join(root, f), `INSERT INTO core_menus (tenant_id, code) SELECT '${ZERO_TENANT}', 'x';\n`);
      writeBaseline(root);
      writeFileSync(
        join(root, f),
        `INSERT INTO core_menus (tenant_id, code) SELECT '${ZERO_TENANT}', 'x';\n-- 后续改了一行\n`,
      );
    });
  } finally {
    rmSync(base, { recursive: true, force: true });
  }
  if (failures > 0) {
    console.log(`[Gate CMT] selftest FAIL：${failures} 条探针未按预期判红/放行`);
    return 1;
  }
  console.log("[Gate CMT] selftest PASS：5 条探针（双向：新迁移判红、基线/允许放行、改动失效、注释不误报）");
  return 0;
}

function main(argv) {
  let mode = "gate";
  let root = REPO_ROOT;
  for (let i = 0; i < argv.length; i += 1) {
    const a = argv[i];
    if (a === "--gate") mode = "gate";
    else if (a === "--write-baseline") mode = "baseline";
    else if (a === "--list") mode = "list";
    else if (a === "--selftest") mode = "selftest";
    else if (a === "--root") {
      root = argv[i + 1];
      i += 1;
      if (!root) {
        console.error("[Gate CMT] --root 缺少目录");
        return 2;
      }
    } else if (a === "-h" || a === "--help") {
      console.log("用法：node scripts/ci/check-core-menu-tenant.mjs [--gate|--write-baseline|--list|--selftest] [--root <dir>]");
      return 0;
    } else {
      console.error(`[Gate CMT] 未知参数：${a}`);
      return 2;
    }
  }
  if (mode === "selftest") return runSelftest();
  if (mode === "baseline") {
    const count = writeBaseline(root);
    console.log(`[Gate CMT] 基线已写入 ${BASELINE_REL}（${count} 个文件，按 sha256 冻结）`);
    return 0;
  }
  if (mode === "list") {
    const result = evaluate(root);
    printList(result, (s) => console.log(s));
    console.log(
      `[Gate CMT] 命中文件 ${result.offenders.length + result.baselined.length + result.allowed.length} 个` +
        `（未登记 ${result.offenders.length} / 基线 ${result.baselined.length} / 允许 ${result.allowed.length}）`,
    );
    return 0;
  }
  return runGate(root);
}

process.exitCode = main(process.argv.slice(2));
