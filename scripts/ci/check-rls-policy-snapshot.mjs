#!/usr/bin/env node
/**
 * RLS 策略期望快照门禁（[Gate RLS-SNAP]）
 *
 * 设计：docs/audit/2026-11/remaining-work-schedule-2026-11-19.md §6.3
 *
 * 判定：快照 database/rls_policy_expected.json 的每个表/策略/表达式/RLS 标志
 *       必须与目标库实测完全一致；多表、少表、多策略、少策略、表达式变化、
 *       ENABLE/FORCE 变化一律 FAILED（无 WARN 降级、无 superuser/BYPASSRLS 豁免）。
 *
 * 用法：
 *   RLS_POLICY_DB_URL='postgresql://topems_drift@127.0.0.1:5432/topems_prod' \
 *     PGPASSFILE="$HOME/.pgpass" node scripts/ci/check-rls-policy-snapshot.mjs
 *   node scripts/ci/check-rls-policy-snapshot.mjs --dsn 'postgresql://...' --snapshot path/to/snapshot.json
 *
 * 连接解析顺序：--dsn > RLS_POLICY_DB_URL > MIGRATION_DRIFT_DB_URL > DATABASE_URL > .env MIGRATE_URL。
 * 无口令时回落 socket（peer 认证），但门禁仍拒绝 superuser/BYPASSRLS。
 */
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import {
  TAG,
  SNAPSHOT_PATH,
  sanitizeUrl,
  resolveDbUrl,
  dbLabel,
  assertNonPrivileged,
  fetchPolicySnapshot,
  compareSnapshots,
  snapshotCounts,
  readSnapshot,
  connectivityFailureReason,
} from "./lib/rls-policy-snapshot.mjs";

function parseArgs(argv) {
  const out = { dsn: null, snapshot: SNAPSHOT_PATH, selftest: false };
  for (let i = 0; i < argv.length; i += 1) {
    const arg = argv[i];
    if (arg === "--dsn") out.dsn = argv[++i];
    else if (arg === "--snapshot") out.snapshot = argv[++i];
    else if (arg === "--selftest") out.selftest = true;
    else if (arg === "--help" || arg === "-h") {
      console.log(
        "用法: node scripts/ci/check-rls-policy-snapshot.mjs [--dsn <url>] [--snapshot <file>] [--selftest]",
      );
      process.exit(0);
    } else {
      console.error(`${TAG} FAILED 未知参数：${arg}`);
      process.exit(2);
    }
  }
  return out;
}

function fail(lines) {
  for (const line of lines) console.error(line);
  process.exit(1);
}

/**
 * 判据自证（--selftest，离线、不连库）。
 *
 * 为什么需要：本门禁的全部风险都在「一条都不缺地放行」——比对漏一个字段，
 * 策略被放宽也 PASS；多出来那一半没实现，新建表加策略也 PASS。而这些失效
 * 在真实库上表现为 CLEAN。所以夹具必须是双向的：放行支 + 判红支 + 对称性。
 *
 * 不在自证范围（需真实库）：psql 取数、assertNonPrivileged 的身份判定、
 * 跨 PG 版本的表达式文本一致性。这三项只能由 CI 的 migration-test 实例覆盖。
 */
