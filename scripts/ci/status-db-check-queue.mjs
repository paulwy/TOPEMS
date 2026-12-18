#!/usr/bin/env node
/**
 * W5-B B21：把“Rust 状态值不在 DB CHECK/ENUM”归因为可执行队列。
 *
 * 输入：
 *   docs/database/status-code-inventory.json（B2/B18 盘点）
 *   docs/database/finance-status-check-candidates-2026-11-21.sql（B19 候选 DDL）
 * 输出：
 *   docs/database/status-db-check-queue-2026-11-21.json
 *
 * 2026-11-24 口径修正：此前 uncovered 是拿“参考库基线 catalog（35 条）”当全集，
 * 把“基线快照未收录”误算成“没有约束”（129 个枚举在本地其实已有 CONVALIDATED 的 CHECK）。
 * 现在叠加映射台账里已核验的 `db_constraint` 字段，输出：
 *   db_covered_enums  台账里有已核验约束的枚举（不是缺口）
 *   real_gap_enums    既不在基线、台账也没有已核验约束的持久化枚举（真缺口）
 *
 * 分桶（启发式，供排期，不是最终结论）：
 *   finance_candidate_ready  finance 值已在候选 DDL 的某列集合内，等窗口
 *   api_projection            GraphQL/API 投影类型（*Gql、graphql_*.rs），不对应表列
 *   persisted_unmapped        所在文件出现 sqlx/query 迹象，需映射到具体表列
 *   internal_state            其余（域值对象/计算中间态/UI 状态），暂不加 CHECK
 *
 * 用法：node scripts/ci/status-db-check-queue.mjs [--check]
 */
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const TAG = "[status-queue]";
const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "../..");
const INV = path.join(ROOT, "docs/database/status-code-inventory.json");
const SQL = path.join(ROOT, "docs/database/finance-status-check-candidates-2026-11-21.sql");
const OUT = path.join(ROOT, "docs/database/status-db-check-queue-2026-11-21.json");
const MAPPINGS = path.join(ROOT, "docs/database/status-db-check-mappings.json");

function parseCandidateColumns() {
  if (!fs.existsSync(SQL)) return [];
  const src = fs.readFileSync(SQL, "utf8");
  const blocks = src.split(/ALTER TABLE\s+/).slice(1);
  const cols = [];
  for (const block of blocks) {
    const head = /^(\S+)\s+ADD CONSTRAINT\s+(\w+)\s+CHECK/.exec(block);
    if (!head) continue;
    const body = block.slice(0, block.indexOf("NOT VALID"));
    const values = [...body.matchAll(/'([^']+)'/g)].map((x) => x[1]);
    if (values.length > 0) {
      cols.push({ table: head[1], constraint: head[2], values });
    }
  }
  return cols;
}

