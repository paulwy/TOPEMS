#!/usr/bin/env node
/**
 * RLS 策略期望快照生成器（独立入口）
 *
 * 设计：docs/audit/2026-11/remaining-work-schedule-2026-11-19.md §6.3
 *
 * ⚠ 只随迁移一起更新：本脚本从「迁移链终态」的隔离演练库生成快照，
 *   用于把迁移里的策略变更同步为版本化契约。不得为了让门禁变绿而直接刷新快照；
 *   任何快照 diff 必须能与同批迁移的语义逐条对应。
 *
 * 推荐流程（不触碰生产、不需要手工保活临时库）：
 *   MIGRATION_DRILL_WRITE_POLICY_SNAPSHOT=1 bash scripts/dev/run-migration-drill.sh anchor
 *   git diff database/rls_policy_expected.json   # 逐条核对后与迁移一起提交
 *
 * 也可对任意「已应用迁移链」的非特权库手动生成：
 *   RLS_POLICY_DB_URL='postgresql://topems_drift@127.0.0.1:5432/topems_prod' \
 *     PGPASSFILE="$HOME/.pgpass" node scripts/ci/gen-rls-policy-snapshot.mjs --write
 */
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import {
  TAG,
  SNAPSHOT_PATH,
  resolveDbUrl,
  dbLabel,
  assertNonPrivileged,
  fetchPolicySnapshot,
  snapshotCounts,
  readSnapshot,
  writeSnapshot,
  connectivityFailureReason,
} from "./lib/rls-policy-snapshot.mjs";

/**
 * 空快照判据：0 张受管表时拒绝生成。
 * 抽成纯函数是为了自证——这条判据一旦失效，任何连错库（连到空库、连错实例）
 * 都会写出一份「0 表」快照，随后门禁把「库策略全没了」当成一致而放行。
 */
function refuseEmpty(counts) {
  return counts.tables === 0;
}

function parseArgs(argv) {
  const out = { dsn: null, out: SNAPSHOT_PATH, write: false, selftest: false };
  for (let i = 0; i < argv.length; i += 1) {
    const arg = argv[i];
    if (arg === "--dsn") out.dsn = argv[++i];
    else if (arg === "--out") out.out = argv[++i];
    else if (arg === "--write") out.write = true;
    else if (arg === "--selftest") out.selftest = true;
    else if (arg === "--help" || arg === "-h") {
      console.log(
        "用法: node scripts/ci/gen-rls-policy-snapshot.mjs [--dsn <url>] [--out <file>] [--write] [--selftest]",
      );
      process.exit(0);
    } else {
      console.error(`${TAG} FAILED 未知参数：${arg}`);
      process.exit(2);
    }
  }
  return out;
}

/**
 * 判据自证（--selftest，离线、不连库）。
 *
 * 本脚本的两条失效路径都是静默的：
 *   ① 空判据失效 → 连错库时写出「0 表」快照，门禁把「策略全没了」当一致放行；
 *   ② 落盘契约失效 → 写出的 JSON 门禁读不回（结构/结尾换行/非确定性顺序），
 *      表现为「刷新后门禁仍红」或以整份 diff 覆盖 git 历史。
 */
function runSelftest() {
  const results = [];
  const ok = (name, cond, detail) => results.push({ name, ok: !!cond, detail: detail == null ? "" : String(detail) });

  ok("空快照（0 表）必须拒绝", refuseEmpty({ tables: 0, policies: 0 }) === true);
  ok("仅 1 表 0 策略不拒绝", refuseEmpty({ tables: 1, policies: 0 }) === false);

  const dir = fs.mkdtempSync(path.join(os.tmpdir(), "rls-gen-selftest-"));
  const file = path.join(dir, "snap.json");
  const snap = {
    version: 1,
    generated_from: "migration-chain",
    tables: [
      {
        schema: "public",
        table: "a",
        rls_enabled: true,
        force_rls: true,
        policies: [
          { name: "p1", cmd: "SELECT", permissive: true, roles: ["public"], using: "(x = 1)", with_check: "" },
        ],
      },
    ],
  };
  writeSnapshot(file, snap);
  const back = readSnapshot(file);
  ok("落盘后可被门禁读回（结构一致）", JSON.stringify(back) === JSON.stringify(snap));

  const text = fs.readFileSync(file, "utf8");
  ok("落盘以单个换行结尾（git diff 干净）", text.endsWith("}\n") && !text.endsWith("\n\n"));

  const first = fs.readFileSync(file);
  writeSnapshot(file, snap);
  ok("同一快照重复写字节一致（确定性）", Buffer.compare(first, fs.readFileSync(file)) === 0);

  ok("计数与落盘表数一致", snapshotCounts(back).tables === 1 && snapshotCounts(back).policies === 1);
  fs.rmSync(dir, { recursive: true, force: true });

  const failed = results.filter((r) => !r.ok);
  for (const r of results) {
    console.log(`  ${r.ok ? "ok  " : "FAIL"} ${r.name}${r.ok || !r.detail ? "" : `  ${r.detail}`}`);
  }
  console.log(`${TAG} gen selftest 判据自证：${results.length} 项，失败 ${failed.length} 项`);
  if (failed.length > 0) {
    console.error(`${TAG} gen selftest FAILED（${failed.length} 项）`);
    process.exit(1);
  }
  console.log(`${TAG} gen selftest PASS（${results.length} 项；空判据 + 落盘往返 + 确定性已覆盖）`);
}

function main() {
  const args = parseArgs(process.argv.slice(2));
  if (args.selftest) {
    runSelftest();
    return;
  }
  const { url, source } = resolveDbUrl(args.dsn);
  if (!url) {
    console.error(`${TAG} FAILED 未解析到目标库；请设置 RLS_POLICY_DB_URL 或传 --dsn`);
    process.exit(1);
  }
  const label = dbLabel(url);

  let identity;
  try {
    identity = assertNonPrivileged(url, label);
  } catch (err) {
    console.error(err.message);
    process.exit(1);
  }

  let snapshot;
  try {
    snapshot = fetchPolicySnapshot(url);
  } catch (err) {
    console.error(`${TAG} FAILED 读取目标库策略失败`);
    console.error(`  目标库：${label}`);
    console.error(`  连接来源：${source}`);
    console.error(`  原因：${connectivityFailureReason(err)}`);
    process.exit(1);
  }

  const counts = snapshotCounts(snapshot);
  if (refuseEmpty(counts)) {
    console.error(`${TAG} FAILED 目标库没有任何受管 RLS 表/策略，拒绝生成空快照`);
    process.exit(1);
  }

  if (args.write) {
    writeSnapshot(args.out, snapshot);
    console.log(
      `${TAG} 已写入 ${args.out}：表 ${counts.tables} / 策略 ${counts.policies}（` +
        `${label}，current_user=${identity.user}）`,
    );
    console.log(`${TAG} 提醒：只随迁移一起提交；不得为过门禁直接刷新快照。`);
  } else {
    process.stdout.write(`${JSON.stringify(snapshot, null, 2)}\n`);
  }
}

main();