function runSelftest() {
  const results = [];
  const ok = (name, cond, detail) => results.push({ name, ok: !!cond, detail: detail == null ? "" : String(detail) });
  const base = () => ({
    version: 1,
    generated_from: "migration-chain",
    tables: [
      {
        schema: "public",
        table: "a",
        rls_enabled: true,
        force_rls: true,
        policies: [
          {
            name: "p1",
            cmd: "SELECT",
            permissive: true,
            roles: ["public"],
            using: "(x = 1)",
            with_check: "",
          },
        ],
      },
    ],
  });
  const fields = (e, a) => compareSnapshots(e, a).map((p) => `${p.table}::${p.field}`);

  // ── 放行支：同源必须 0 项
  ok("同源快照 → 0 项（放行支）", compareSnapshots(base(), base()).length === 0);

  // ── 多/少表（双向）
  {
    const f = fields(base(), { version: 1, tables: [] });
    ok("快照有/实测无 → 1 项 table", f.length === 1 && f[0] === "public.a::table", f.join(","));
  }
  {
    const p = compareSnapshots({ version: 1, tables: [] }, base());
    ok("快照无/实测有 → 判「多出 RLS 表/策略」", p.length === 1 && p[0].actual === "多出 RLS 表/策略", JSON.stringify(p));
  }

  // ── RLS 两个开关
  {
    const a = base();
    a.tables[0].rls_enabled = false;
    const f = fields(base(), a);
    ok("ENABLE 翻转 → relrowsecurity", f.length === 1 && f[0] === "public.a::relrowsecurity", f.join(","));
  }
  {
    const a = base();
    a.tables[0].force_rls = false;
    const f = fields(base(), a);
    ok(
      "FORCE 翻转 → relforcerowsecurity",
      f.length === 1 && f[0] === "public.a::relforcerowsecurity",
      f.join(","),
    );
  }

  // ── 策略增删（双向）
  {
    const a = base();
    a.tables[0].policies = [];
    const f = fields(base(), a);
    ok("少策略 → policy:p1", f.length === 1 && f[0] === "public.a::policy:p1", f.join(","));
  }
  {
    const a = base();
    a.tables[0].policies.push({ ...base().tables[0].policies[0], name: "p2" });
    const p = compareSnapshots(base(), a);
    ok("多策略 → 判「多出策略」", p.length === 1 && p[0].actual === "多出策略", JSON.stringify(p));
  }

  // ── 策略五个字段逐字比对：漏判任一字段，策略被放宽都能过门禁
  const fieldCase = (label, mutate, expectField) => {
    const a = base();
    mutate(a.tables[0].policies[0]);
    const f = fields(base(), a);
    ok(`${label} → ${expectField}`, f.length === 1 && f[0] === `public.a::${expectField}`, f.join(","));
  };
  fieldCase("using 表达式变", (p) => { p.using = "(x = 2)"; }, "policy:p1.using");
  fieldCase("with_check 变", (p) => { p.with_check = "(x = 2)"; }, "policy:p1.with_check");
  fieldCase("roles 换成员", (p) => { p.roles = ["authenticated"]; }, "policy:p1.roles");
  fieldCase("roles 加成员", (p) => { p.roles = ["public", "authenticated"]; }, "policy:p1.roles");
  fieldCase("cmd 变", (p) => { p.cmd = "ALL"; }, "policy:p1.cmd");
  fieldCase("permissive 变", (p) => { p.permissive = false; }, "policy:p1.permissive");

  // ── 定位精度：单项改动只准出 1 项（判红一片会掩盖真因）
  {
    const a = base();
    a.tables[0].policies[0].using = "(x = 2)";
    ok("单项改动不扩散（问题数恰 1）", compareSnapshots(base(), a).length === 1);
  }

  // ── 对称性：交换两侧问题数必须一致（单向实现会漏「多出来」那一半）
  {
    const a = base();
    a.tables[0].policies[0].roles = ["authenticated"];
    ok(
      "比对对称（交换两侧问题数一致）",
      compareSnapshots(base(), a).length === compareSnapshots(a, base()).length,
    );
  }

  // ── 计数口径
  {
    const empty = snapshotCounts({ version: 1, tables: [] });
    ok("计数：空快照 0/0", empty.tables === 0 && empty.policies === 0);
    const a = base();
    a.tables[0].policies.push({ ...a.tables[0].policies[0], name: "p2" });
    const c = snapshotCounts(a);
    ok("计数：策略跨表累加", c.tables === 1 && c.policies === 2, JSON.stringify(c));
  }

  // ── 快照解析：坏结构必须抛错，不能被当成空快照放行
  {
    const dir = fs.mkdtempSync(path.join(os.tmpdir(), "rls-snap-selftest-"));
    const write = (name, body) => {
      const file = path.join(dir, name);
      fs.writeFileSync(file, body, "utf8");
      return file;
    };
    const threw = (file) => {
      try {
        readSnapshot(file);
        return false;
      } catch {
        return true;
      }
    };
    ok("解析：坏 JSON 抛错", threw(write("bad.json", "{")));
    ok("解析：version≠1 抛错", threw(write("v2.json", JSON.stringify({ version: 2, tables: [] }))));
    ok("解析：tables 非数组抛错", threw(write("obj.json", JSON.stringify({ version: 1, tables: {} }))));
    ok("解析：合法快照放行", readSnapshot(write("good.json", JSON.stringify(base()))).tables.length === 1);
    fs.rmSync(dir, { recursive: true, force: true });
  }

  // ── 连接串脱敏：门禁日志不得把口令打出来
  {
    // 夹具口令用 .gitleaks.toml 声明豁免的开发默认口令：原来写 s3cr3t 会被
    // topems-database-url 规则当新增口令命中，把本门禁的自证变成 Secret Scan 红。
    const s = sanitizeUrl("postgresql://topems_gate:topems_test@db:5432/topems_test");
    ok("脱敏：口令不出现在输出", !s.includes(":topems_test@") && s.includes("topems_gate"), s);
    ok(
      "脱敏：无口令时原样",
      sanitizeUrl("postgresql://topems_gate@db/topems_test").includes("topems_gate"),
    );
  }

  // ── 目标库标签
  {
    ok("标签：socket 形态", dbLabel("postgresql:///topems_test").startsWith("socket:"), dbLabel("postgresql:///topems_test"));
    ok(
      "标签：host:port/db",
      dbLabel("postgresql://u:p@h:5433/x") === "h:5433/x",
      dbLabel("postgresql://u:p@h:5433/x"),
    );
  }

  const failed = results.filter((r) => !r.ok);
  for (const r of results) {
    console.log(`  ${r.ok ? "ok  " : "FAIL"} ${r.name}${r.ok || !r.detail ? "" : `  ${r.detail}`}`);
  }
  console.log(`${TAG} selftest 判据自证：双向夹具 ${results.length} 项，失败 ${failed.length} 项`);
  if (failed.length > 0) {
    console.error(`${TAG} selftest FAILED（${failed.length} 项）`);
    process.exit(1);
  }
  console.log(`${TAG} selftest PASS（${results.length} 项；放行支 + 判红支 + 对称性已覆盖）`);
}

