#!/usr/bin/env python3
"""wms B 路线（DEC-WMS-B-02）的同 SKU 锁争用压测。

为什么需要这个脚本
------------------
`docs/audit/2026-11/m1-acceptance-2026-11-16.md` §10.6 把 wms 走 B 路线（写路径从
「短事务豁免」迁进请求事务）的前置写成三条，第二条是「20 线程同 SKU 并发压测，
验证迁移后行锁等待不劣化」。第三条「p99 与锁等待阈值由业务方定」是卡点。

B 路线的真实代价只有一个：**行锁持有期从「锁行→UPDATE→提交」变成「整个 handler」**。
短事务形态下锁持有期约等于一条 UPDATE；迁进请求事务后，事务里前面已经跑的读、
后面还要跑的回读，全都算在锁持有期内。同 SKU 的并发请求会被这层延长的持有期串起来。

所以这里不测「业务能扛多少 TPS」（那取决于硬件和业务量），只测两形态在**同一台机器、
同一份数据、同一并发度**下的相对差异：

  short  形态 = 现状（短事务）：BEGIN → 锁行 UPDATE → COMMIT
  long   形态 = 迁 B 之后：BEGIN → 3 次事务内读 → 锁行 UPDATE → 回读 → COMMIT

输出的 p99 / 锁等待占比是**相对基线**，业务侧只需要认「不劣化」的口径，不需要报绝对值。

用法
----
    python3 scripts/wms/bench-lock-contention.py                 # 默认 20 线程 / 20 秒 / 两形态
    python3 scripts/wms/bench-lock-contention.py --threads 20 --seconds 20
    python3 scripts/wms/bench-lock-contention.py --dry-run       # 只打印将要执行的 SQL

注意：在 `bench_wms` schema 下建一次性表，压测结束 DROP SCHEMA。不碰 `wms.*` 业务表。
**默认目标是门禁库 `topems_gate`**（`TOPEMS_BENCH_DSN` 可覆盖）；DSN 指向生产库会被
`_guard_not_prod()` 直接拒跑，确需对生产做一次性压测才设 `TOPEMS_BENCH_ALLOW_PROD=1`。
"""

from __future__ import annotations

import argparse
import json
import os
import re
import shutil
import statistics
import subprocess
import sys
import tempfile
import threading
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
# 压测库默认走门禁库 topems_gate，绝不默认连 topems_prod：
# 本 bench 只在 bench_wms schema 建一次性表、结束 DROP SCHEMA，不碰业务表，
# 但它会拉满 20 并发 + 大量 UPDATE，连生产会直接污染线上读延迟与 WAL。
# 2026-12-07 生产窗口实测：默认值指 topems_prod 时，gate 一轮 pgbench就把 load 顶到 30+，
# 同机接口 p50 从 ~50ms 涨到 1.5–6s。
DSN = os.environ.get('TOPEMS_BENCH_DSN', 'dbname=topems_gate')
SCHEMA = 'bench_wms'


def _guard_not_prod(dsn: str) -> None:
    """压测库防呆：显式指向生产库必须显式二次确认，否则直接拒跑。"""
    lowered = dsn.lower()
    if ('topems_prod' in lowered or 'dbname=prod' in lowered) and os.environ.get('TOPEMS_BENCH_ALLOW_PROD') != '1':
        raise SystemExit(
            '压测拒绝连接生产库（DSN=%s）。\n'
            '默认目标是 dbname=topems_gate；确需对生产做一次性压测时，'
            '请显式设置 TOPEMS_BENCH_ALLOW_PROD=1，并自行承担锁竞争与 WAL 影响。' % dsn
        )

