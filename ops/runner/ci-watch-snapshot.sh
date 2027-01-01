#!/bin/bash
# TOPEMS CI 队列 / 机器分布 日快照
# 输出：/home/tykj/ci-watch/snapshots.csv（追加）、/home/tykj/ci-watch/latest.txt（覆盖）
set -u
DIR=/home/tykj/ci-watch
CSV=$DIR/snapshots.csv
mkdir -p "$DIR"
touch "$CSV"

python3 - "$CSV" "$DIR/latest.txt" <<'PY'
import json, subprocess, sys, datetime as dt, collections, statistics, os
csv_path, txt_path = sys.argv[1], sys.argv[2]
# [2027-01-01] ci-heavy.yml 把 rust-smoke/rust-lint/cargo-check/cargo-test 合并成
# rust-static + rust-unit（每 run heavy 槽位 4→2，见 runner-hardening.md 坑 G）。
# 这里按新作业名的前缀取匹配，旧名不再出现；改名不同步会让 heavy 列恒为 0。
HEAVY = ('Rust Coverage','Rust Tests','Rust Static','Rust Unit',
         'cargo check --workspace','mes 在线编译')
def api(path):
    return json.loads(subprocess.check_output(['gh','api',path], text=True))
def t(s): return dt.datetime.fromisoformat(s.replace('Z','+00:00')) if s else None
def machine(runner):
    if runner.startswith('GitHub Actions'): return 'hosted'
    if runner.startswith('topems-win-0'):
        return 'WS09' if int(runner.split('-')[-1]) >= 8 else 'WS04'
    if runner.startswith('topems-ws09'): return 'WS09'
    if runner.startswith('topems-ws10'): return 'WS10'
    return 'other'

N = int(os.environ.get('CI_WATCH_RUNS', '20'))
runs = api(f'repos/paulwy/TOPEMS/actions/workflows/ci.yml/runs?per_page={N}')['workflow_runs']
rows = []
for r in runs:
    rid = str(r['id'])
    try:
        jobs = api(f'repos/paulwy/TOPEMS/actions/runs/{rid}/jobs?per_page=100')['jobs']
        if len(jobs) == 100:
            jobs += api(f'repos/paulwy/TOPEMS/actions/runs/{rid}/jobs?per_page=100&page=2')['jobs']
    except subprocess.CalledProcessError:
        continue
    for j in jobs:
        rows.append(dict(run=rid, created=r['created_at'], name=j['name'],
                         runner=j.get('runner_name') or '', started=j.get('started_at'),
                         completed=j.get('completed_at'), conclusion=j.get('conclusion') or ''))

ok = []
for r in rows:
    if not r['runner']: continue
    a, b = t(r['started']), t(r['completed'])
    if not a or not b or b <= a: continue
    r['min'] = (b - a).total_seconds() / 60
    r['heavy'] = any(r['name'].startswith(h) for h in HEAVY)
    r['wait'] = (a - t(r['created'])).total_seconds() / 60 if t(r['created']) else 0
    ok.append(r)

def peak(sub):
    per = collections.defaultdict(list)
    for i in sub:
        per[i['run']].append((t(i['started']), 1)); per[i['run']].append((t(i['completed']), -1))
    p = 0
    for evs in per.values():
        evs.sort(); cur = 0
        for _, d in evs:
            cur += d; p = max(p, cur)
    return p

tot = sum(r['min'] for r in ok) or 1
stamp = dt.datetime.now(dt.timezone.utc).strftime('%Y-%m-%dT%H:%M:%SZ')
out = []
for k in ['hosted', 'WS04', 'WS09', 'WS10']:
    v = [r for r in ok if machine(r['runner']) == k]
    out.append(dict(m=k, jobs=len(v), mins=round(sum(i['min'] for i in v), 1),
                    peak=peak(v), fails=sum(1 for i in v if i['conclusion'] == 'failure'),
                    heavy_mins=round(sum(i['min'] for i in v if i['heavy']), 1)))
hosted = [r for r in ok if machine(r['runner']) == 'hosted']
hwait = max([r['wait'] for r in hosted], default=0)
hdepth = sum(1 for r in rows if not r['runner'])  # 未分配 runner 的排队作业

cols = ['ts','runs','jobs','minutes','hosted_jobs','hosted_mins','hosted_peak',
        'hosted_maxwait_min','ws04_jobs','ws04_mins','ws09_jobs','ws09_mins',
        'ws10_jobs','ws10_mins','heavy_mins','heavy_share']
d = {'ts': stamp, 'runs': len({r['run'] for r in ok}), 'jobs': len(ok),
     'minutes': round(tot, 1), 'hosted_jobs': out[0]['jobs'], 'hosted_mins': out[0]['mins'],
     'hosted_peak': out[0]['peak'], 'hosted_maxwait_min': round(hwait, 1),
     'ws04_jobs': out[1]['jobs'], 'ws04_mins': out[1]['mins'],
     'ws09_jobs': out[2]['jobs'], 'ws09_mins': out[2]['mins'],
     'ws10_jobs': out[3]['jobs'], 'ws10_mins': out[3]['mins'],
     'heavy_mins': round(sum(r['min'] for r in ok if r['heavy']), 1),
     'heavy_share': round(100 * sum(r['min'] for r in ok if r['heavy']) / tot, 1)}
need_header = os.path.getsize(csv_path) == 0
with open(csv_path, 'a', encoding='utf-8') as f:
    if need_header: f.write(','.join(cols) + '\n')
    f.write(','.join(str(d[c]) for c in cols) + '\n')

lines = []
lines.append(f'采样时间 {stamp}  最近 {N} 条 ci.yml run 中 {d["runs"]} 条有作业')
lines.append(f'合计 {d["jobs"]} 个已跑作业 / {d["minutes"]} 作业分钟，heavy 占 {d["heavy_share"]}%')
for o in out:
    lines.append('  %-6s 作业%4d 分钟%7.1f 峰值并发%3d 失败%3d 其中 heavy%6.1f 分钟 占比%5.1f%%'
                 % (o['m'], o['jobs'], o['mins'], o['peak'], o['fails'], o['heavy_mins'], 100*o['mins']/tot))
lines.append(f'托管排队：峰值并发 {d["hosted_peak"]}，最长排队 {d["hosted_maxwait_min"]} 分钟，'
             f'未分配 runner 的排队作业 {hdepth} 个')
lines.append(f'落盘：{csv_path}')
open(txt_path, 'w', encoding='utf-8').write('\n'.join(lines) + '\n')
print('\n'.join(lines))
PY