function main() {
  const check = process.argv.includes("--check");
  const inv = JSON.parse(fs.readFileSync(INV, "utf8"));
  const gaps = new Set(inv.not_in_db_check.rust_values);
  const cols = parseCandidateColumns();
  const candidateValues = new Map();
  for (const c of cols) {
    for (const v of c.values) {
      if (!candidateValues.has(v)) candidateValues.set(v, []);
      candidateValues.get(v).push(`${c.table}.${c.constraint}`);
    }
  }

  const resolvedMap = new Map();
  const dbCoveredMap = new Map();
  if (fs.existsSync(MAPPINGS)) {
    const { mappings = [] } = JSON.parse(fs.readFileSync(MAPPINGS, "utf8"));
    for (const m of mappings) {
      resolvedMap.set(`${m.file}#${m.enum}`, m);
      if (m.db_constraint) {
        const k = `${m.file}#${m.enum}`;
        if (!dbCoveredMap.has(k)) dbCoveredMap.set(k, new Set());
        dbCoveredMap.get(k).add(m.db_constraint);
      }
    }
  }

  // 盘点清单是生成物，仓库重构（模块下线/文件改名）后它会指向不存在的路径。
  // 这种情况要指向修复动作，而不是抛 ENOENT 堆栈——否则门禁红了也看不出该干什么。
  const missing = inv.enums.map((e) => e.file).filter((f) => !fs.existsSync(path.join(ROOT, f)));
  if (missing.length > 0) {
    const uniq = [...new Set(missing)];
    console.error(`[status-queue] FAIL: 盘点清单引用了 ${uniq.length} 个已不存在的文件：`);
    for (const f of uniq.slice(0, 5)) console.error(`  - ${f}`);
    if (uniq.length > 5) console.error(`  …… 另有 ${uniq.length - 5} 个`);
    console.error("[status-queue] 修复：node scripts/ci/dump-status-code-inventory.mjs 后复核并提交");
    process.exit(1);
  }

  // 值级归因：每个值只落一个桶，优先级 候选 > 显式非持久化 > 投影 > 持久化 > 内部
  const enumSignals = inv.enums.map((e) => {
    const fileSrc = fs.readFileSync(path.join(ROOT, e.file), "utf8");
    return {
      e,
      isGql: /Gql$/.test(e.name) || /graphql/i.test(e.file),
      persisted: /sqlx|query!|query_as/i.test(fileSrc),
      nonPersisted: resolvedMap.get(`${e.file}#${e.name}`)?.persisted === false,
    };
  });
  const valueBucket = new Map();
  for (const { e, isGql, persisted, nonPersisted } of enumSignals) {
    for (const v of e.normalized) {
      if (!gaps.has(v)) continue;
      if (nonPersisted) {
        valueBucket.set(v, "internal_state");
        continue;
      }
      const current = valueBucket.get(v);
      if (current === "finance_candidate_ready") continue;
      const next = candidateValues.has(v)
        ? "finance_candidate_ready"
        : isGql
          ? "api_projection"
          : persisted
            ? "persisted_unmapped"
            : "internal_state";
      if (!current || next !== "internal_state") valueBucket.set(v, next);
    }
  }

  const rows = [];
  for (const { e } of enumSignals) {
    const values = e.normalized.filter((v) => gaps.has(v));
    if (values.length === 0) continue;
    const byBucket = {};
    for (const v of values) (byBucket[valueBucket.get(v)] = byBucket[valueBucket.get(v)] || []).push(v);
    rows.push({
      module: e.module,
      file: e.file,
      enum: e.name,
      values_by_bucket: byBucket,
      candidate_targets: [...new Set(values.flatMap((v) => candidateValues.get(v) ?? []))],
      ...(resolvedMap.has(`${e.file}#${e.name}`) ? { resolved: resolvedMap.get(`${e.file}#${e.name}`) } : {}),
      db_covered: dbCoveredMap.has(`${e.file}#${e.name}`),
      db_constraints: [...(dbCoveredMap.get(`${e.file}#${e.name}`) ?? [])],
    });
  }
  const buckets = {};
  for (const [v, k] of valueBucket) {
    buckets[k] = buckets[k] || { enums: 0, values: 0 };
    buckets[k].values += 1;
  }
  for (const r of rows) for (const k of Object.keys(r.values_by_bucket)) buckets[k].enums += 1;

  // 真缺口 = 文件确实落库（persisted_unmapped）且台账没有已核验约束，且台账未标注 persisted:false。
  // finance_candidate_ready 只是“值名与候选 DDL 撞名”，跨模块撞名极多（如 paused/verified），不计入真缺口。
  const realGapRows = rows.filter(
    (r) =>
      !r.db_covered &&
      r.values_by_bucket.persisted_unmapped &&
      r.resolved?.persisted !== false,
  );

  const out = {
    version: 2,
    source:
      "docs/database/status-code-inventory.json + finance-status-check-candidates-2026-11-21.sql + status-db-check-mappings.json(db_constraint)",
    note: "bucket 为启发式归因，落 CHECK 前仍需逐列确认表列与业务语义；分桶统计按枚举计，值存在跨枚举复用。db_covered 表示台账已核验该枚举至少一个持久化列有 CONVALIDATED 约束（不是缺口）；real_gap 才是待办",
    stats: {
      uncovered_enums: rows.length,
      uncovered_values: gaps.size,
      finance_candidate_constraints: cols.length,
      resolved_enums: rows.filter((r) => r.resolved).length,
      db_covered_enums: rows.filter((r) => r.db_covered).length,
      real_gap_enums: realGapRows.length,
      ...Object.fromEntries(Object.entries(buckets).map(([k, v]) => [`${k}_enums`, v.enums])),
      ...Object.fromEntries(Object.entries(buckets).map(([k, v]) => [`${k}_values`, v.values])),
    },
    rows,
  };
  const body = `${JSON.stringify(out, null, 2)}\n`;
  if (check) {
    if (!fs.existsSync(OUT) || fs.readFileSync(OUT, "utf8") !== body) {
      console.error(`${TAG} FAIL: 队列与盘点/候选不一致，重跑后复核并提交`);
      process.exit(1);
    }
    console.log(`${TAG} PASS: ${rows.length} 个枚举 / ${gaps.size} 个值，分桶与 db_covered 一致`);
    return;
  }
  fs.writeFileSync(OUT, body);
  console.log(
    `${TAG} WROTE: ${rows.length} 枚举 / ${gaps.size} 值 -> ` +
      `db_covered ${rows.filter((r) => r.db_covered).length} / real_gap ${realGapRows.length} / ` +
      Object.entries(buckets).map(([k, v]) => `${k} ${v.values}`).join(" / "),
  );
}

main();