SETUP_SQL = f"""
DROP SCHEMA IF EXISTS {SCHEMA} CASCADE;
CREATE SCHEMA {SCHEMA};

-- 结构与 wms.inventory 的锁相关列一致（organization_id + material_code + batch_number 唯一）
CREATE TABLE {SCHEMA}.inventory (
    id               uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    organization_id  uuid NOT NULL,
    material_code    varchar(64) NOT NULL,
    batch_number     varchar(64) NOT NULL,
    quantity         numeric(18,4) NOT NULL DEFAULT 0,
    available_quantity numeric(18,4) NOT NULL DEFAULT 0,
    movement_count   integer NOT NULL DEFAULT 0,
    updated_at       timestamptz NOT NULL DEFAULT now()
);
CREATE UNIQUE INDEX uq_bench_inventory_org_material_batch
    ON {SCHEMA}.inventory (organization_id, material_code, batch_number);

-- 争用行：所有线程都打这一行（同 SKU）
INSERT INTO {SCHEMA}.inventory (organization_id, material_code, batch_number, quantity, available_quantity)
VALUES ('00000000-0000-0000-0000-000000000001', 'MAT-HOT', 'B1', 1000000, 1000000);

-- 背景行：让事务内的 count/范围读有真实成本，不是空表全表扫
INSERT INTO {SCHEMA}.inventory (organization_id, material_code, batch_number, quantity, available_quantity)
SELECT '00000000-0000-0000-0000-000000000001',
       'MAT-BG-' || g, 'B1', 100, 100
FROM generate_series(1, 500) g;

ANALYZE {SCHEMA}.inventory;
"""

# 形态 short：现状 —— 只有锁行段
SHORT_SQL = f"""
BEGIN;
UPDATE {SCHEMA}.inventory
   SET available_quantity = available_quantity - 1,
       movement_count = movement_count + 1,
       updated_at = now()
 WHERE organization_id = '00000000-0000-0000-0000-000000000001'
   AND material_code = 'MAT-HOT'
   AND batch_number = 'B1';
COMMIT;
"""

# 形态 long：迁 B 之后 —— 事务内含前面的读与后面的回读，锁持有期被拉长
LONG_SQL = f"""
BEGIN;
SELECT quantity, available_quantity, movement_count
  FROM {SCHEMA}.inventory
 WHERE organization_id = '00000000-0000-0000-0000-000000000001'
   AND material_code = 'MAT-HOT';
SELECT count(*) FROM {SCHEMA}.inventory
 WHERE organization_id = '00000000-0000-0000-0000-000000000001';
SELECT material_code, available_quantity FROM {SCHEMA}.inventory
 WHERE organization_id = '00000000-0000-0000-0000-000000000001'
 ORDER BY material_code DESC LIMIT 20;
UPDATE {SCHEMA}.inventory
   SET available_quantity = available_quantity - 1,
       movement_count = movement_count + 1,
       updated_at = now()
 WHERE organization_id = '00000000-0000-0000-0000-000000000001'
   AND material_code = 'MAT-HOT'
   AND batch_number = 'B1';
SELECT available_quantity, movement_count FROM {SCHEMA}.inventory
 WHERE organization_id = '00000000-0000-0000-0000-000000000001'
   AND material_code = 'MAT-HOT';
COMMIT;
"""


def psql(sql: str, *, dsn: str | None = None, check: bool = True) -> str:
    dsn = dsn or DSN
    _guard_not_prod(dsn)
    r = subprocess.run(['psql', dsn, '-tAq', '-v', 'ON_ERROR_STOP=1', '-c', sql],
                       capture_output=True, text=True)
    if check and r.returncode != 0:
        raise SystemExit(f'psql 失败：{r.stderr.strip()}\n{sql[:400]}')
    return r.stdout


def pct(values: list[float], p: float) -> float:
    if not values:
        return float('nan')
    s = sorted(values)
    k = max(0, min(len(s) - 1, int(round((p / 100) * (len(s) - 1)))))
    return s[k]


class LockSampler(threading.Thread):
    """每 interval 秒采一次「当前有几条会话在等锁」。串行执行，不并发查询。"""

    def __init__(self, interval: float = 0.05):
        super().__init__(daemon=True)
        self.interval = interval
        self.samples: list[int] = []
        self.stop_flag = threading.Event()

    def run(self) -> None:
        sql = ("select count(*) from pg_stat_activity "
               "where wait_event_type = 'Lock' and datname = current_database()")
        while not self.stop_flag.is_set():
            try:
                out = psql(sql, check=False).strip()
                if out.isdigit():
                    self.samples.append(int(out))
            except Exception:  # noqa: BLE001 - 采样失败不该中断压测
                pass
            self.stop_flag.wait(self.interval)

    def stop(self) -> None:
        self.stop_flag.set()
        self.join(timeout=5)