function main() {
  const args = parseArgs(process.argv.slice(2));
  if (args.selftest) {
    runSelftest();
    return;
  }
  let expected;
  try {
    expected = readSnapshot(args.snapshot);
  } catch (err) {
    fail([err.message]);
  }

  const { url, source } = resolveDbUrl(args.dsn);
  if (!url) {
    fail([
      `${TAG} FAILED 未解析到目标库`,
      "  设置 RLS_POLICY_DB_URL（或 --dsn）指向已应用迁移链的库；本机生产镜像示例：",
      "    RLS_POLICY_DB_URL='postgresql://topems_drift@127.0.0.1:5432/topems_prod' PGPASSFILE=\"$HOME/.pgpass\" node scripts/ci/check-rls-policy-snapshot.mjs",
    ]);
  }
  const label = dbLabel(url);

  let identity;
  try {
    identity = assertNonPrivileged(url, label);
  } catch (err) {
    fail([err.message]);
  }

  let actual;
  try {
    actual = fetchPolicySnapshot(url);
  } catch (err) {
    fail([
      `${TAG} FAILED 读取目标库策略失败`,
      `  目标库：${label}`,
      `  连接来源：${source}`,
      `  原因：${connectivityFailureReason(err)}`,
    ]);
  }

  const expCounts = snapshotCounts(expected);
  const actCounts = snapshotCounts(actual);
  const problems = compareSnapshots(expected, actual);

  console.log(
    `${TAG} 目标库 ${label}（来源 ${source}，current_user=${identity.user}，` +
      `rolsuper=${identity.rolsuper}，rolbypassrls=${identity.rolbypass}）`,
  );
  console.log(
    `${TAG} 快照 ${args.snapshot}：表 ${expCounts.tables} / 策略 ${expCounts.policies}；` +
      `实测：表 ${actCounts.tables} / 策略 ${actCounts.policies}`,
  );

  if (problems.length === 0) {
    console.log(`${TAG} PASS 策略快照与实测完全一致`);
    process.exit(0);
  }

  const shown = problems.slice(0, 50);
  console.error(`${TAG} FAILED ${problems.length} 项不一致（展示前 ${shown.length} 项）`);
  for (const p of shown) {
    console.error(`  - ${p.table} :: ${p.field}`);
    console.error(`      期望: ${p.expected}`);
    console.error(`      实际: ${p.actual}`);
  }
  if (problems.length > shown.length) {
    console.error(`  ... 还有 ${problems.length - shown.length} 项，未展示`);
  }
  console.error(
    "  修复：按迁移终态修改策略后，运行快照更新入口（只随迁移一起提交，不得为过门禁直接刷新）：",
  );
  console.error(
    "    MIGRATION_DRILL_WRITE_POLICY_SNAPSHOT=1 bash scripts/dev/run-migration-drill.sh anchor",
  );
  process.exit(1);
}

main();