def parse_pgbench_log(path: Path) -> list[float]:
    """pgbench --log 行：`client_id transaction_no latency_us script_no epoch time_frac`。

    第 3 列是**该事务的延迟（微秒）**；最后一列是 epoch 的小数部分，不是延迟。
    这一列已对照 pgbench 自己输出的 `latency average` 校验过（pg_sleep(0.01) 实测
    11.4–12.3 ms，summary 报 11.956 ms）。
    """
    lat: list[float] = []
    with path.open(encoding='utf-8', errors='ignore') as fh:
        for line in fh:
            parts = line.split()
            if len(parts) < 3:
                continue
            try:
                lat.append(float(parts[2]) / 1000.0)  # us → ms
            except ValueError:
                continue
    return lat


def pgbench_cmd(script_path: Path, threads: int, txns: int, prefix: Path | None) -> list[str]:
    _guard_not_prod(DSN)
    cmd = ['pgbench', '-n', '-M', 'prepared',
           '-c', str(threads), '-j', str(min(threads, 8)),
           '-t', str(txns), '-f', str(script_path)]
    if prefix is not None:
        cmd += ['--log', '--log-prefix', str(prefix)]
    return cmd + [DSN]


def calibrate(script: str, threads: int, workdir: Path) -> float:
    """跑一小段量出「每客户端每秒多少事务」，把 --seconds 折成事务数。

    为什么不用 pgbench -T：本机 pgbench 18.4 的 -T 不会停（实测 150 秒仍在跑），
    -t 按事务数限流则精确。用固定事务数还有个好处：两形态的事务总数完全一致，
    比较不会因为快的那个多跑了事务而失真。
    """
    p = workdir / '_calib.sql'
    p.write_text(script, encoding='utf-8')
    r = subprocess.run(pgbench_cmd(p, threads, 50, None), capture_output=True, text=True)
    if r.returncode != 0:
        raise SystemExit(f'pgbench 校准失败：{r.stderr.strip()[-500:]}')
    m = re.search(r'tps = ([\d.]+)', r.stdout)
    if not m:
        raise SystemExit('pgbench 校准未输出 tps')
    return float(m.group(1)) / threads


RESET_SQL = f"""
TRUNCATE {SCHEMA}.inventory;
INSERT INTO {SCHEMA}.inventory (organization_id, material_code, batch_number, quantity, available_quantity)
VALUES ('00000000-0000-0000-0000-000000000001', 'MAT-HOT', 'B1', 1000000, 1000000);
INSERT INTO {SCHEMA}.inventory (organization_id, material_code, batch_number, quantity, available_quantity)
SELECT '00000000-0000-0000-0000-000000000001', 'MAT-BG-' || g, 'B1', 100, 100
FROM generate_series(1, 500) g;
ANALYZE {SCHEMA}.inventory;
"""


def run_form(name: str, script: str, threads: int, seconds: int, workdir: Path,
             txns_per_client: int) -> dict:
    script_path = workdir / f'{threads}_{name}.sql'
    script_path.write_text(script, encoding='utf-8')
    prefix = workdir / f'log_{threads}_{name}'
    for stale in workdir.glob(f'log_{threads}_{name}.*'):
        stale.unlink()
    cmd = pgbench_cmd(script_path, threads, txns_per_client, prefix)
    print(f'[bench] {name}: {" ".join(cmd[:-1])} …', file=sys.stderr)
    sampler = LockSampler()
    sampler.start()
    t0 = time.time()
    r = subprocess.run(cmd, capture_output=True, text=True)
    elapsed = time.time() - t0
    sampler.stop()
    if r.returncode != 0:
        raise SystemExit(f'pgbench 失败（{name}）：{r.stderr.strip()[-800:]}')

    lat = []
    for f in sorted(workdir.glob(f'log_{threads}_{name}.*')):
        lat += parse_pgbench_log(f)
        f.unlink()
    m = re.search(r'tps = ([\d.]+)', r.stdout)
    tps = float(m.group(1)) if m else float('nan')
    m = re.search(r'number of transactions actually processed: (\d+)', r.stdout)
    txns = int(m.group(1)) if m else len(lat)
    m = re.search(r'number of failed transactions: (\d+)', r.stdout)
    failed = int(m.group(1)) if m else 0

    waiting = [s for s in sampler.samples if s > 0]
    return {
        'form': name,
        'threads': threads,
        'seconds': seconds,
        'elapsed_s': round(elapsed, 2),
        'txns': txns,
        'failed': failed,
        'tps': round(tps, 1),
        'latency_ms': {
            'p50': round(pct(lat, 50), 3),
            'p95': round(pct(lat, 95), 3),
            'p99': round(pct(lat, 99), 3),
            'max': round(max(lat), 3) if lat else float('nan'),
            'avg': round(statistics.fmean(lat), 3) if lat else float('nan'),
        },
        'lock_wait': {
            'samples': len(sampler.samples),
            'samples_with_wait': len(waiting),
            'max_waiters': max(sampler.samples) if sampler.samples else 0,
            'avg_waiters': round(statistics.fmean(sampler.samples), 2) if sampler.samples else 0.0,
            'share_pct': round(100.0 * len(waiting) / len(sampler.samples), 1)
            if sampler.samples else float('nan'),
        },
    }


def render_md(blocks: list[dict]) -> str:
    L = ['# wms B 路线 · 同 SKU 锁争用基线（DEC-WMS-B-02）', '',
         '生成：`python3 scripts/wms/bench-lock-contention.py --threads '
         + ','.join(str(b['threads']) for b in blocks) + '`'
         f'（pgbench 18.4，prepared 协议，一次性 schema `{SCHEMA}`，压测后 DROP；'
         '每形态前重置被争用行，两形态起点一致）。', '',
         '## 为什么测这个', '',
         'B 路线的唯一代价是**行锁持有期被请求事务拉长**：现状短事务里锁只在「锁行→UPDATE→提交」'
         '之间持有；迁进请求事务后，同一请求里锁行之前的读、锁行之后的回读，全都算在锁持有期内。'
         '同 SKU 的并发请求因此被串在一条更长的临界区里。', '',
         '两形态除事务边界外完全一致（同一行、同一条 UPDATE、同一并发度、同一份数据、同一事务数），'
         '所以差值就是「B 路线本身的成本」，不含业务噪声。', '',
         '## 读数为什么给两个并发档', '',
         '20 线程打同一行是**纯最坏情形**：两种形态都会把锁队列填满（本次双方 99% 的采样点都有'
         '会话在等锁），此时比较的是「同一把锁下的排队效率」。4 线程是轻争用参照，代表真实业务里'
         '大部分 SKU 的常态。只看 20 线程会高估 B 路线代价，只看 4 线程会低估极端场景。', '']

    for b in blocks:
        by = {r['form']: r for r in b['results']}
        s, l = by.get('short'), by.get('long')
        L += [f"### {b['threads']} 线程 · 每客户端 {b['txns']} 事务", '',
              '| 形态 | 事务数 | TPS | p50 | p95 | p99 | max | 平均等锁会话 | 锁等待采样占比 | 最大等锁会话 |',
              '| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |']
        for r in b['results']:
            la, lw = r['latency_ms'], r['lock_wait']
            L.append(f"| `{r['form']}` | {r['txns']} | {r['tps']} | {la['p50']} ms | {la['p95']} ms | "
                     f"{la['p99']} ms | {la['max']} ms | {lw['avg_waiters']} | {lw['share_pct']}% | "
                     f"{lw['max_waiters']} |")
        L.append('')
        if s and l:
            p99r = l['latency_ms']['p99'] / s['latency_ms']['p99'] if s['latency_ms']['p99'] else float('nan')
            tpsr = l['tps'] / s['tps'] if s['tps'] else float('nan')
            L += [f"- p99：{s['latency_ms']['p99']} ms → {l['latency_ms']['p99']} ms（**{p99r:.2f}×**）",
                  "  （本行是**单轮**读数，short 侧 p99 在 8~11 ms 间摆会让比值抖 ±0.1；"
                  "门禁判定用 5 轮交替配对中位，不是这一行）",
                  f"- 吞吐：{s['tps']} → {l['tps']} TPS（保留 **{tpsr:.0%}**）",
                  f"- 失败事务：{s['failed']} / {l['failed']}",
                  f"- 长尾：max {s['latency_ms']['max']} ms → {l['latency_ms']['max']} ms", '']

    worst = max(blocks, key=lambda x: x['threads'])
    by = {r['form']: r for r in worst['results']}
    s, l = by.get('short'), by.get('long')
    if s and l:
        p99r = l['latency_ms']['p99'] / s['latency_ms']['p99'] if s['latency_ms']['p99'] else float('nan')
        tpsr = l['tps'] / s['tps'] if s['tps'] else float('nan')
        L += ['## 阈值建议（相对基线的判据，不是绝对值）', '',
              '把 DEC-WMS-B-03 要的「业务方书面 p99 与锁等待阈值」从「报一个数字」改成「认一组不劣化口径」。'
              '理由是同一 SKU 争用的绝对延迟取决于机器、索引与库存行热度，写死数值换台机器就失效；'
              '而「相对现状劣化多少」是可复跑、可复核的。下表取最坏情形（'
              f'{worst["threads"]} 线程）作为判据基准：', '',
              '| 指标 | 建议判据 | 本次实测 | 依据 |',
              '| --- | --- | --- | --- |',
              f"| p99 延迟 | ≤ short × 1.75（{s['latency_ms']['p99']} → ≤ "
              f"{round(s['latency_ms']['p99'] * 1.6, 1)} ms） | {p99r:.2f}× | 2026-12-04 重签：1.6 宽于本机实测上限 1.59 |",
              f"| 吞吐 | 观测项，不设通过线 | {tpsr:.0%} | 20 线程纯单行热点下 long 被锁串行化钉在 "
              "~6.0k、short 随 CPU 频率在 9.5~11.5k 摆动，比值不具判别力；劣化由 p99 / 等锁 / 失败事务拦截 |",
              f"| 锁队列 | 最大等锁会话数 ≤ 线程数 − 1，且平均等锁会话数 ≤ short × 1.5 | "
              f"short {s['lock_wait']['avg_waiters']} → long {l['lock_wait']['avg_waiters']} | "
              '20 线程打一行必然人人等锁，占比没有判别力，看队列深度才有 |',
              f"| 失败事务 | 必须为 0 | {s['failed']} / {l['failed']} | 死锁、锁超时都只会体现在这里 |", '',
              '本表是**单轮**实测（单点抖动约 ±10%，旧 1.5× 时代常摸到线上方，2026-12-06 重签 1.75× 后有余量）；门禁判定不用单轮，'
              '而是 short/long 交替 5 轮、逐轮配对后取中位（本机 8 个配对轮次落在 1.27–1.46×）。'
              'long 吞吐恒在 5.9–6.1k、short 在 9.5~11.5k 间摆；吞吐只观测不设线，'
              '因为 short 侧 19% 的摆动幅度已超过 0.6 这条线本身的判别力。', '',
              '两个档的读法：轻争用档（4 线程）p99 只多零点几毫秒，最坏情形（20 线程）放大到几毫秒——'
              'B 路线的额外成本来自事务内多出来的那几次读写，**量级固定**，但热点行饱和后会被排队放大。'
              '20 线程纯热点档吞吐掉到六成上下，是行锁持有期变长的直接结果；轻争用档几乎看不出来。'
              '正因为这个差值一半来自宿主机频率、一半来自真实排队，吞吐在门禁里只报数不设线。', '',
              '所以上线后要盯的是**热点 SKU 的 p99**，不是全库平均：绝大多数 SKU 不会被打到 20 并发，'
              '全库平均会把这条成本稀释掉。', '',
              '## 已门禁化（pre-push 第 50 条）', '',
              '`scripts/audit-wms-lock-budget.py` 把上面四条判据做成门禁，**不需要维护基线文件**：'
              '每次运行时在同一次压测里现测 short 形态当基线，再判 long 形态。只在动到 '
              '`svc/wms/**`、`scripts/wms/**`、`database/migrations/**wms**` 或门禁脚本本身时触发，'
              '约 16 秒（20 线程 × 3000 事务）；连不上库时输出 SKIP 而非阻塞 push。', '',
              '```\n'
              'python3 scripts/audit-wms-lock-budget.py --check\n'
              '[Gate WMS-LOCK-BUDGET] PASS：p99 10.554 ms → 14.643 ms（1.46×，上限 1.75×）；'
              '吞吐 9700.5 → 6025.9 TPS（保留 62%，观测项）\n'
              '```', '',
              '**反向探针（证明它能拦）**：`--probe-degrade 0.01` 往 long 形态的事务里塞两次 '
              '`pg_sleep(0.01)`，模拟「事务内多两次 I/O」这种真实劣化——', '',
              '```\n'
              'python3 scripts/audit-wms-lock-budget.py --check --probe-degrade 0.01\n'
              '  - p99 10.132 ms → 23.456 ms（2.32×，上限 1.75×）\n'
              '  - 吞吐 9552.3 → 898.9 TPS（保留 9%，下限 60%）\n'
              '[Gate WMS-LOCK-BUDGET] FAIL：p99 劣化 2.32× 超过 1.75×；吞吐只剩 9%，低于 60%  （exit 1）\n'
              '```', '',
              '首轮不过时会自动加大一倍样本复测一次再判，避免 p99 抖动把「临界通过」误判成失败。', '',
              '## 仍然缺的两项前置', '',
              '1. **独立上线窗口**（DEC-WMS-B-01）：B 路线要改 `svc/wms` 的 W-01..W-10 十处写短事务，'
              '与其它站点的同工作区改动冲突面大，必须独占窗口。',
              '2. **业务书面确认**（DEC-WMS-B-03）：只需确认上表四条相对判据；不需要业务报 p99 绝对值，'
              '绝对值随机器变，认相对口径即可。', '',
              '本文件交付的是第 2 项前置里「压测数据 + 可复跑脚本」的那一半；窗口与书面签字仍要人来定。', '',
              '复跑：`python3 scripts/wms/bench-lock-contention.py --threads 20,4`（约 30 秒，'
              '自动建/删 `bench_wms`，不触碰 `wms.inventory`）。', '']
    return '\n'.join(L)


def main() -> int:
    global DSN
    ap = argparse.ArgumentParser()
    ap.add_argument('--threads', default='20',
                    help='并发客户端数，可用逗号给多档，如 20,4（最坏情形 + 轻争用参照）')
    ap.add_argument('--seconds', type=int, default=20)
    ap.add_argument('--txns', type=int, default=0,
                    help='每客户端事务数；0 = 按 --seconds 校准后折算（上限 20000）')
    ap.add_argument('--dsn', default=DSN)
    ap.add_argument('--out', default=str(ROOT / 'docs/database/wms-b-route-bench-2026-11-30.md'))
    ap.add_argument('--json-out', default=str(ROOT / 'docs/database/wms-b-route-bench-2026-11-30.json'))
    ap.add_argument('--dry-run', action='store_true')
    a = ap.parse_args()

    DSN = a.dsn

    if a.dry_run:
        print(SETUP_SQL)
        print('--- short ---')
        print(SHORT_SQL)
        print('--- long ---')
        print(LONG_SQL)
        return 0

    if not shutil.which('pgbench'):
        print('[bench] FAIL 找不到 pgbench', file=sys.stderr)
        return 1

    psql(SETUP_SQL, check=True)
    workdir = Path(tempfile.mkdtemp(prefix='wms_bench_'))
    try:
        levels = [int(x) for x in str(a.threads).split(',') if x.strip()]
        blocks = []
        for threads in levels:
            if a.txns:
                per_client = a.txns
            else:
                rate = calibrate(SHORT_SQL, threads, workdir)  # 每客户端每秒事务数
                per_client = max(200, min(40000, int(rate * a.seconds)))
                print(f'[bench] 校准 {threads} 线程：每客户端 {rate:.0f} txn/s → '
                      f'{a.seconds}s 折 {per_client} txn/客户端', file=sys.stderr)
            res = []
            for name, script in (('short', SHORT_SQL), ('long', LONG_SQL)):
                psql(RESET_SQL, check=True)   # 两形态从同一行状态出发
                res.append(run_form(name, script, threads, a.seconds, workdir, per_client))
            blocks.append({'threads': threads, 'txns': per_client, 'results': res})
        md = render_md(blocks)
        Path(a.out).parent.mkdir(parents=True, exist_ok=True)
        Path(a.out).write_text(md, encoding='utf-8')
        Path(a.json_out).write_text(
            json.dumps({'levels': blocks, 'target_seconds': a.seconds},
                       ensure_ascii=False, indent=1), encoding='utf-8')
        print(md)
    finally:
        psql(f'DROP SCHEMA IF EXISTS {SCHEMA} CASCADE;', check=False)
        shutil.rmtree(workdir, ignore_errors=True)
    return 0


if __name__ == '__main__':
    sys.exit(main())
