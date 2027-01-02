#!/usr/bin/env python3
"""TOPEMS runner 池巡检 / 修复。
用法: runner-fleet-check.py [--fix] [--quiet]
退出码: 0 全部正常; 1 有异常(仅检测); 2 有异常且未修复; 3 执行失败
"""
import base64
import datetime
import json
import os
import re
import subprocess
import sys
import time

# unit 前缀
PFX = "actions.runner.paulwy-TOPEMS."
# 所有远端宿主的统一登录凭据：Windows 侧 admin/pc 账号 + 该私钥
# （WS03/WS07 的 sshd 已改为仅 publickey，admin 口令认证失效）
SSH_KEY = "/home/tykj/.ssh/id_ws_pool"
# checkout 失败监测：checkout 挂掉与代码无关，是宿主网络出口/NAT 压力的信号
CI_WF = "284491369"          # .github/workflows/ci.yml 的 workflow id
CO_WINDOW_MIN = 60           # 只看最近 1 小时
CO_THRESHOLD = 3             # 达到 3 个 job 即告警
# 卡死 worker 监测：跑得久却几乎不吃 CPU，说明卡在某个 step 等待（网络/DB/锁），不是编译慢
STUCK_MIN = 30               # worker 已运行超过 30 分钟才纳入判断（20 分钟会撞上 setup 阶段）
STUCK_CPU_PCT = 5.0          # 且瞬时 CPU 占用低于 5% 即告警
CPU_SAMPLE_SEC = 3           # 采样窗口（秒），取 cgroup usage_usec 增量
# 2026-12-23 增强：3s 窗口容易撞上「两个包之间的静默间隙」，单看瞬时 CPU 会误判。
# 每个 unit 落一份 (时间, usage_usec, worker 秒数) 快照，下一轮按区间算「平均吃几核」，
# 用来区分「等待型」（平均也低，网络/DB/锁）与「编译慢」（瞬时低但区间平均高）。
CPUWIN_DIR = "/var/tmp/.fleet-cpuwin"
CW_SPAN_MIN = 10             # 两次快照至少间隔 10 分钟才算增量
CW_MIN_MIN = 30              # worker 跑满 30 分钟才纳入跨轮统计
CW_LOW_CORE = 0.5            # 区间平均低于 0.5 核 → 等待型（只告警，不重启）
HOSTS = [
    # (显示名, 传输方式, 目标, wsl 发行版)
    # 2026-12-21 主线切到 100 段万兆（82599 SFP+ 光口），130 段（板载铜口 100Mbps）降为兜底
    ("WS04", "local", "Ubuntu", None),
    ("WS01", "pspw", "Ubuntu", "admin@192.168.100.101"),
    ("WS03", "ps", "Ubuntu-26.04", "admin@192.168.100.103"),
    ("WS06", "pspw", "Ubuntu", "admin@192.168.100.110"),
    ("WS07", "ps", "Ubuntu-26.04", "admin@192.168.100.107"),
    ("WS08", "pspw", "Ubuntu", "admin@192.168.100.108"),
    ("WS09", "pspw", "Ubuntu", "admin@192.168.100.105"),
    ("WS10", "wsl", "Ubuntu", "admin@192.168.100.106"),
]
# 宿主重装 / 账号改名会让旧账号的 authorized_keys 失效（2026-12-18 WS10 重启后 pc 账号即失效），
# 主账号采集失败时按顺序回退，回退成功会在 notes 里注明
HOST_FALLBACK = {
    "WS01": ["admin@192.168.130.10"],
    "WS03": ["admin@192.168.130.8"],
    "WS06": ["admin@192.168.130.5"],
    "WS07": ["admin@192.168.130.9"],
    "WS08": ["admin@192.168.130.11"],
    "WS09": ["admin@192.168.130.3"],
    "WS10": ["admin@192.168.130.16"],
}


# 130 段地址的唯一事实源（2026-12-30 #2593 起）：/etc/topems/host-ip.tsv。
# 130 段由 DHCP 分配、会漂：2026-12-31 实测 WS10 已由 .4 漂到 .16，写死地址会让巡检
# 把它判成 UNREACH（假红），而主人在池里是 14 条 lane 全 online。表缺失/读不到时
# 退回上面的常量，保证脚本在没有该文件的机器上仍能跑。
HOST_IP_TSV = "/etc/topems/host-ip.tsv"


def _load_host_map(path=HOST_IP_TSV):
    """读 host-ip.tsv -> {宿主机名: 130 段地址}；文件不存在或无有效行时返回 {}。"""
    m = {}
    try:
        with open(path, encoding="utf-8") as f:
            for line in f:
                if not line.strip() or line.lstrip().startswith("#"):
                    continue
                cols = line.rstrip("\n").split("\t")
                if len(cols) < 2:
                    continue
                host, ip = cols[0].strip(), cols[1].strip()
                if host.startswith("WS") and ip.count(".") == 3:
                    m[host] = ip
    except OSError:
        pass
    return m


_IPMAP = _load_host_map()
if _IPMAP:
    HOST_FALLBACK = dict(HOST_FALLBACK)
    for _h in list(HOST_FALLBACK):
        if _h in _IPMAP:
            HOST_FALLBACK[_h] = ["admin@" + _IPMAP[_h]]


# WS01/WS06/WS08/WS09 的裸 wsl.exe 在它们的默认 shell 里不可用，统一走 pspw 通道
# （wsl.exe 全路径 + stdin）。通道内是「公钥优先、口令回落」：2026-12-29 起这四台授权面
# 都含 ws-pool，常态走公钥，只有钥匙失效才 sshpass。WS03/WS07 走 wsl 通道。
def _load_ssh_pw():
    """sshpass 密码来源：/etc/topems/ssh-pw（root:root 600）优先，其次环境变量。
    2026-12-25 入库前移除明文硬编码，改用受控文件。"""
    try:
        with open("/etc/topems/ssh-pw", encoding="utf-8") as f:
            v = f.read().strip()
        if v:
            return v
    except OSError:
        pass
    # 文件是 root:root 600，巡检常以 tykj 身份跑，退一步用 NOPASSWD sudo 读
    try:
        r = subprocess.run(["sudo", "-n", "cat", "/etc/topems/ssh-pw"],
                           capture_output=True, text=True, timeout=10)
        v = (r.stdout or "").strip()
        if v:
            return v
    except Exception:
        pass
    return os.environ.get("TOPEMS_SSH_PW", "")


SSH_PW = _load_ssh_pw()


def _keyfirst_pw(inner, target, payload=None, timeout=180):
    """公钥优先、口令回落（2026-12-29）。

    WS01/WS06/WS08/WS09 的授权面都已含 ws-pool，常态应走公钥；
    只有授权文件被改坏、钥匙失效时才回落到 sshpass，保证巡检仍能取证。
    与 ssh-key-baseline.sh / systemd-drift.sh 的 pspw 分支同口径。
    payload 传 bytes 时返回值也是 bytes。
    """
    key_cmd = ["ssh", "-i", SSH_KEY, "-o", "IdentitiesOnly=yes", "-o", "BatchMode=yes",
               "-o", "StrictHostKeyChecking=no", "-o", "ConnectTimeout=15", target, inner]
    r = subprocess.run(key_cmd, input=payload, capture_output=True, timeout=timeout)
    err = r.stderr or b""
    if isinstance(err, str):
        err = err.encode()
    if r.returncode == 255 and b"Permission denied" in err and SSH_PW:
        pw_cmd = ["sshpass", "-p", SSH_PW, "ssh", "-o", "StrictHostKeyChecking=no",
                  "-o", "PreferredAuthentications=password", "-o", "ConnectTimeout=15",
                  target, inner]
        r = subprocess.run(pw_cmd, input=payload, capture_output=True, timeout=timeout)
    return r


KNOWN_UNMONITORED = set()
# sccache 缓存上限（对齐 SCCACHE_CACHE_SIZE），超过 90% 开始淘汰旧分片
#
# 2026-12-29 口径修正：真实上限**优先取该台 `sccache --show-stats` 的 `Max cache size`**
# （采集侧已在 SCH| 行第 4 列原样带出，见 _size_to_mb + scc_cap），本表只做兜底：
# server 没在跑、取不到 show-stats 时才用它。此前本表写死 80G、且 WS10 已按 owner 拍板
# 升到 120G，导致 WS10 的 31.1G 被算成 39%（应 26%）并持续给出「80G→120G」的过期建议。
SCCACHE_CAP_MB = 80 * 1024
SCCACHE_CAP_BY_HOST = {"WS01": 80 * 1024, "WS03": 80 * 1024, "WS04": 80 * 1024,
                       "WS06": 80 * 1024, "WS07": 80 * 1024, "WS08": 80 * 1024,
                       "WS09": 80 * 1024, "WS10": 120 * 1024}
# 2026-12-25 复核：8 台 unit 的 SCCACHE_CACHE_SIZE 均=30G，sccache --show-stats 实测
# Max cache size 均 30 GiB。早前 60G/50G 是巡检表未同步，导致 WS01 用量 27.5G 被低估
# （按 60G 算 46%，按 30G 算 92%），属漏报，已按 30G 统一。
SCCACHE_CAP_BY_DIR = {}
# 2026-12-27 口径校正（owner 拍板）：8 台宿主 /etc/topems/sccache-guard.env、wrapper 与
# sccache --show-stats 的 Max cache size 逐台实测均已为 50 GiB（与 workflow SCCACHE_CACHE_SIZE=50G 一致）；
# 本表原写 30G 属旧值，把 47.7-50.0G 实测算成 155-167% 假告警。本次只改读数口径，宿主不动。
# 分级降级规则见 docs/ci/runner-policy.md §5.9。
def _size_to_mb(txt):
    """把 `sccache --show-stats` 的容量串（如 "120 GiB" / "31.1 GiB" / "80 GB"）归一成 MB。

    取不到或格式不认识时返回 None，调用方回落到 SCCACHE_CAP_BY_HOST。
    """
    m = re.match(r"^\s*([0-9]+(?:\.[0-9]+)?)\s*([KMGTP]i?B)?\s*$", txt or "", re.I)
    if not m:
        return None
    val = float(m.group(1))
    unit = (m.group(2) or "B").upper()
    mult = {"B": 1.0 / 1048576, "KB": 1.0 / 1024, "KIB": 1.0 / 1024,
            "MB": 1.0, "MIB": 1.0, "GB": 1024.0, "GIB": 1024.0,
            "TB": 1048576.0, "TIB": 1048576.0}.get(unit)
    if mult is None:
        return None
    return val * mult


SCCACHE_WARN_PCT = 90.0
# 2026-12-24：缓存「顶到配置上限」是 sccache 的稳态（自身按 LRU 淘汰、命中率仍 96-99%），
# 不是故障。>=95% 只做 note；只有真超出配置上限（>105%）才判异常。
SCCACHE_AT_MAX_PCT = 95.0
SCCACHE_OVERSHOOT = 105.0
# 2026-12-29 owner 拍板：sccache 命中率 <95% 连续 3 轮 -> 建议该台上限 80G->120G（只升不降）；
# 判据不再是目录大小（顶到上限是稳态），而是命中率。采样只读、server 不在就不取，不拉起新 server。
SCCACHE_HIT_MIN = 95.0
# 2026-12-29 owner 拍板（已知接受项）：WS07 维持 80G、不升 120G —— 该台 sccache 目录
# 未触顶、根盘 251G 仅余 49G，升值会挤爆根盘且收益低。故该台命中率 <95% 只记账、不判异常，
# 也不在告警里重复提议升值（此前文案一直在提“应扩该台上限”，与拍板冲突）。
SCCACHE_HIT_ACCEPTED = {
    "WS07": "owner 2026-12-29 拍板：维持 80G 上限，命中率偏低按已知接受项记录",
    "WS10": "owner 2026-12-31 判定：已按拍板升到 120G（实测仅占 29%、未触淘汰线），"
            "命中率偏低属键差异而非容量，不再提议扩上限",
}

# 2026-12-31 口径修正：命中率 <95% 本身不等于「应扩上限」。WS10 已 80G->120G，缓存实际只占
# 35G/120G（29%），缺口全在 Rust（C/C++、Assembler 均 100%），属工作负载/并发结构
# （单机 14 台 runner 共享一个 cache，同批 job 同时编译会并发竞速 miss），扩容无收益。
# 故只有「命中率 <95% 且 缓存占用 >= SCCACHE_HIT_EXPAND_MIN_PCT」才判扩容，否则按观察项记账。
SCCACHE_HIT_EXPAND_MIN_PCT = 90.0

# 2026-12-31 修法 C（owner 拍板）：状态文件从粘滞的 /var/tmp 挪到 /var/lib/topems。
# 原因：/var/tmp 是 1777 世界可写+粘滞目录，内核 fs.protected_regular=2 会拒绝
# 「非属主 + O_CREAT|O_TRUNC」打开已有文件（Python 的 open(...,"w") 恰是这两个 flag），
# 且 mode 2 连 root 也拦 —— 于是文件属主是谁，另一端就永远写不进去：
# 实测 root 用 os.open(..., O_WRONLY) 能开、用 "w" 必 EACCES；属主是 tykj 时巡检（root）每轮必败，
# 连续 3 轮判据因此静默失效（连续计数冻结、窗口基线不再推进）。
# /var/lib/topems 是 root:root 0755 非粘滞目录，不受该开关约束
# （参照 systemd-drift.state 长期可写）。
SCCACHE_HIT_STATE = "/var/lib/topems/fleet-sccache-hit.json"
SCCACHE_HIT_STATE_LEGACY = "/var/tmp/.fleet-sccache-hit.json"
# 基线陈旧阈值：超过该小时数未回写，说明中间有写失败/采集断档，本轮按「窗口首轮」重建，
# 否则会把断档期间累积的窗口 Δ 当成一轮（修法 C 第三项）。
SCCACHE_HIT_STATE_STALE_H = 2

# 2026-12-31 owner 拍板（事项②）：WSL 数据盘 ext4.vhdx 观测项。
# 背景：WS10 单盘 743.9G，ext4 虚拟盘 1007G > 物理盘 744G，且 vhdx 只增不减。
# 2026-12-31 实测：diskpart compact（停机 5m42s）341.42->340.76G 仅 +0.67G；
# --set-sparse true + fstrim（/: 693.5GiB trimmed）后 GAIN=0，fsutil sparse queryrange
# 只在尾部出现 <1G 空洞（已分配 ≈ 逻辑大小 340G）。故「文件大小 - df Used」不能当回收量，
# vhdx 体积本身也不作判据，只记趋势；容量判定仍归 MP|（/mnt/c 85% 点名、90% 异常）。
# 本项新增：vhdx 体积与 sparse 标志、24h 增长外推、以及 92% 处的「计划内重建」触发口径。
VHDX_PCT_REBUILD = 92.0    # C: 已用 >= 92%（WS10 ≈ 可用 < 60G）-> 排计划内重建
VHDX_GROW_NOTE_GB = 10.0   # vhdx 24h 外推增长 >= 10G -> note
VHDX_STATE = "/var/lib/topems/fleet-vhdx.json"
VHDX_BASE_MIN_H = 5.0      # 基线最短间隔：不足 5h 不外推（换算成日速率误差过大）
VHDX_SHRINK_TOL_G = 0.1    # 缩小判定容差：低于基线 0.1G 以上才算 compact/重建


def _write_hit_state(path, obj):
    """原子写 sccache 命中率状态文件（2026-12-31 修法 C）。

    不再用 open(path, "w") 直接覆写：O_CREAT|O_TRUNC 在粘滞目录上会被 fs.protected_regular
    拒；改为「同目录新建临时文件（新建不受该规则限制）+ os.replace」原子替换，顺带避免半截 JSON。
    落权 0664 root:tykj，这样即便将来巡检改成以 tykj 身份跑，也不会再因属主互斥写不进去。
    """
    import tempfile
    _d = os.path.dirname(path) or "/var/lib/topems"
    try:
        os.makedirs(_d, exist_ok=True)
    except OSError:
        pass
    _fd, _tmp = tempfile.mkstemp(prefix=".fleet-sccache-hit.", suffix=".tmp", dir=_d)
    try:
        with os.fdopen(_fd, "w") as _fh:
            json.dump(obj, _fh)
            _fh.flush()
            os.fsync(_fh.fileno())
        os.chmod(_tmp, 0o664)
        try:
            if os.geteuid() == 0:
                import grp
                os.chown(_tmp, 0, grp.getgrnam("tykj").gr_gid)
        except Exception:
            pass
        os.replace(_tmp, path)
    except Exception:
        try:
            os.unlink(_tmp)
        except OSError:
            pass
        raise


# 2026-12-31 口径修正（130 段）：ReceivedDiscardedPackets 是 RX 缓冲/驱动侧丢包，与线缆劣化无关。
# WS04 实测：248444 丢弃 / 191941285 单播收包 = 0.13%，错包 26 小时仅 4 个，
# e1dexpress 24 小时零事件（无 Id27 断链、无 Id33 回落），全天呈「窗口突发」而非持续劣化。
# 故判「链路劣化」只看链路层证据：错包增量，或连续两轮丢包到 RX 缓冲溢出级。
NIC_ERR_BAD = 50.0       # 错包增量 >= 此值 -> 链路层证据，判异常
NIC_ERR_NOTE = 1.0       # 错包微增量 -> note
NIC_DISC_BAD = 5000.0    # 丢包增量连续两轮 >= 此值 -> RX 缓冲溢出级，判异常
NIC_DISC_NOTE = 200.0    # 丢包增量 >= 此值 -> note（不判异常）

CHECK = r"""
for f in /etc/systemd/system/__PFX__*.service; do
  [ -e "$f" ] || continue
  u=$(basename "$f" .service)
  short=${u#__PFX__}
  act=$(systemctl is-active "$u" 2>/dev/null)
  nr=$(systemctl show "$u" -p NRestarts --value 2>/dev/null)
  procs=/sys/fs/cgroup/system.slice/$u.service/cgroup.procs
  ls=0; ww=0; busy=0
  if [ -r "$procs" ]; then
    for p in $(cat "$procs" 2>/dev/null); do
      c=$(tr '\0' ' ' < /proc/$p/cmdline 2>/dev/null)
      case "$c" in
        *Runner.Listener*) ls=$((ls+1));;
        *Runner.Worker*)   ww=$((ww+1)); et=$(ps -o etimes= -p $p 2>/dev/null | tr -d ' '); echo "WK|$short|$p|${et:-0}";;
        *psql*|*pg_restore*|*pg_dump*|*gzip*)
           # DB 基线回放 / 解压：psql -q 与 gzip 管道 CPU 极低但属正常等待，不判卡死
           busy=1;;
        *rustc*|*cargo*|*tsc*|*typescript*|*esbuild*|*nextest*|*vitest*|*jest*|*pytest*|*pnpm*)
           ct=$(awk '{print $14+$15}' /proc/$p/stat 2>/dev/null); [ "${ct:-0}" -gt 50 ] && busy=1;;
        *curl*|*wget*|*install-action*|*cargo-binstall*)
           et2=$(ps -o etimes= -p $p 2>/dev/null | tr -d ' ')
           [ "${et2:-0}" -gt 300 ] && echo "DL|$short|$p|$et2|$(echo "$c" | cut -c1-86)";;
      esac
    done
  fi
  echo "ROW|$short|$act|${nr:-0}|$ls|$ww"
  echo "BUSY|$short|$busy"
done
# 2026-12-26 新增：非 topems- 前缀的自建常驻 unit（只有 .service、无 .timer）。
# 这类单元既不会被上面的 __PFX__*.service glob 扫到，也不会被 systemd-drift 的
# EXTRA（只比 *.timer）发现，此前完全在巡检视野外。只报 is-active / NRestarts，
# 不进 rows、不参与 fix —— fix_local 用 PFX+short 重建 unit 名，混进来会拼错。
for f in /etc/systemd/system/codeload-*.service /etc/systemd/system/ws07-*.service; do
  [ -e "$f" ] || continue
  u=$(basename "$f" .service)
  # 同名 .timer 存在 = timer 驱动（oneshot，平时 inactive 是正常的），不是常驻单元，跳过
  [ -e "/etc/systemd/system/$u.timer" ] && continue
  echo "XTRA|$u|$(systemctl is-active "$u" 2>/dev/null)|$(systemctl show "$u" -p NRestarts --value 2>/dev/null)"
done
echo "DISK|$(df -P / | awk 'NR==2{gsub(/%/,"");print $5}')|$(df -P / | awk 'NR==2{print $4}')"
echo "GHOWN|$(stat -c '%U' /opt/gh 2>/dev/null)|$(stat -c '%U' /opt/gh/preprocessor 2>/dev/null || echo -)"
SC=/var/tmp/.fleet-sccache
_now=$(date +%s); _ts=$(stat -c %Y "$SC" 2>/dev/null || echo 0)
# 慢盘宿主上 du 遍历可能十几分钟：TTL 12h + 单实例，本轮先用缓存值并标注采样年龄
if [ $((_now - _ts)) -gt 43200 ] && ! pgrep -f "du -sm /home/tykj" >/dev/null 2>&1; then
  setsid bash -c 'ionice -c3 nice -n 15 du -sm /home/tykj/.cache/sccache /opt/gh/sccache 2>/dev/null > /var/tmp/.fleet-sccache.tmp && mv /var/tmp/.fleet-sccache.tmp /var/tmp/.fleet-sccache' >/dev/null 2>&1 &
fi
_h=$(awk '/\.cache\/sccache/{print $1; exit}' "$SC" 2>/dev/null)
_g=$(awk '/opt\/gh\/sccache/{print $1; exit}' "$SC" 2>/dev/null)
_age=$(( _ts > 0 ? (_now - _ts) / 60 : -1 ))
if [ -z "${_h}${_g}" ]; then
  _o=$(timeout 25 du -sm /home/tykj/.cache/sccache /opt/gh/sccache 2>/dev/null)
  _h=$(echo "$_o" | awk '/\.cache\/sccache/{print $1; exit}')
  _g=$(echo "$_o" | awk '/opt\/gh\/sccache/{print $1; exit}')
  _age=0
fi
echo "SCC|${_h}|${_g}|${_age}"
# 命中率（2026-12-29 新增，只读）：server 在跑才查，不在就记 - 并不拉起（show-stats 会顺带起 server）
# pgrep -c 无匹配时自己打印 0 且 rc=1；再 `|| echo 0` 会追加第二行，把 _sn 变成 "0\n0"，
# [ -gt ] 与 SCH| 行都会被拆坏（2026-12-29 评审阻断项）。只留 `${_sn:-0}` 兜底。
# _sn 只用来判「server 在不在跑」，不是实例数：wrapper/客户端并发时会 >1，别拿它当 server 数。
_sn=$(pgrep -c -u tykj sccache 2>/dev/null)
_sn=${_sn:-0}
_hr=-; _cs=-; _mx=-; _ch=-; _cm=-
if [ "${_sn:-0}" -gt 0 ]; then
  # 不靠 sudo secure_path：先以 tykj 身份解析绝对路径，解析不到才退回裸名
  _sb=$(sudo -n -u tykj -H bash -lc "command -v sccache" 2>/dev/null)
  [ -n "$_sb" ] || _sb=sccache
  _st=$(timeout 20 sudo -n -u tykj -H "$_sb" --show-stats 2>/dev/null)
  _hr=$(echo "$_st" | awk '$1=="Cache" && $2=="hits" && $3=="rate" && $4 ~ /^[0-9]+(\.[0-9]+)?$/ {print $4; exit}')
  _cs=$(echo "$_st" | awk '$1=="Cache" && $2=="size" {print $3" "$4; exit}')
  _mx=$(echo "$_st" | awk '$1=="Max" && $2=="cache" && $3=="size" {print $4" "$5; exit}')
  # 2026-12-31 新增：原始计数，用来算「窗口增量命中率」Δhits/(Δhits+Δmisses)。
  # NF==3 是为了跳过 show-stats 里带括号的分语言子行（Cache hits (Rust) ... 是 4 列）。
  _ch=$(echo "$_st" | awk '$1=="Cache" && $2=="hits" && NF==3 {print $3; exit}')
  _cm=$(echo "$_st" | awk '$1=="Cache" && $2=="misses" && NF==3 {print $3; exit}')
fi
echo "SCH|${_sn}|${_hr}|${_cs}|${_mx}|${_ch}|${_cm}"
# sccache server 归属（2026-01-01 新增，只读）。一台宿主只有一个 server（127.0.0.1:4226），
# 它**代执行全机所有 lane 的编译**，因此它落在谁的 cgroup 里，这些算力就记在谁的配额里。
# WS09 实测：server 落在 topems-ws09-04.service，该 lane 常驻撞满 400% 配额、其余五条
# 恒 0.00 核且 25 个客户端全阻塞在 recvfrom —— 表现为「worker 挂起不消耗算力」，
# 实际是全机编译被挤进一条 lane 的 4 核。正确拓扑见 WS04：server 常驻
# sccache-guard.service（宿主级、无 CPUQuota）已 38 小时。
_sv=$(ss -ltnp 2>/dev/null | grep -F ':4226' | grep -o 'pid=[0-9]*' | head -1 | cut -d= -f2)
if [ -n "$_sv" ] && [ -r "/proc/$_sv/cgroup" ]; then
  _scg=$(sed 's#^0::##' "/proc/$_sv/cgroup" 2>/dev/null | head -1)
  _sup=$(ps -o etimes= -p "$_sv" 2>/dev/null | tr -d ' ')
  echo "SDC|${_sv}|${_scg:-?}|${_sup:--}"
  # 跨轮重生检测：pid 变了就是换了一任 server。换任会把 show-stats 计数清零（实测
  # 03:30:34 的 1748 请求/1481 命中 → 03:31:04 变成 804/699），窗口增量命中率必须作废，
  # 不能把换任前后的计数拼成一轮，否则会凭空报出一次假掉点。
  _svf="__CW_DIR__/sccache-server"
  mkdir -p "__CW_DIR__" 2>/dev/null
  if [ -r "$_svf" ]; then
    read -r _psv _psup < "$_svf" 2>/dev/null
    [ -n "$_psv" ] && [ "$_psv" != "$_sv" ] && echo "SDCR|$_psv|${_psup:--}|$_sv"
  fi
  printf '%s %s\n' "$_sv" "${_sup:--}" > "$_svf"
else
  echo "SDC|-|-|-"
fi
# CPUQuota 双份定义体检（2026-01-01 新增，只读）：`systemctl set-property` 写的运行时
# drop-in 落在 /etc/systemd/system.control/（不在本清单覆盖内，drift 检不出），宿上手写的
# zz-topems-quota.conf 又写一遍 CPUQuota —— 两处都生效、口径可能不一致，改一份看不出来。
for d in /etc/systemd/system.control/__PFX__*.service.d; do
  [ -d "$d" ] || continue
  u=$(basename "$d" .service.d); short=${u#__PFX__}
  _rq=$(awk -F= '/^CPUQuota=/{print $2; exit}' "$d/50-CPUQuota.conf" 2>/dev/null)
  [ -n "$_rq" ] || continue
  _dq=$(grep -h '^CPUQuota=' "/etc/systemd/system/$u.service.d"/*.conf 2>/dev/null | head -1 | cut -d= -f2)
  echo "QDUPA|$short|$_rq|${_dq:--}"
done
n=0
for f in /home/tykj/actions-runner*/_diag/Worker_*.log; do
  [ -f "$f" ] || continue
  [ -n "$(find "$f" -maxdepth 0 -mmin -70 2>/dev/null)" ] || continue
  c=$(grep -c "shut down unexpectedly" "$f" 2>/dev/null)
  n=$((n + ${c:-0}))
done
[ "$n" -gt 0 ] && echo "SCCDOWN|$n"
for m in /mnt/d /mnt/e /mnt/c; do
  u=$(df -P "$m" 2>/dev/null | awk 'NR==2{gsub(/%/,"");print $5}')
  a=$(df -P "$m" 2>/dev/null | awk 'NR==2{print $4}')
  [ -n "$u" ] && echo "MP|$m|$u|$a"
done
ka=$(ps -eo cmd= | sed 's/^[[:space:]]*//' | grep -cE '^(/[^ ]*/)?(sleep (999999|infinity)|tail -f /dev/null)$|ws01-hb\.sh')
if [ "${ka:-0}" -eq 0 ]; then
  # 2026-12-25 二修：Restart=always 重启瞬间 ps 看不到 sleep，且 is-active 可能返回
  # activating（--quiet 判假）→ 兜底失效 → 误报"保活进程缺失"。改为覆盖过渡态。
  st=$(systemctl is-active wsl-keepalive.service 2>/dev/null)
  case "$st" in active|activating|reloading) ka=1;; esac
fi
echo "KEEPALIVE|$ka"
for f in /etc/systemd/system/__PFX__*.service; do
  [ -e "$f" ] || continue
  u=$(basename "$f" .service)
  st=/sys/fs/cgroup/system.slice/$u.service/cpu.stat
  [ -r "$st" ] && echo "U1|${u#__PFX__}|$(awk '/^usage_usec/{print $2}' $st)"
done
sleep __SAMPLE__
for f in /etc/systemd/system/__PFX__*.service; do
  [ -e "$f" ] || continue
  u=$(basename "$f" .service)
  st=/sys/fs/cgroup/system.slice/$u.service/cpu.stat
  [ -r "$st" ] && echo "U2|${u#__PFX__}|$(awk '/^usage_usec/{print $2}' $st)"
done
sleep __SAMPLE__
for f in /etc/systemd/system/__PFX__*.service; do
  [ -e "$f" ] || continue
  u=$(basename "$f" .service)
  st=/sys/fs/cgroup/system.slice/$u.service/cpu.stat
  [ -r "$st" ] && echo "U3|${u#__PFX__}|$(awk '/^usage_usec/{print $2}' $st)"
done
sleep __SAMPLE__
for f in /etc/systemd/system/__PFX__*.service; do
  [ -e "$f" ] || continue
  u=$(basename "$f" .service)
  st=/sys/fs/cgroup/system.slice/$u.service/cpu.stat
  [ -r "$st" ] && echo "U4|${u#__PFX__}|$(awk '/^usage_usec/{print $2}' $st)"
done
# 跨轮算力实耗快照：每 unit 记 (ts, usage_usec, worker_etimes, cpu.max)，下次巡检算区间平均核数
CW_DIR=__CW_DIR__
mkdir -p "$CW_DIR" 2>/dev/null
_n2=$(date +%s)
for f in /etc/systemd/system/__PFX__*.service; do
  [ -e "$f" ] || continue
  u=$(basename "$f" .service); short=${u#__PFX__}
  st=/sys/fs/cgroup/system.slice/$u.service/cpu.stat
  [ -r "$st" ] || continue
  us=$(awk '/^usage_usec/{print $2}' $st 2>/dev/null)
  [ -n "$us" ] || continue
  el=0
  procs=/sys/fs/cgroup/system.slice/$u.service/cgroup.procs
  if [ -r "$procs" ]; then
    for p in $(cat "$procs" 2>/dev/null); do
      c=$(tr '\0' ' ' < /proc/$p/cmdline 2>/dev/null)
      case "$c" in *Runner.Worker*) el=$(ps -o etimes= -p $p 2>/dev/null | tr -d ' '); break;; esac
    done
  fi
  q=$(tr -s ' ' < /sys/fs/cgroup/system.slice/$u.service/cpu.max 2>/dev/null)
  # 限流计数（2026-01-01 新增）：把「撞配额」与「没活干」分开。区间平均核数低有两种成因 ——
  # 真的在等（网络/DB/锁），或者它压根没拿到活（全机编译被挤到别的 lane 的 server 上代执行）。
  # 后者 throttle 增量≈0；前者撞满配额时 throttle 会占满窗口几乎所有周期。
  nt=$(awk '/^nr_throttled/{print $2}' "$st" 2>/dev/null)
  tu=$(awk '/^throttled_usec/{print $2}' "$st" 2>/dev/null)
  pf="$CW_DIR/$short"
  if [ -r "$pf" ]; then
    read -r pts pus pel pnt ptu < "$pf" 2>/dev/null
    if [ -n "$pts" ] && [ "$_n2" -gt "$pts" ] && [ $((_n2 - pts)) -ge 600 ]; then
      if [ "${el:-0}" -gt 0 ] && [ "${pel:-0}" -gt 0 ] && [ "$us" -ge "${pus:-0}" ]; then
        echo "CWU|$short|$el|$((_n2 - pts))|$((us - pus))|$q"
      fi
      # 快照第 4/5 列是 2026-01-01 才加的：迁移首轮读到 3 列旧快照时 pnt/ptu 为空，本轮不打增量
      if [ -n "${pnt:-}" ] && [ -n "${nt:-}" ] && [ -n "${ptu:-}" ] && [ -n "${tu:-}" ] && [ "$nt" -ge "$pnt" ] && [ "$tu" -ge "$ptu" ]; then
        echo "THRW|$short|$((_n2 - pts))|$((nt - pnt))|$((tu - ptu))|$((us - pus))"
      fi
    fi
  fi
  echo "$_n2 $us ${el:-0} ${nt:--} ${tu:--}" > "$pf"
done
# systemd 漂移自检状态（由 runner-health.sh → systemd-drift.sh --local 写）
echo "DRIFT|$(cat /var/lib/topems/systemd-drift.state 2>/dev/null | tr -d '\n')"
"""


def _err(s):
    """滤掉 OpenSSH 的 post-quantum 噪音，只留真正的错误行。"""
    keep = [l for l in (s or "").splitlines()
            if "post-quantum" not in l and "store now" not in l and "openssh.com" not in l]
    return " ".join(keep).strip()[:160]


def b64(s: str) -> str:
    return base64.b64encode(s.encode()).decode()


# 2026-12-25 新增：unit drop-in 段落体检（只读）。
# 缺 [Unit]/[Service] 头的 conf 会被 systemd 整份丢弃（journal 报
# "Assignment outside of section"），文件里写的限制一条都不生效——
# WS07 的 zzz-mem.conf 就是这样：写着 MemoryHigh=16G 实际 13G/被忽略。
DROPIN_AUDIT = r"""
for d in /etc/systemd/system/actions.runner.paulwy-TOPEMS.*.service.d; do
  [ -d "$d" ] || continue
  for f in "$d"/*.conf; do
    [ -f "$f" ] || continue
    if ! grep -qm1 -E '^[[:space:]]*\[' "$f" 2>/dev/null; then
      echo "BADCONF|$(basename "$d")|$(basename "$f")|$(head -1 "$f" | tr -d '\r' | cut -c1-40)"
    fi
  done
done
echo "AUDITDONE|$(ls -d /etc/systemd/system/actions.runner.paulwy-TOPEMS.*.service.d 2>/dev/null | wc -l)"
"""


def run_remote(kind, target, distro, script):
    if script and script is not CHECK:
        # 2026-12-25：支持传入任意远端 bash 脚本（drop-in 体检走这条路）
        s = script
    else:
        s = CHECK.replace("__PFX__", PFX).replace("__SAMPLE__", str(CPU_SAMPLE_SEC)) \
            .replace("__CW_DIR__", CPUWIN_DIR)
    if kind == "local":
        # 脚本本身就跑在 WS04 的 WSL 里，直接本地 bash，别绕过 wsl.exe
        cmd = ["bash", "-s"]
        return subprocess.run(cmd, input=s, capture_output=True, text=True, timeout=180)
    if kind == "wsl":
        inner = '"C:\\Program Files\\WSL\\wsl.exe" -d %s -u root -- bash -s' % distro
        cmd = ["ssh", "-i", "/home/tykj/.ssh/id_ws_pool", "-o", "StrictHostKeyChecking=no",
               "-o", "ConnectTimeout=15", target, inner]
        return subprocess.run(cmd, input=s, capture_output=True, text=True, timeout=180)
    if kind == "pspw":
        # 钥匙优先、口令回落（2026-12-29）：这四台授权面都含 ws-pool，常态走公钥；
        # 裸 wsl.exe 在其默认 shell 里不可用，所以 inner 仍用 wsl.exe 全路径。
        inner = '"C:\\Program Files\\WSL\\wsl.exe" -d %s -u root -- bash -s' % distro
        r = _keyfirst_pw(inner, target, s.encode(), 180)
        return subprocess.CompletedProcess(
            ["ssh", target], r.returncode,
            (r.stdout or b"").decode("utf-8", "replace"),
            (r.stderr or b"").decode("utf-8", "replace"))
    # ps: Windows 宿主，SSH 进 Windows 后拉起 WSL，脚本走 stdin
    # （旧做法把脚本 base64 塞进 powershell -EncodedCommand，脚本变长后超 8191 命令行上限即失败）
    inner = 'wsl.exe -d %s -u root -- bash -s' % distro
    cmd = ["ssh", "-i", SSH_KEY, "-o", "StrictHostKeyChecking=no", "-o", "BatchMode=yes",
           "-o", "ConnectTimeout=15", target, inner]
    r = subprocess.run(cmd, input=s.encode(), capture_output=True, timeout=180)
    if r.returncode == 255 and b"Permission denied" in (r.stderr or b""):
        # 该机还没装公钥（WS06/WS08）：回退密码认证
        fb = ["sshpass", "-p", SSH_PW, "ssh", "-o", "StrictHostKeyChecking=no",
              "-o", "PreferredAuthentications=password", "-o", "ConnectTimeout=15",
              target, inner]
        r = subprocess.run(fb, input=s.encode(), capture_output=True, timeout=180)
    return subprocess.CompletedProcess(
        cmd, r.returncode,
        (r.stdout or b"").decode("utf-8", "replace"),
        (r.stderr or b"").decode("utf-8", "replace"))


# 2026-12-24 新增：宿主侧 WSL 会话资源探针。
# 走「SSH 进 Windows 跑 powershell」这条通道，不依赖 WSL 内层能不能开会话，
# 所以恰好能在「内层已经 WSAENOBUFS」时给出诊断数据（此前只能报盲区）。
# 判据来自 12-24 WS07 事故：662 个 root `sleep 999999` 常驻会话 + 333 个 wslhost
# 残留把会话缓冲区吃光，新会话一律 WSAENOBUFS(10055)；分批杀掉后立即恢复。
HOST_SESS_PS = (
    "$hl=@(Get-Process wslhost -ErrorAction SilentlyContinue).Count;"
    "$sl=@(Get-CimInstance Win32_Process -Filter \"Name='wsl.exe'\" -ErrorAction SilentlyContinue |"
    " Where-Object {$_.CommandLine -match 'sleep (999999|infinity)'}).Count;"
    "$sv=(Get-Process wslservice -ErrorAction SilentlyContinue).HandleCount;"
    "\"SESSION wslhost=$hl sleepers=$sl svc_handles=$sv\""
)
SESS_B64 = base64.b64encode(HOST_SESS_PS.encode("utf-16-le")).decode()


def host_session(kind, target):
    """在 Windows 宿主侧数 WSL 会话残留。返回 dict 或 None（取不到就写未取到）。"""
    tail = "powershell.exe -NoProfile -NonInteractive -EncodedCommand " + SESS_B64
    if kind == "local":
        # WS04 的 WSL 设了 appendWindowsPath=false，PATH 里没有 powershell.exe，必须走绝对路径
        _ps = "/mnt/c/Windows/System32/WindowsPowerShell/v1.0/powershell.exe"
        cmd = [_ps if os.path.exists(_ps) else "powershell.exe",
               "-NoProfile", "-NonInteractive", "-EncodedCommand", SESS_B64]
    elif kind == "pspw":
        # 钥匙优先、口令回落（同 run_remote）
        try:
            r = _keyfirst_pw(tail, target, None, 40)
        except Exception:
            return None
        cmd = ["ssh", target]
    else:
        cmd = ["ssh", "-i", SSH_KEY, "-o", "StrictHostKeyChecking=no", "-o", "BatchMode=yes",
               "-o", "ConnectTimeout=10", target, tail]
    if kind != "pspw":
        try:
            r = subprocess.run(cmd, capture_output=True, timeout=25)
        except Exception:
            return None
    out = (r.stdout or b"").decode("utf-8", "replace") if isinstance(r.stdout, bytes) else (r.stdout or "")
    m = re.search(r"SESSION wslhost=(\d+) sleepers=(\d+) svc_handles=(\d+)", out)
    if not m:
        return None
    return {"wslhost": int(m.group(1)), "sleepers": int(m.group(2)), "svc": int(m.group(3))}



# WSL 数据盘探针（Windows 宿主侧，2026-12-31 新增）。
# 路径不硬编码：WS10 是 C:\\WSL\\Ubuntu，其他台各不相同，统一从 Lxss 注册表按发行版
# BasePath 拼 ext4.vhdx；稀疏标志用 FileAttributes.SparseFile 判，不解析本地化的 fsutil 文案。
VHDX_PS = (
    "$vol=Get-Volume -DriveLetter C -ErrorAction SilentlyContinue;"
    "if($vol){$cf=$vol.SizeRemaining;$ct=$vol.Size}else{"
    "$pd=Get-PSDrive C -ErrorAction SilentlyContinue;$cf=$pd.Free;$ct=$pd.Free+$pd.Used};"
    "foreach($k in @(Get-ChildItem 'HKCU:\\Software\\Microsoft\\Windows\\CurrentVersion\\Lxss'"
    " -ErrorAction SilentlyContinue)){"
    "$p=Get-ItemProperty $k.PSPath -ErrorAction SilentlyContinue;"
    "if(-not $p.BasePath){continue};"
    "$v=Join-Path $p.BasePath 'ext4.vhdx';"
    "$dl=Split-Path $p.BasePath -Qualifier;"
    "if($dl){$dl=$dl.TrimEnd(':')}else{$dl='C'};"
    "if(-not (Test-Path -LiteralPath $v)){continue};"
    "$fi=Get-Item -LiteralPath $v;"
    "$at=[System.IO.File]::GetAttributes($v);"
    "$sp=0;if(($at -band [System.IO.FileAttributes]::SparseFile) -ne 0){$sp=1};"
    "$dq=Get-Volume -DriveLetter $dl -ErrorAction SilentlyContinue;"
    "if($dq){$vf=$dq.SizeRemaining;$vt=$dq.Size}else{"
    "$dp=Get-PSDrive $dl -ErrorAction SilentlyContinue;$vf=$dp.Free;$vt=$dp.Free+$dp.Used};"
    "'VHDX '+$p.DistributionName+' len='+$fi.Length+' drive='+$dl+' vfree='+$vf+' vtot='+$vt+' cfree='+$cf+' ctot='+$ct+' sparse='+$sp}"
)
VHDX_B64 = base64.b64encode(VHDX_PS.encode("utf-16-le")).decode()


def host_vhdx(kind, target, distro):
    """取宿主 Windows 侧 ext4.vhdx 逻辑大小 + C: 可用/总量 + 稀疏标志。

    取不到返回 None（调用方写「未取到」，不判异常）。多发行版宿主按传入的 distro 选行。
    """
    tail = "powershell.exe -NoProfile -NonInteractive -EncodedCommand " + VHDX_B64
    try:
        if kind == "local":
            _ps = "/mnt/c/Windows/System32/WindowsPowerShell/v1.0/powershell.exe"
            cmd = [_ps if os.path.exists(_ps) else "powershell.exe",
                   "-NoProfile", "-NonInteractive", "-EncodedCommand", VHDX_B64]
            r = subprocess.run(cmd, capture_output=True, timeout=45)
        elif kind == "pspw":
            r = _keyfirst_pw(tail, target, None, 45)
        else:
            cmd = ["ssh", "-i", SSH_KEY, "-o", "StrictHostKeyChecking=no", "-o", "BatchMode=yes",
                   "-o", "ConnectTimeout=10", target, tail]
            r = subprocess.run(cmd, capture_output=True, timeout=45)
    except Exception:
        return None
    out = (r.stdout or b"").decode("utf-8", "replace") if isinstance(r.stdout, bytes) else (r.stdout or "")
    got = []
    for m in re.finditer(r"VHDX (\S+) len=(\d+) drive=(\S) vfree=(\d+) vtot=(\d+)"
                         r" cfree=(\d+) ctot=(\d+) sparse=(\d)", out):
        got.append({"distro": m.group(1), "len": int(m.group(2)), "drive": m.group(3),
                    "vfree": int(m.group(4)), "vtot": int(m.group(5)),
                    "cfree": int(m.group(6)), "ctot": int(m.group(7)),
                    "sparse": m.group(8) == "1"})
    if not got:
        return None
    for d in got:
        if d["distro"] == distro:
            return d
    return got[0]


def fix_local(kind, target, distro, unit_short):
    """对单台做 start / restart。返回 (ok, msg)。"""
    script = "u=%s%s\n" % (PFX, unit_short)
    script += """
act=$(systemctl is-active "$u" 2>/dev/null)
command -v systemctl >/dev/null || { echo "no systemd"; exit 1; }
if [ "$act" != "active" ]; then
  systemctl reset-failed "$u" 2>/dev/null
  systemctl start "$u" && echo "STARTED" || echo "START_FAIL"
  exit 0
fi
procs=/sys/fs/cgroup/system.slice/$u.service/cgroup.procs
ls=0; ww=0
for p in $(cat "$procs" 2>/dev/null); do
  c=$(tr '\\0' ' ' < /proc/$p/cmdline 2>/dev/null)
  case "$c" in
    *Runner.Listener*) ls=$((ls+1));;
    *Runner.Worker*)   ww=$((ww+1));;
  esac
done
if [ "$ls" -gt 1 ] && [ "$ww" -eq 0 ]; then
  systemctl restart "$u" && echo "RESTARTED" || echo "RESTART_FAIL"
elif [ "$ls" -gt 1 ] && [ "$ww" -ge 1 ]; then
  echo "BUSY_ORPHAN ls=$ls ww=$ww"
else
  echo "NOOP"
fi
"""
    if kind == "local":
        cmd = ["bash", "-s"]
        r = subprocess.run(cmd, input=script, capture_output=True, text=True, timeout=120)
    elif kind == "wsl":
        inner = '"C:\\Program Files\\WSL\\wsl.exe" -d %s -u root -- bash -s' % distro
        cmd = ["ssh", "-i", "/home/tykj/.ssh/id_ws_pool", "-o", "StrictHostKeyChecking=no",
               "-o", "ConnectTimeout=15", target, inner]
        r = subprocess.run(cmd, input=script, capture_output=True, text=True, timeout=120)
    elif kind == "pspw":
        # 钥匙优先、口令回落（同 run_remote）
        inner = '"C:\\Program Files\\WSL\\wsl.exe" -d %s -u root -- bash -s' % distro
        r = _keyfirst_pw(inner, target, script.encode(), 120)
        r = subprocess.CompletedProcess(
            ["ssh", target], r.returncode,
            (r.stdout or b"").decode("utf-8", "replace"),
            (r.stderr or b"").decode("utf-8", "replace"))
    else:
        inner = 'wsl.exe -d %s -u root -- bash -s' % distro
        cmd = ["ssh", "-i", SSH_KEY, "-o", "StrictHostKeyChecking=no", "-o", "BatchMode=yes",
               "-o", "ConnectTimeout=15", target, inner]
        r = subprocess.run(cmd, input=script.encode(), capture_output=True, timeout=120)
        if r.returncode == 255 and b"Permission denied" in (r.stderr or b""):
            # 该机还没装公钥：回退密码认证
            fb = ["sshpass", "-p", SSH_PW, "ssh", "-o", "StrictHostKeyChecking=no",
                  "-o", "PreferredAuthentications=password", "-o", "ConnectTimeout=15",
                  target, inner]
            r = subprocess.run(fb, input=script.encode(), capture_output=True, timeout=120)
    if isinstance(r.stdout, bytes):
        r = subprocess.CompletedProcess(cmd, r.returncode,
                                        r.stdout.decode("utf-8", "replace"),
                                        (r.stderr or b"").decode("utf-8", "replace"))
    out = (r.stdout or "").strip().splitlines()
    return (out[-1] if out else "EMPTY"), r.returncode


def _pull_runners(env):
    r = subprocess.run(
        ["/usr/local/bin/gh", "api", "repos/paulwy/TOPEMS/actions/runners?per_page=100"],
        capture_output=True, text=True, env=env, timeout=90)
    try:
        return json.loads(r.stdout).get("runners", [])
    except Exception:
        return []


_TOKEN_CACHE = {"v": None}
GH_HOSTS_YML = "/home/tykj/.config/gh/hosts.yml"


def _gh_token(user="paulwy"):
    """取 GitHub token：优先直读 gh 的 hosts.yml（纯本地、毫秒级、无子进程无网络），
    读不到再退回 gh auth token，并把超时从 60s 收到 20s，避免 gh 偶发挂死拖垮整轮巡检。"""
    if _TOKEN_CACHE["v"]:
        return _TOKEN_CACHE["v"]
    tok = ""
    try:
        import yaml
        with open(GH_HOSTS_YML, "r", encoding="utf-8") as f:
            cfg = yaml.safe_load(f) or {}
        host = cfg.get("github.com") or {}
        users = host.get("users") or {}
        tok = ((users.get(user) or {}).get("oauth_token") or "").strip()
        if not tok and (host.get("user") or "") == user:
            tok = (host.get("oauth_token") or "").strip()
    except Exception:
        tok = ""
    if not tok:
        try:
            tok = subprocess.run(
                ["sudo", "-u", "tykj", "-H", "/usr/local/bin/gh", "auth", "token", "--user", user],
                capture_output=True, text=True, timeout=20).stdout.strip()
        except Exception:
            tok = ""
    if tok:
        _TOKEN_CACHE["v"] = tok
    return tok or None


OFFLINE_RECHECK = 3      # 连续采样次数（含首次）
OFFLINE_INTERVAL = 20    # 采样间隔秒


def check_labels():
    """GitHub 侧标签基线 + 在线状态。
    非 online 的 runner 连续 3 次、每次间隔 20 秒采样确认（约 40 秒窗口），
    只有「一直非 online」才算真离线；其中 busy=True 的归入瞬态（worker 仍在跑 job，
    只是 listener 到 broker 的会话抖动），busy=False 的才算需要关注的真离线。
    返回 ((缺 io 列表, 真空闲离线列表, 瞬态离线(有 job)列表, 总数, 全部名单), None)。"""
    tok = _gh_token()
    if not tok:
        return None, "取 token 失败（直读 hosts.yml 与 gh 兜底均无结果）"
    env = dict(os.environ)
    env["GH_TOKEN"] = tok
    rs = _pull_runners(env)
    if not rs:
        return None, "runners API 返回空"
    cand = {x["name"] for x in rs if x["status"] != "online"}
    if cand:
        for _ in range(OFFLINE_RECHECK - 1):
            time.sleep(OFFLINE_INTERVAL)
            rs2 = _pull_runners(env) or rs
            cand &= {x["name"] for x in rs2 if x["status"] != "online"}
            rs = rs2
            if not cand:
                break
    busy = {x["name"]: bool(x.get("busy")) for x in rs}
    off_idle = sorted(n for n in cand if not busy.get(n))
    off_transient = sorted(n for n in cand if busy.get(n))
    # 2026-12-23 标签按核密度分层：heavy 机不要求 io，但每台必须带 topems-ci 且至少一个工作类型标签
    # 2026-12-28 判据补 spec：政策明列 ws03-07 为 spec-only 机，原判据缺 spec 导致每轮固定假异常
    _TYPES = {"io", "db", "heavy", "rust", "spec", "tail"} | {"lane-%d" % i for i in range(1, 17)}
    missing = [x["name"] for x in rs
               if "topems-ci" not in [l["name"] for l in x["labels"]]
               or not (_TYPES & {l["name"] for l in x["labels"]})]
    return (missing, off_idle, off_transient, len(rs), [x["name"] for x in rs]), None


def _gh_env():
    tok = _gh_token()
    if not tok:
        return None
    env = dict(os.environ)
    env["GH_TOKEN"] = tok
    return env


def _gh(path, env):
    r = subprocess.run(["/usr/local/bin/gh", "api", path],
                       capture_output=True, text=True, env=env, timeout=90)
    try:
        return json.loads(r.stdout)
    except Exception:
        return {}


def _utc(s):
    return datetime.datetime.strptime(s, "%Y-%m-%dT%H:%M:%SZ").replace(tzinfo=datetime.timezone.utc)


def check_checkout(env):
    """近 1 小时内 ok，checkout 步骤失败的 job 数达阈值则告警。
    checkout 失败与代码无关，通常是宿主网络出口 / WSL NAT 会话压力（16 台共享一个出口的典型症状）。
    返回 (告警文本或 None, 说明文本)。"""
    if not env:
        return None, "GitHub 侧 checkout 检查跳过：无 token"
    runs = _gh("repos/paulwy/TOPEMS/actions/workflows/%s/runs?status=completed&per_page=20" % CI_WF,
               env).get("workflow_runs", [])
    if not runs:
        return None, "GitHub 侧 checkout 检查跳过：未取到 run 列表"
    cutoff = datetime.datetime.now(datetime.timezone.utc) - datetime.timedelta(minutes=CO_WINDOW_MIN)
    recent = [r for r in runs
              if r.get("conclusion") == "failure" and r.get("updated_at") and _utc(r["updated_at"]) >= cutoff]
    if not recent:
        return None, "GitHub 侧近 %d 分钟无失败 run" % CO_WINDOW_MIN
    total = 0
    hosts = {}
    for r in recent[:8]:
        for jb in _gh("repos/paulwy/TOPEMS/actions/runs/%d/jobs?per_page=100" % r["id"], env).get("jobs", []):
            if jb.get("conclusion") != "failure":
                continue
            bad = [s for s in (jb.get("steps") or [])
                   if s.get("conclusion") == "failure"
                   and any(k in (s.get("name") or "").lower()
                           for k in ("checkout", "initialize containers", "set up job"))]
            if not bad:
                continue
            total += 1
            rn = jb.get("runner_name") or "unassigned"
            if "ws10" in rn:
                h = "WS10"
            elif "ws03" in rn:
                h = "WS03"
            elif "ws07" in rn:
                h = "WS07"
            elif "ws04-" in rn or "win-" in rn:
                h = "WS04"
            else:
                h = rn
            hosts[h] = hosts.get(h, 0) + 1
    if total < CO_THRESHOLD:
        return None, "GitHub 侧近 %d 分钟 checkout 失败 %d 个（阈值 %d）" % (CO_WINDOW_MIN, total, CO_THRESHOLD)
    detail = ' '.join("%s×%d" % kv for kv in sorted(hosts.items(), key=lambda x: -x[1]))
    return ("近 %d 分钟 %d 个 job 卡在 checkout/容器初始化/建 job（%s），疑似该宿主网络出口/NAT 会话压力，非代码问题"
            % (CO_WINDOW_MIN, total, detail)), \
           "GitHub 侧近 %d 分钟 checkout 失败 %d 个（%s）" % (CO_WINDOW_MIN, total, detail)


QUEUE_OLDEST_MIN = 90   # 最久一条排队 run 已等这么多分钟、且空闲 runner 为 0 → 判派发侧淤积
QUEUE_DEEP = 40         # 排队条数达到这个量级时，即使还没超时也要在正文里点名


def check_queue(env):
    """GitHub 侧排队深度（2027-01-01 补：此前完全没有这个维度）。

    为什么要有：fleet 巡检只看 unit / 适配器 / 宿主盘这些**本机侧**事实，30 台全忙、队列积压几十条时
    它照样报「全部正常」；而当轮两个 PR 的 CI 都排队近 40 分钟才起来，从巡检报告里看不出来。

    取三条事实：① 排队 run 条数与最久等待时长；② 本池在跑 / 空闲台数；③ 最老那条 run 里仍在
    queued 的 job 的标签（直接回答「卡在哪个池」，避免按 runs-on 猜）。
    判定：最久等待 >= QUEUE_OLDEST_MIN 且空闲 0 台 → 派发侧淤积。措辞上明确它**不是**宿主 unit
    故障，避免被当成「又要重启 runner」。
    返回 (problem 文本或 None, note 文本)。"""
    if not env:
        return None, "GitHub 侧队列检查跳过：无 token"
    rs = _pull_runners(env)
    if not rs:
        return None, "GitHub 侧队列检查跳过：runners API 返回空"
    idle_n = sum(1 for x in rs if not x.get("busy"))
    busy_n = len(rs) - idle_n
    q = _gh("repos/paulwy/TOPEMS/actions/runs?status=queued&per_page=100", env).get("workflow_runs", [])
    n = len(q)
    if not n:
        return None, "GitHub 队列：0 条排队，本池在跑 %d / 空闲 %d 台" % (busy_n, idle_n)
    ts = [r.get("created_at") for r in q if r.get("created_at")]
    oldest = min(q, key=lambda r: r.get("created_at") or "9999")
    waited = 0
    if ts:
        waited = int((datetime.datetime.now(datetime.timezone.utc) - _utc(min(ts))).total_seconds() / 60)
    labs = ""
    try:
        jbs = _gh("repos/paulwy/TOPEMS/actions/runs/%d/jobs?per_page=100" % oldest["id"],
                  env).get("jobs", [])
        cnt = {}
        for jb in jbs:
            if jb.get("status") != "queued":
                continue
            key = ",".join(jb.get("labels") or []) or "-"
            cnt[key] = cnt.get(key, 0) + 1
        labs = " ".join("%s×%d" % kv for kv in sorted(cnt.items(), key=lambda x: -x[1])[:3])
    except Exception:
        labs = ""
    head = ("GitHub 队列：排队 %d 条，本池在跑 %d / 空闲 %d 台，最久一条已等 %d 分钟（%s · %s）"
            % (n, busy_n, idle_n, waited, oldest.get("name") or "?", oldest.get("head_branch") or "-"))
    if labs:
        head += "，该 run 内仍在排队的 job 标签 %s" % labs
    if waited >= QUEUE_OLDEST_MIN and idle_n == 0:
        return ("GitHub 侧队列淤积：排队 %d 条、最久已等 %d 分钟（阈值 %d 分钟）、空闲 runner 0 台%s"
                " —— 派发侧排队（长跑 job 占满池子或该标签无匹配宿主），不是宿主 unit/适配器故障，"
                "别按「重启 runner」处理" % (n, waited, QUEUE_OLDEST_MIN,
                                            ("；卡在 %s" % labs) if labs else "")), head
    return None, head


# 正在做 WSL vhdx compact 的宿主：只登记 lock 文件路径，SSH 目标地址运行时按宿主名解析，
# 不再硬编码 100 段（#2600 CR：130 段 DHCP 漂移后写死地址会让守卫连不上、except 吞掉恒 None）。
COMPACT_LOCK = {"WS07": r"C:\ProgramData\RunnerMonitor\compact.lock"}
# compact 守卫的兜底目标（HOST_FALLBACK / HOSTS 都缺失时才用）
_COMPACT_FALLBACK_TGT = "admin@192.168.100.107"


def _compact_target(nm):
    """解析 compact 守卫的 SSH 目标：HOST_FALLBACK（已优先取 host-ip.tsv 的 _IPMAP）优先，
    其次 HOSTS 登记的目标，最后退回常量兜底。"""
    fb = HOST_FALLBACK.get(nm)
    if fb:
        return fb[0]
    for _hn, _kind, _distro, target in HOSTS:
        if _hn == nm and target:
            return target
    return _COMPACT_FALLBACK_TGT


def _compacting():
    """返回 (正在 compact 的宿主名, 探测备注列表)。
    守卫探测失败（连不上/异常/非零退出）不再静默吞掉：备注透出，避免保护层失效被当成"无 compact"。
    """
    notes = []
    for nm, lk in COMPACT_LOCK.items():
        tgt = _compact_target(nm)
        try:
            r = subprocess.run(["ssh", "-i", "/home/tykj/.ssh/id_ws_pool", "-o",
                                "StrictHostKeyChecking=no", "-o", "BatchMode=yes",
                                "-o", "ConnectTimeout=10", tgt, "cmd /c if exist %s echo LOCK" % lk],
                               capture_output=True, text=True, timeout=40)
            if "LOCK" in (r.stdout or ""):
                return nm, notes
            if r.returncode != 0:
                notes.append("%s compact 守卫探测返回非零（rc=%s，目标 %s）：未确认为空闲，留意勿打断 compact"
                             % (nm, r.returncode, tgt))
        except Exception as e:
            notes.append("%s compact 守卫探测失败（目标 %s，%s）：保护层本轮未生效，勿误拉起其 WSL"
                         % (nm, tgt, e))
    return None, notes


def main():
    _fix_req = "--fix" in sys.argv
    # 只读模式（2026-12-22 用户要求）：禁止任何 runner 变更动作
    # start / restart / reset-failed 一律不执行，--fix 仅保留兼容不再生效
    do_fix = False
    if _fix_req:
        print("（只读模式：--fix 已禁用，仅采集与报告，不修改任何 runner）")
    rows, problems, notes, mentions, scc = [], [], [], [], {}
    _busy_host, _compact_notes = _compacting()
    if _busy_host:
        print("%s 正在压缩虚拟盘（compact.lock 存在），本轮跳过巡检，避免拉起 WSL 打断 diskpart。" % _busy_host)
        return 0
    notes.extend(_compact_notes)
    scc_cap = {}
    sch = {}
    wks, cpu1, cpu2, cpu3, cpu4 = {}, {}, {}, {}, {}
    cw = {}
    busy_u, dl_stuck = {}, []
    sccdown = {}
    scc_age = {}
    sdc = {}          # 宿主 -> (server_pid, 归属 cgroup, 已存活秒)
    sdcr = {}         # 宿主 -> (旧 pid, 旧存活秒, 新 pid)：本轮 server 换任
    qdupa = {}        # 宿主 -> [(lane, 运行时 CPUQuota, drop-in CPUQuota)]
    thrw = {}         # (宿主, lane) -> dict(span, nthr, tusec, usec)
    ghowner = {}
    vhdx = {}
    drift_state = {}
    xtra = {}
    host_err = {}
    for name, kind, distro, target in HOSTS:
        cands = [target] + [t for t in HOST_FALLBACK.get(name, []) if t]
        r, err = None, "未尝试"
        for t in cands:
            try:
                r = run_remote(kind, t, distro, CHECK)
            except Exception as e:
                err = "连接失败: %s" % e
                continue
            if r.returncode == 0 or r.stdout.strip():
                if t != target:
                    notes.append("%s 主账号 %s 不可用，已回退 %s 采集"
                                 % (name, target.split("@")[0], t.split("@")[0]))
                target = t
                break
            err = "采集失败 rc=%s %s" % (r.returncode, _err(r.stderr))
        if r is None or (r.returncode != 0 and not r.stdout.strip()):
            host_err[name] = err
            problems.append("%s %s" % (name, err))
            continue
        _vx = host_vhdx(kind, target, distro)
        if _vx:
            vhdx[name] = _vx
        for line in (r.stdout or "").splitlines():
            if line.startswith("ROW|"):
                _, short, act, nr, ls, ww = line.split("|")
                rows.append(dict(host=name, kind=kind, distro=distro, target=target,
                                 unit=short, active=act, nrestarts=int(nr),
                                 listeners=int(ls), workers=int(ww)))
            elif line.startswith("WK|"):
                _, short, _pid, et = line.split("|")
                try:
                    wks[(name, short)] = int(et)
                except ValueError:
                    pass
            elif line.startswith("U1|"):
                _, short, us = line.split("|")
                try:
                    cpu1[(name, short)] = int(us)
                except ValueError:
                    pass
            elif line.startswith("U2|"):
                _, short, us = line.split("|")
                try:
                    cpu2[(name, short)] = int(us)
                except ValueError:
                    pass
            elif line.startswith("U3|"):
                _, short, us = line.split("|")
                try:
                    cpu3[(name, short)] = int(us)
                except ValueError:
                    pass
            elif line.startswith("U4|"):
                _, short, us = line.split("|")
                try:
                    cpu4[(name, short)] = int(us)
                except ValueError:
                    pass
            elif line.startswith("CWU|"):
                _p = line.split("|")
                try:
                    cw[(name, _p[1])] = dict(el=int(_p[2]), span=int(_p[3]),
                                              usec=int(_p[4]), quota=(_p[5].strip() if len(_p) > 5 else ""))
                except (IndexError, ValueError):
                    pass
            elif line.startswith("BUSY|"):
                _, short, b = line.split("|")
                busy_u[(name, short)] = (b == "1")
            elif line.startswith("XTRA|"):
                # 2026-12-26：非 topems- 前缀的常驻单元，只做活性取证
                _p = line.split("|")
                if len(_p) >= 4:
                    try:
                        _nr = int(_p[3] or 0)
                    except ValueError:
                        _nr = 0
                    xtra[(name, _p[1])] = (_p[2] or "unknown", _nr)
            elif line.startswith("DL|"):
                parts = line.split("|", 4)
                if len(parts) == 5:
                    dl_stuck.append((name, parts[1], int(parts[3]), parts[4]))
            elif line.startswith("GHOWN|"):
                _p = line.split("|")
                if len(_p) >= 3:
                    ghowner[name] = (_p[1] or "-", _p[2] or "-")
            elif line.startswith("DRIFT|"):
                _body = line.split("|", 1)[1].strip() if "|" in line else ""
                drift_state[name] = _body
                if not _body:
                    notes.append("%s systemd-drift 无状态文件（runner-health 未跑过或 script 缺失）" % name)
                elif "status=bad" in _body:
                    problems.append("%s systemd 漂移：%s" % (name, _body))
            elif line.startswith("DISK|"):
                _, use, avail = line.split("|")
                notes.append("%s 根盘 %s%% 余 %sKB" % (name, use, avail))
            elif line.startswith("MP|"):
                _, mp, use, avail = line.split("|")
                notes.append("%s %s %s%% 余 %sKB" % (name, mp, use, avail))
                # 2026-12-30 owner 拍板（issue #2547）：数据盘 85-89% 单列「点名」档，
                # 只记录不动手；>=90% 仍是异常。root 盘不走本判据（保持原口径）。
                if int(use) >= 90:
                    problems.append("%s %s 使用率 %s%%（余 %sKB），接近写满" % (name, mp, use, avail))
                elif int(use) >= 85:
                    mentions.append("%s %s %s%% 余 %sKB" % (name, mp, use, avail))
            elif line.startswith("KEEPALIVE|"):
                if line.split("|")[1] == "0":
                    problems.append("%s WSL 保活进程缺失（实例随时可能被终止）" % name)
            elif line.startswith("SCCDOWN|"):
                try:
                    sccdown[name] = int(line.split("|")[1])
                except ValueError:
                    pass
            elif line.startswith("SCC|"):
                _p = line.split("|")
                _, home_mb, gh_mb = _p[0], _p[1], _p[2]
                try:
                    scc_age[name] = int(_p[3])
                except (IndexError, ValueError):
                    pass
                for label, v in (("~/.cache", home_mb), ("/opt/gh", gh_mb)):
                    if v.strip():
                        try:
                            scc.setdefault(name, []).append((label, int(v)))
                        except ValueError:
                            pass
            elif line.startswith("SDC|"):
                _p = line.split("|")
                if len(_p) >= 4:
                    sdc[name] = (_p[1], _p[2], _p[3])
            elif line.startswith("SDCR|"):
                _p = line.split("|")
                if len(_p) >= 4:
                    sdcr[name] = (_p[1], _p[2], _p[3])
            elif line.startswith("QDUPA|"):
                _p = line.split("|")
                if len(_p) >= 4 and _p[1]:
                    qdupa.setdefault(name, []).append((_p[1], _p[2], _p[3]))
            elif line.startswith("THRW|"):
                _p = line.split("|")
                try:
                    thrw[(name, _p[1])] = dict(span=int(_p[2]), nthr=int(_p[3]),
                                               tusec=int(_p[4]),
                                               usec=int(_p[5]) if len(_p) > 5 else 0)
                except (IndexError, ValueError):
                    pass
            elif line.startswith("SCH|"):
                _v = line.split("|")[1:]
                if len(_v) >= 4:
                    sch[name] = _v
                # 第 4 列是 show-stats 的 Max cache size（原样带出，如 "120 GiB"）
                _cap_mb = _size_to_mb(_v[3]) if len(_v) > 3 else None
                if _cap_mb:
                    scc_cap[name] = _cap_mb
                else:
                    # 2026-12-29（#2521 建议②）：两种情况口径分开——列数不足才是「行被截断」；
                    # 列齐但 Max cache size 解析不了（server 未在跑时为 `-`）是「上限未取到，用兜底」。
                    # 旧文案把两者都写成「列不足（4/4）」，且占位符 3 个只给了 2 个参数，
                    # 一旦命中会 TypeError 打挂整轮巡检。
                    if len(_v) < 4:
                        notes.append("%s sccache 命中率采样行被截断（%d/6 列）：%s"
                                     % (name, len(_v), line))
                    else:
                        notes.append("%s sccache 上限未取到（show-stats Max cache size=%r），按兜底 %dG 判定"
                                     % (name, _v[3], SCCACHE_CAP_BY_HOST.get(name, SCCACHE_CAP_MB) // 1024))

    # systemd 漂移自检汇总：每台 runner-health（5 分钟）本地跑 systemd-drift.sh --local 写 state
    if drift_state:
        _ok_n = sum(1 for _v in drift_state.values() if "status=ok" in _v)
        _files = 0
        for _v in drift_state.values():
            for _kv in _v.split():
                if _kv.startswith("ok="):
                    try:
                        _files += int(_kv.split("=", 1)[1])
                    except ValueError:
                        pass
        notes.append("systemd 漂移自检 %d/%d 台 status=ok（合计 %d 个文件指纹一致）"
                     % (_ok_n, len(drift_state), _files))

    # 判定
    for r in rows:
        if r["active"] != "active":
            problems.append("%s %s 未运行(%s)" % (r["host"], r["unit"], r["active"]))
        elif r["listeners"] == 0:
            problems.append("%s %s 无 Listener" % (r["host"], r["unit"]))
        elif r["listeners"] > 1 and r["workers"] == 0:
            problems.append("%s %s 孤儿 Listener ×%d（无 worker）" % (r["host"], r["unit"], r["listeners"]))
        elif r["listeners"] > 1 and r["workers"] >= 1:
            problems.append("%s %s Listener ×%d 且有 worker 在跑（只告警）" % (r["host"], r["unit"], r["listeners"]))
        if r["nrestarts"] > 0:
            notes.append("%s %s NRestarts=%d" % (r["host"], r["unit"], r["nrestarts"]))

    # 非 topems- 前缀常驻单元：不 active 就是真问题（这类单元没有 timer 兜底，
    # 挂了不会自己回来，且此前完全没人看）
    if xtra:
        _xbad = [(h, u, a, n) for (h, u), (a, n) in sorted(xtra.items()) if a != "active"]
        for h, u, a, n in _xbad:
            problems.append("%s 常驻单元 %s 未运行(%s, NRestarts=%d)" % (h, u, a, n))
        if not _xbad:
            notes.append("非 topems- 前缀常驻单元 %d 个均 active（%s）"
                         % (len(xtra), " ".join(sorted({u for (_h, u) in xtra}))))

    # /opt/gh 属主：sccache 以 tykj 运行，目录若被改成 root 所有会无法建 preprocessor/ 直接编译失败
    for h, (o1, o2) in sorted(ghowner.items()):
        if o1 not in ("tykj", "-"):
            problems.append("%s /opt/gh 属主 %s（应为 tykj：sccache 无法建 preprocessor 目录，Rust 编译直接失败）" % (h, o1))
        elif o2 not in ("tykj",):
            problems.append("%s /opt/gh/preprocessor 属主 %s（应为 tykj）" % (h, o2))

    # sccache 水位：缓存写满会开始淘汰旧分片，编译命中率随之掉下来
    for h, n in sorted(sccdown.items()):
        if n >= 3:
            problems.append("%s 近 70 分钟 sccache server 掉线 %d 次（编译退化为本地，Rust 构建会被拉长）"
                            % (h, n))
        else:
            notes.append("%s sccache 掉线 %d 次（70 分钟内，可观察）" % (h, n))

    for h, items in sorted(scc.items()):
        for label, mb in items:
            cap = scc_cap.get(h) or SCCACHE_CAP_BY_HOST.get(h, SCCACHE_CAP_MB)
            pct = mb * 100.0 / cap
            _age = scc_age.get(h, -1)
            _tag = "" if _age < 60 else ("（%.0f 小时前采样）" % (_age / 60.0) if _age > 0 else "")
            notes.append("%s sccache(%s) %.1fG / %.0fG%s" % (h, label, mb / 1024.0, cap / 1024.0, _tag))
            # 陈旧采样（>60 分钟）不判异常：缓存可能已被回收/重写，误报过一次
            if pct >= SCCACHE_OVERSHOOT and (_age < 0 or _age < 60):
                problems.append("%s sccache(%s) 已用 %.1fG，超出配置上限 %.0fG 的 %.0f%%"
                                "（目录超上限：旧路径残留或上限被改小，需查 sccache --show-stats）"
                                % (h, label, mb / 1024.0, cap / 1024.0, pct))
            elif pct >= SCCACHE_AT_MAX_PCT:
                notes.append("%s sccache(%s) 已到配置上限（%.0f%%，sccache 稳态淘汰，命中率未掉即正常）"
                             % (h, label, pct))

    # sccache 命中率（2026-12-29 拍板）：<95% 连续 3 轮 -> 建议扩该台上限（只升不降）
    if sch:
        # 2026-12-31 修法 C：主路径 /var/lib/topems（非粘滞，绕开 fs.protected_regular），
        # 旧路径 /var/tmp 只作只读回退（迁移期读一次，不再回写）。
        _hit_p = SCCACHE_HIT_STATE
        _hit_raw = {}
        _hit_src = None
        for _cand in (SCCACHE_HIT_STATE, SCCACHE_HIT_STATE_LEGACY):
            try:
                with open(_cand) as _fh:
                    _hit_raw = json.load(_fh)
                _hit_src = _cand
                break
            except Exception:
                continue
        # 基线可用性：读到的仍是旧路径、或 updated_at 超过阈值 -> 本轮按「窗口首轮」重建，
        # 不把断档期间累积的长窗口 Δ 当成一轮（否则修完首轮会给出假的高/低命中）。
        _hit_baseline_ok = False
        if _hit_src == SCCACHE_HIT_STATE:
            try:
                _bt = datetime.datetime.strptime(_hit_raw.get("updated_at", ""),
                                                 "%Y-%m-%dT%H:%M:%S")
                _age_h = (datetime.datetime.now() - _bt).total_seconds() / 3600.0
                _hit_baseline_ok = _age_h <= SCCACHE_HIT_STATE_STALE_H
            except Exception:
                _hit_baseline_ok = False
        # 2026-12-31：状态文件改存 {"count","hits","misses","rate"} 字典（窗口判据要基线计数）。
        # 兼容旧格式：纯 int 只当连续计数读，hits/misses 缺省 -> 本轮按「窗口首轮」处理。
        _hit_state = {}
        for _k, _kv in _hit_raw.items():
            if _k == "updated_at":
                continue
            if isinstance(_kv, dict):
                _hit_state[_k] = dict(_kv)
            elif isinstance(_kv, int):
                _hit_state[_k] = {"count": _kv}
        if not _hit_baseline_ok:
            _hit_state = {}
            notes.append("sccache 命中率状态基线不可用（%s 缺失/仅旧路径/时间戳超 %d 小时）："
                         "本轮按「窗口首轮」重建基线，不判连续轮次"
                         % (SCCACHE_HIT_STATE, SCCACHE_HIT_STATE_STALE_H))
        _hit_now = []
        def _use_pct(hname):
            """该台 sccache 缓存占用相对上限的百分比；无采样返回 None（2026-12-31 新增）。"""
            _cap = scc_cap.get(hname) or SCCACHE_CAP_BY_HOST.get(hname, SCCACHE_CAP_MB)
            if not _cap:
                return None
            _mx = 0.0
            for _lb, _mb in (scc.get(hname) or []):
                _mx = max(_mx, _mb * 100.0 / _cap)
            return _mx
        for h, _v in sorted(sch.items()):
            _hr = (_v[1].strip() if len(_v) > 1 else "")
            _prev = _hit_state.get(h, {})
            if not _hr or _hr == "-":
                _hit_state[h] = {"count": 0}  # 采不到即链断：不把断线前后的低命中拼成“连续 3 轮”
                notes.append("%s sccache 命中率未取到（server 未在跑，未拉起新 server；该台连续计数清零）" % h)
                continue
            try:
                _pv_cum = float(_hr)
            except ValueError:
                _hit_state[h] = {"count": 0}  # 同上：解析不了也算链条断开
                notes.append("%s sccache 命中率无法解析：%s（该台连续计数清零）" % (h, _hr))
                continue
            _ch = _cm = None
            if len(_v) > 5:
                try:
                    _ch, _cm = int(_v[4]), int(_v[5])
                except (TypeError, ValueError):
                    _ch = _cm = None
            # 2026-12-31：判定用窗口增量命中率，不用累计值 —— 累计值一旦被拉低会长期粘滞
            # （分母越滚越大、恢复极慢），代表不了「这一轮行为是否在变坏」。
            _pv = _pv_cum
            _tail = ""
            _ph, _pm = _prev.get("hits"), _prev.get("misses")
            if _ch is not None and _cm is not None and isinstance(_ph, int) and isinstance(_pm, int):
                _dh, _dm = _ch - _ph, _cm - _pm
                if _dh == 0 and _dm == 0:
                    _pv = float(_prev.get("rate", _pv_cum))
                    _tail = "，本窗口无新编译，沿用上轮判定"
                elif _dh >= 0 and _dm >= 0:
                    _pv = 100.0 * _dh / float(_dh + _dm)
                    _tail = "，窗口 Δhits=%d Δmisses=%d" % (_dh, _dm)
            else:
                _tail = "，窗口首轮（无上次计数，按累计值判定）"
            _hit_now.append("%s %.2f%%（累计 %.2f%%%s）" % (h, _pv, _pv_cum, _tail))
            _c = 0
            _reset = h in sdcr
            if _reset:
                # 2026-01-01：server 换任 = show-stats 计数归零，窗口 Δ 是把「换任前」和
                # 「换任后」两个计数空间相减，结果没有意义（可能是负也可能是假掉点）。
                # 本轮只作展示、不计连续轮次，等下一轮同一进程内再判。
                _tail += "，server 本轮换任，窗口增量作废（RESET）"
            if _pv < SCCACHE_HIT_MIN and _reset:
                notes.append("%s sccache 命中率 %.2f%%（累计 %.2f%%）< %.0f%%：server 本轮换任（RESET），"
                             "不计连续轮次、不判异常" % (h, _pv, _pv_cum, SCCACHE_HIT_MIN))
            elif _pv < SCCACHE_HIT_MIN:
                _c = int(_prev.get("count", 0)) + 1
                _upct = _use_pct(h)
                _fill_s = ("%.0f%%" % _upct) if _upct is not None else "未取到"
                if h in SCCACHE_HIT_ACCEPTED:
                    # owner 已知接受项：记账即可，不判异常、不再提议升值
                    notes.append("%s sccache 命中率 %.2f%%（累计 %.2f%%）< %.0f%%（连续 %d 轮）：%s"
                                 % (h, _pv, _pv_cum, SCCACHE_HIT_MIN, _c, SCCACHE_HIT_ACCEPTED[h]))
                elif _c < 3:
                    notes.append("%s sccache 命中率 %.2f%%（累计 %.2f%%）< %.0f%%（连续 %d 轮，到 3 轮判），"
                                 "缓存占用 %s"
                                 % (h, _pv, _pv_cum, SCCACHE_HIT_MIN, _c, _fill_s))
                elif _upct is not None and _upct < SCCACHE_HIT_EXPAND_MIN_PCT:
                    # 未触淘汰线：加额度对命中率没有因果作用，只按观察项记录
                    notes.append("%s sccache 命中率 %.2f%%（累计 %.2f%%）< %.0f%%（连续 %d 轮）："
                                 "缓存仅用 %s、未触淘汰线，扩容无收益，按观察项记录。"
                                 "处置方向查键差异 —— 各 lane 的 RUSTFLAGS / --all-targets 是否一致，"
                                 "以及手跑构建（如 st4.sh）是否缺 CARGO_INCREMENTAL=0"
                                 % (h, _pv, _pv_cum, SCCACHE_HIT_MIN, _c, _fill_s))
                else:
                    _capg = (scc_cap.get(h) or SCCACHE_CAP_BY_HOST.get(h, SCCACHE_CAP_MB)) / 1024.0
                    problems.append("%s sccache 命中率 %.2f%%（累计 %.2f%%）< %.0f%%（连续 %d 轮），"
                                    "且缓存已占 %.0f%%、确在淘汰：按 2026-12-29 拍板可扩该台上限（只升不降）。"
                                    "该台当前生效上限 %.0fG（取自 show-stats Max cache size）。"
                                    "处置：改该台 /etc/topems/sccache-guard.env 的 SCCACHE_GUARD_SIZE 后"
                                    "重启该台 sccache server（运行中的 server 不会按新上限起）；"
                                    "该 env 属宿主侧口径、不进清单（清单无 /etc/topems/*.env 行）；"
                                    "只有同时改 sccache-guard.sh 脚本默认值，才回填 "
                                    "systemd-manifest.tsv 第 74 行期望 sha 并复验 drift=0"
                                    % (h, _pv, _pv_cum, SCCACHE_HIT_MIN, _c, _upct, _capg))
            _hit_state[h] = {
                "count": _c,
                "hits": _ch if _ch is not None else _ph,
                "misses": _cm if _cm is not None else _pm,
                "rate": round(_pv, 2),
            }
        # 剔除已不在宿主清单里的陈旧键（退役/改名），免长期攒键
        _keep = {_h[0] for _h in HOSTS}
        for _k in [_k for _k in _hit_state if _k != "updated_at" and _k not in _keep]:
            del _hit_state[_k]
        _hit_state["updated_at"] = time.strftime("%Y-%m-%dT%H:%M:%S")
        try:
            _write_hit_state(_hit_p, _hit_state)
        except Exception as _we:
            # 2026-12-31：原来是静默 pass —— 写失败会让连续轮次永远停在旧值，3 轮判据形同失效。
            # 修法 C 已把路径挪到非粘滞的 /var/lib/topems 并改原子写；若仍失败就是真问题
            # （宿主侧目录权限被改、磁盘满、SELinux/AppArmor 拦），必须让漂移可见。
            notes.append("sccache 命中率状态文件写入失败（%s）：%s —— 连续轮次判据本轮不生效"
                         % (_hit_p, _we))
        if _hit_now:
            notes.append("sccache 命中率（阈值 %.0f%%，窗口增量/累计并列）：%s"
                         % (SCCACHE_HIT_MIN, "、".join(_hit_now)))

    # sccache server 归属（2026-01-01 新增）：一台宿主只有一个 server（127.0.0.1:4226），
    # 它代执行全机所有 lane 的编译，所以「它在谁的 cgroup 里」直接决定算力记在谁的配额上。
    # WS09 现场：server 落在 topems-ws09-04.service，该 lane 常驻撞满 400%、其余五条恒
    # 0.00 核，25 个 sccache 客户端全阻塞在 recvfrom —— 这就是「worker 挂起不消耗算力」的
    # 真身；正确拓扑见 WS04（server 常驻 sccache-guard.service，无 CPUQuota）。
    _sdc_foreign = {}
    _sdc_ok = []
    for _h, (_sp, _cg, _up) in sorted(sdc.items()):
        if _sp in ("", "-") or _cg in ("", "-", "?"):
            notes.append("%s sccache server 未在跑（127.0.0.1:4226 无监听），归属未取到" % _h)
            continue
        try:
            _us = float(_up)
            # 存活时长按人读习惯折算：WS04 的 server 已挂 38 小时，只写「2331 分钟」看不出是长期稳定
            if _us >= 86400:
                _up_txt = "%.1f 天" % (_us / 86400.0)
            elif _us >= 7200:
                _up_txt = "%.1f 小时" % (_us / 3600.0)
            else:
                _up_txt = "%.0f 分钟" % (_us / 60.0)
        except (TypeError, ValueError):
            _up_txt = "存活未取到"
        _m = re.search(r"actions\.runner\.paulwy-TOPEMS\.(topems-[\w.-]+?)\.service", _cg)
        if "sccache-guard.service" in _cg:
            _sdc_ok.append("%s %s" % (_h, _up_txt))
        elif _m:
            _sdc_foreign[_h] = _m.group(1)
            problems.append(
                "%s sccache server 寄生在 %s 的 cgroup（pid %s，已存活 %s）：该 lane 的 CPUQuota 在"
                "代执行全机六条 lane 的编译 —— 该 lane 会常驻撞限流、其余 lane 显示 0.00 核，"
                "不是 worker 挂死。处置：让 sccache-guard 接管为宿主级持有（见 sccache-guard.sh 归属断言）"
                % (_h, _m.group(1), _sp, _up_txt))
        else:
            notes.append("%s sccache server 归属非 lane 但也非 guard：%s（pid %s，%s）"
                         % (_h, _cg, _sp, _up_txt))
    if _sdc_ok:
        notes.append("sccache server 归属正确（宿主级 sccache-guard.service）：" + "、".join(_sdc_ok))
    for _h, (_op, _oup, _np) in sorted(sdcr.items()):
        notes.append("%s sccache server 本轮换任（pid %s→%s）：show-stats 计数归零，"
                     "该台窗口增量命中率按 RESET 处理" % (_h, _op, _np))

    # CPUQuota 双份定义（2026-01-01 新增）：`systemctl set-property` 的运行时 drop-in 落在
    # /etc/systemd/system.control/，宿上手写的 zz-topems-quota.conf 又写一遍 —— 两处都生效，
    # 但前者不在清单覆盖内（drift 检不出），改一份看不出是谁改的。
    if qdupa:
        _parts = []
        for _h, _lst in sorted(qdupa.items()):
            _v = sorted({"%s:运行时%s/drop-in%s" % (_u, _r, _d) for _u, _r, _d in _lst})
            _parts.append("%s %d 条（%s）" % (_h, len(_lst), "；".join(_v[:3])
                                              + ("；…" if len(_v) > 3 else "")))
        notes.append("CPUQuota 双份定义（运行时 control drop-in + unit drop-in 同时生效，"
                     "运行时那份不进清单）：" + "｜".join(_parts))

    # 限流增量（2026-01-01 新增）：区分「撞配额」与「没活干」——
    # 区间平均核数低 + 限流≈0 = 没拿到活（server 在别处代执行或排队中）；
    # 区间平均核数贴配额 + 限流占满窗口 = 真在撞自己的 CPUQuota。
    _thr_rows = []
    for (_h, _u), _v in thrw.items():
        _span = _v["span"] or 0
        if _span <= 0:
            continue
        _core = _v["usec"] / (_span * 1000000.0)
        _share = min(100.0, 100.0 * _v["tusec"] / (_span * 1000000.0))
        if _share >= 20.0:
            _thr_rows.append((_share, _h, _u, _core, _v["nthr"]))
    _thr_rows.sort(reverse=True)
    if _thr_rows:
        notes.append("lane 限流（窗口内被限流周期占比 ≥20%，最多 4 条）："
                     + "、".join("%s %s %.0f%%（平均 %.2f 核，%d 次）"
                                 % (_h, _u, _sh, _co, _n) for _sh, _h, _u, _co, _n in _thr_rows[:4]))

    # 卡死 worker：跑得久却几乎不吃 CPU —— 是在某个 step 上等（网络/DB/锁），不是编译慢。
    # 只告警，不重启（可能在跑有效 job，重启会白扔两小时）。
    # 若 cgroup 里还有 tsc/rustc/cargo 这类活进程，说明只是单核 IO 密集，不判卡死（避免误报）。
    # 2026-12-23：瞬时低 CPU 一律先用「跨轮区间平均核数」复核，区间也不吃 CPU 才报等待型。
    cw_rows = []
    for (h, u), v in cw.items():
        span = v["span"] or 0
        if span < CW_SPAN_MIN * 60:
            continue
        avg = v["usec"] / (span * 1000000.0)
        qcore = None
        _q = (v["quota"] or "").split()
        if len(_q) == 2 and _q[0] != "max":
            try:
                qcore = float(_q[0]) / float(_q[1])
            except (ValueError, ZeroDivisionError):
                qcore = None
        cw_rows.append((h, u, v["el"], avg, qcore, span / 60.0))
    cw_best = {(x[0], x[1]): x for x in cw_rows}

    longest = (0, "-")
    for (h, u), el in sorted(wks.items()):
        if el > longest[0]:
            longest = (el, "%s %s" % (h, u))
        if el < STUCK_MIN * 60:
            continue
        if busy_u.get((h, u)):
            continue
        a, b = cpu1.get((h, u)), cpu2.get((h, u))
        if a is None or b is None or b < a:
            continue
        pct = (b - a) / (CPU_SAMPLE_SEC * 1000000.0) * 100.0
        # 第二个采样窗口复核，取两者较大值，避免间歇活动被单窗口误判
        c3, c4 = cpu3.get((h, u)), cpu4.get((h, u))
        if c3 is not None and c4 is not None and c4 >= c3:
            pct = max(pct, (c4 - c3) / (CPU_SAMPLE_SEC * 1000000.0) * 100.0)
        if pct < STUCK_CPU_PCT:
            _cw = cw_best.get((h, u))
            if _cw and _cw[3] >= CW_LOW_CORE:
                notes.append(
                    "%s %s 瞬时 CPU 仅 %.1f%%，但近 %.0f 分钟区间平均 %.2f 核 —— 属编译/下载间隙，"
                    "不判卡死" % (h, u, pct, _cw[5], _cw[3]))
                continue
            # 2026-01-01：先排除「server 在别处代执行」这一种。WS09 的四个「挂起 worker」
            # 就是这形态：它们真的在编译，只是编译被挤到 server 寄生那条 lane 的配额里，
            # 自己这条 lane 自然 0.00 核、限流 0。按等待型报警会把人引向网络/DB/锁。
            _fl = _sdc_foreign.get(h)
            if _fl and u != _fl:
                notes.append(
                    "%s %s worker 已跑 %.0f 分钟%s：本机 sccache server 寄生在 %s 的代执行里，"
                    "该 lane 的编译算力记在 %s 的配额上 —— 不是等待网络/DB/锁，也不是没活干"
                    % (h, u, el / 60.0,
                       ("、近 %.0f 分钟区间平均仅 %.2f 核" % (_cw[5], _cw[3])) if _cw else "",
                       _fl, _fl))
                continue
            if _cw:
                problems.append(
                    "%s %s worker 已跑 %.0f 分钟，瞬时 CPU %.1f%% 且近 %.0f 分钟区间平均仅 %.2f 核"
                    "（等待型：网络/DB/锁，非算力不足）" % (h, u, el / 60.0, pct, _cw[5], _cw[3]))
            else:
                problems.append(
                    "%s %s worker 已跑 %.0f 分钟，两个 %ds 采样窗口 CPU 最高仅 %.1f%%（疑似卡在某个 "
                    "step 等待：网络/DB/锁，非编译慢；无跨轮快照可复核）"
                    % (h, u, el / 60.0, CPU_SAMPLE_SEC, pct))

    # 下载卡住：curl/wget/install-action 跑过 5 分钟基本就是在等重试，直接指向宿主网络出口
    # 同一次下载会有父子两层进程，按 unit 去重只留最久的那条
    dl_best = {}
    for h, u, et, cmd in dl_stuck:
        if (h, u) not in dl_best or et > dl_best[(h, u)][0]:
            dl_best[(h, u)] = (et, cmd)
    for (h, u), (et, cmd) in sorted(dl_best.items()):
        problems.append("%s %s 的下载进程已阻塞 %.0f 分钟（%s），GitHub 出口可能被限速/断流"
                        % (h, u, et / 60.0, cmd))

    if longest[0] > 0:
        notes.append("worker 最长运行 %.0f 分钟（%s）" % (longest[0] / 60.0, longest[1]))

    # 单 job 算力实耗：给每轮一条可对比的「到底吃了几核」
    _top = sorted([x for x in cw_rows if x[2] >= CW_MIN_MIN * 60], key=lambda x: -x[2])[:4]
    for h, u, el, avg, qcore, span_min in _top:
        _extra = ""
        if _sdc_foreign.get(h) == u:
            # 共享 server 拓扑下这个数不是「本 lane 的负载」，而是「全机所有 lane 的编译总账」
            _extra = "（本机 sccache server 在此 cgroup，实耗含代全机编译，不能单独当本 job 负载结论）"
        notes.append("%s %s 算力实耗：近 %.0f 分钟平均 %.2f 核%s，worker 已跑 %.0f 分钟%s"
                     % (h, u, span_min, avg,
                        ("（配额 %.0f 核）" % qcore) if qcore else "（无配额上限）", el / 60.0, _extra))

    # 2026-12-24：宿主侧 WSL 会话资源巡检（独立于 WSL 内层，盲区也能给出原因）
    sess = {}
    sess_parts = []
    for _hn, _hk, _hd, _ht in HOSTS:
        _s = host_session(_hk, _ht)
        sess[_hn] = _s
        if _s:
            sess_parts.append("%s h%d/s%d" % (_hn, _s["wslhost"], _s["sleepers"]))
    if sess_parts:
        notes.append("宿主侧 WSL 会话（wslhost/root常驻sleep）：" + " ".join(sess_parts))
    else:
        notes.append("宿主侧 WSL 会话：未取到（powershell 通道不可用）")
    _smiss = [_k for _k, _v in sess.items() if not _v]
    if _smiss:
        notes.append("宿主侧会话探针未取到：%s（powershell 通道不可用，该台盲区归因不足）"
                     % ",".join(_smiss))
    _hosts_seen = set(r["host"] for r in rows)
    for _hn, _s in sorted(sess.items()):
        if not _s:
            continue
        if _s["sleepers"] >= 10:
            problems.append("%s 宿主残留 root 常驻 sleep 会话 %d 个（吃 WSL 会话缓冲区，累积到阈值"
                            "即新会话 WSAENOBUFS → 巡检盲区；应分批清理，勿直接 wsl --shutdown）"
                            % (_hn, _s["sleepers"]))
        elif _s["wslhost"] >= 20:
            problems.append("%s 宿主残留 wslhost 进程 %d 个（会话中继泄漏，同源风险）"
                            % (_hn, _s["wslhost"]))
        if _hn not in _hosts_seen:
            problems.append("%s 宿主侧 SSH 可达但 WSL 内层一台都采不到（会话资源耗尽型盲区："
                            "wslhost=%d sleepers=%d；不是掉线，runner 可能仍在跑）"
                            % (_hn, _s["wslhost"], _s["sleepers"]))

    lab, lab_err = check_labels()
    if lab_err:
        notes.append("GitHub 侧标签检查跳过：%s" % lab_err)
    else:
        missing, offline, offline_transient, total, names = lab
        notes.append("GitHub 侧 %d 台注册，标签不合规 %d 台" % (total, len(missing)))
        if offline_transient:
            notes.append("瞬态离线（worker 仍在跑 job，仅 listener 会话抖动，不干预）：%s"
                         % ",".join(offline_transient))
        covered = {r["unit"] for r in rows}
        blind = [n for n in names if n not in covered and n not in KNOWN_UNMONITORED]
        by_host_blind = {}
        for b in blind:
            m = re.search(r"topems-(ws\d+)-\d+", b)
            by_host_blind.setdefault(m.group(1).upper() if m else "其他", []).append(b)
        for hname, lst in sorted(by_host_blind.items()):
            why = host_err.get(hname)
            if why:
                problems.append("%s 宿主采集失败，%d 台未采到（原因见上条；以 GitHub 侧状态为准）"
                                % (hname, len(lst)))
            elif len(lst) == 1:
                problems.append("%s 在 GitHub 注册但没有任何宿主采集到（巡检盲区）" % lst[0])
            else:
                problems.append("%s 共 %d 台在 GitHub 注册但无宿主采集到（巡检盲区）：%s"
                                % (hname, len(lst),
                                   " ".join(x.replace("topems-", "") for x in sorted(lst))))
        gap = sorted((KNOWN_UNMONITORED & set(names)) - covered)
        if gap:
            notes.append("未纳入巡检: %s（WS01 WSL 无发行版，待接入）" % ",".join(gap))
        for m in missing:
            problems.append("%s 在 GitHub 侧标签不合规（须带 topems-ci 且含 io/db/heavy/rust/spec/tail 之一）" % m)
        try:
            _held = [x.strip() for x in open("/etc/topems/runner-window-hold") if x.strip()]
        except OSError:
            _held = []
        _held_off = [o for o in offline if any(o in h for h in _held)]
        if _held_off:
            notes.append("计划内日间收缩（WS04 停机窗口，非故障）：%s" % ",".join(sorted(_held_off)))
        for o in offline:
            if o in _held_off:
                continue
            problems.append("%s 在 GitHub 侧持续非 online 且无 worker 在跑（%d 次采样确认）"
                            % (o, OFFLINE_RECHECK))

    ck_msg, ck_note = check_checkout(_gh_env())
    notes.append(ck_note)
    if ck_msg:
        problems.append(ck_msg)

    q_msg, q_note = check_queue(_gh_env())
    notes.append(q_note)
    if q_msg:
        problems.append(q_msg)

    try:
        from runner_hw_report import hw_report
        hw_notes, hw_problems = hw_report()
        notes.extend(hw_notes)
        problems.extend(hw_problems)
    except Exception as e:
        notes.append("硬件监控读取失败: %s" % e)

    # 130 段增量基线：/var/tmp/.fleet-nic/<host>.json（跨轮状态，只存计数与时间）
    NIC_DIR = "/var/tmp/.fleet-nic"
    try:
        os.makedirs(NIC_DIR, exist_ok=True)
    except OSError:
        pass
    _nic_prev, _nic_new = {}, {}
    try:
        for _hf in os.listdir(NIC_DIR):
            if _hf.endswith(".json"):
                try:
                    _nic_prev[_hf[:-5]] = json.load(open(os.path.join(NIC_DIR, _hf)))
                except Exception:
                    pass
    except OSError:
        pass

    # ---- 130 段（1G 铜缆 = GitHub 出网口）丢包/错包采样（只读）----
    # 2026-12-31 口径：ReceivedDiscardedPackets 主要是 RX 缓冲/驱动侧丢包，不等于线缆劣化
    # （WS04 实测 248444 丢弃 / 191941285 单播 = 0.13%，错包 26h 仅 4 个，e1dexpress 24h 零事件）。
    # 判定改为只看链路层证据：错包增量 >= NIC_ERR_BAD，或连续两轮丢包 >= NIC_DISC_BAD（RX 缓冲溢出级）。
    try:
        _nic = subprocess.run(["bash", "/home/tykj/bin/runner-nic-check.sh"],
                              capture_output=True, timeout=240)
        _out = (_nic.stdout or b"").decode("utf-8", "replace")
        _nic_hosts = 0
        for _ln in _out.splitlines():
            _t = _ln.strip().split("|")
            if len(_t) < 7:
                if len(_t) == 2 and _t[1] == "unreachable":
                    notes.append("%s 130 段网卡采样未取到（ssh/互通通道不可用）" % _t[0])
                continue
            _h, _ip, _st, _sp = _t[0], _t[1], _t[2], _t[3]
            try:
                _d, _e, _up = int(_t[4]), int(_t[5]), float(_t[6])
            except ValueError:
                continue
            _f27 = _f33 = None
            if len(_t) >= 9:
                try:
                    _f27, _f33 = int(_t[7]), int(_t[8])
                except ValueError:
                    _f27 = _f33 = None
            _nic_hosts += 1
            # 2026-12-25 口径修正：原实现把「累计计数 / 开机时长」当速率，开机初的一次突发
            # 会被永久平均成高/h（WS03 的 2265 就是这么报成 1132/h，实际 4 分钟零增量）。
            # 现在按跨轮采样的计数增量算 增量/h，累计只作对照；无基线时只标「首轮」不判定。
            _prev = _nic_prev.get(_h)
            _inc_d = _inc_e = None
            try:
                if (_prev and _up >= float(_prev.get("up", 0))
                        and (time.time() - float(_prev.get("ts", 0))) >= 300
                        and _d >= int(_prev.get("d", 0)) and _e >= int(_prev.get("e", 0))):
                    _dt = (time.time() - float(_prev["ts"])) / 3600.0
                    _inc_d = (_d - int(_prev["d"])) / _dt
                    _inc_e = (_e - int(_prev["e"])) / _dt
            except (TypeError, ValueError):
                _inc_d = _inc_e = None
            _nic_new[_h] = {"d": _d, "e": _e, "up": _up, "ts": time.time(),
                            "inc_d": (_inc_d if _inc_d is not None else 0.0),
                            "inc_e": (_inc_e if _inc_e is not None else 0.0)}
            _cum_d = _d / _up if _up > 0 else 0.0
            _cum_e = _e / _up if _up > 0 else 0.0
            if _inc_d is None:
                _desc = "%s 130段[%s %s %s] 丢包 %d 错包 %d（首轮无基线，累计/开机 %.0f/%.0f/h）" % (
                    _h, _ip, _st, _sp, _d, _e, _cum_d, _cum_e)
            else:
                _desc = "%s 130段[%s %s %s] 增量 丢包 %.0f/h 错包 %.0f/h（累计 %d/%d，开机 %.1f h）" % (
                    _h, _ip, _st, _sp, _inc_d, _inc_e, _d, _e, _up)
            if _f33:
                _fp = "%s 130段 近24h e1dexpress：100Mbps 建链 %d 次、断链 %d 次 —— 物理层劣化（线缆/水晶头/交换机端口）" % (
                    _h, _f33, _f27 or 0)
                if _f33 >= 3 or (_f27 or 0) >= 3:
                    problems.append(_fp)
                else:
                    notes.append(_fp)
            elif (_f27 or 0) >= 3:
                notes.append("%s 130段 近24h 断链 %d 次（无 100M 回落，观察）" % (_h, _f27))
            if _st != "Up":
                problems.append(_desc + " —— 出网口未 Up，GitHub 连不上必掉线")
            elif _inc_e is not None and _inc_e >= NIC_ERR_BAD:
                # 2026-12-31 口径：错包才是链路层证据（线缆/水晶头/交换机端口）
                problems.append(_desc + " —— 错包增量 >= %.0f/h（链路层证据），需现场核查线缆与端口"
                                % NIC_ERR_BAD)
            else:
                try:
                    _prev_inc = float((_prev or {}).get("inc_d", 0) or 0)
                except (TypeError, ValueError):
                    _prev_inc = 0.0
                if _inc_d is not None and _inc_d >= NIC_DISC_BAD and _prev_inc >= NIC_DISC_BAD:
                    # 只有「连续两轮都在 RX 缓冲溢出级」才判异常，且文案点明与线缆无关
                    problems.append(_desc + " —— 连续两轮丢包 >= %.0f/h（RX 缓冲溢出级："
                                            "入站突发/网卡接收缓冲不足，非线缆）" % NIC_DISC_BAD)
                elif _inc_d is not None and (_inc_e >= NIC_ERR_NOTE or _inc_d >= NIC_DISC_NOTE):
                    notes.append(_desc + "（RX 缓冲丢包，非链路层；错包增量 %.0f/h，观察）"
                                 % (_inc_e or 0.0))
                elif _inc_d is not None and _inc_d > 0:
                    notes.append(_desc + "（RX 缓冲丢包微增量，非链路层）")
                elif _inc_e is not None and _inc_e > 0:
                    notes.append(_desc + "（错包微增量 %.0f/h，观察）" % _inc_e)
                elif _inc_d is not None and _cum_d >= 200:
                    notes.append(_desc + "（累计偏高但当前零新增，属开机初突发，不判异常）")
                else:
                    notes.append(_desc)
        for _h2, _rec in _nic_new.items():
            try:
                _tmp = os.path.join(NIC_DIR, _h2 + ".json.tmp")
                with open(_tmp, "w") as _fh:
                    json.dump(_rec, _fh)
                os.replace(_tmp, os.path.join(NIC_DIR, _h2 + ".json"))
            except OSError:
                pass
        if _nic_hosts == 0:
            notes.append("130 段网卡采样未取到（helper 无输出）")
    except Exception as e:
        notes.append("130 段网卡采样失败: %s" % e)

    # ---- WSL 数据盘（ext4.vhdx）观测（2026-12-31 owner 拍板事项②）----
    # 只记体积/稀疏/增长趋势，并给出 92% 处的重建口径；C: 水位判红仍归 MP|（85 点名、90 异常），
    # 本项不重复造异常条目，避免同一块盘报两条。
    if vhdx:
        try:
            _vx_raw = json.load(open(VHDX_STATE))
        except Exception:
            _vx_raw = {}
        _vx_new = {}
        _now = time.time()
        for _h, _d in sorted(vhdx.items()):
            _len_g = _d["len"] / float(1 << 30)
            # 2027-01-02 修：旧的量的是 C:，但 WSL 盘可能整块在 D:/E:（WS03 就是 D: 323G、C: 195G），
            # 结果 D: 写满到 100% 报告还写「C: 已用 81%」。改为量 vhdx 所在卷，并带卷标。
            _vfree_g = _d["vfree"] / float(1 << 30)
            _pct = (100.0 * (1 - _d["vfree"] / float(_d["vtot"]))) if _d["vtot"] else 0.0
            _p = _vx_raw.get(_h) or {}
            _delta = None
            # 2027-01-01 修：旧版每轮都把 ts 覆写成 now，基线永远「0.5h 前」，24h 外推恒为 None，
            # 于是 VHDX_GROW_NOTE_GB 成了死规则。改为基线只在「间隔够长」或「体积缩小」时推进。
            try:
                _b_ts = float(_p["ts"])
                _b_len = float(_p["len_g"])
                _dt_h = (_now - _b_ts) / 3600.0
                if _len_g < _b_len - VHDX_SHRINK_TOL_G:
                    # 容差：基线只保留有限小数，且宿主侧 powershell 取整可能小幅抖动，
                    # 不设容差会把「round 后略大于实际」当成 compact，误印重建文案。
                    _btxt = "较基线 %.1fG→%.1fG（compact/重建），基线重设" % (_b_len, _len_g)
                    _b_ts, _b_len = _now, _len_g
                elif _dt_h >= VHDX_BASE_MIN_H:
                    _delta = (_len_g - _b_len) * 24.0 / _dt_h
                    _btxt = "24h 外推 %+.1fG（基线 %.1fh 前 %.1fG）" % (_delta, _dt_h, _b_len)
                    _b_ts, _b_len = _now, _len_g
                else:
                    _btxt = "基线 %.1fh 前（不足 %.0fh，暂不外推）" % (_dt_h, VHDX_BASE_MIN_H)
            except (KeyError, TypeError, ValueError):
                _btxt = "本轮首次取样，下轮起按基线算差值"
                _b_ts, _b_len = _now, _len_g
            notes.append("%s WSL 盘 vhdx %.1fG（在 %s:）、%s: 可用 %.1fG（已用 %.0f%%，含 vhdx）"
                         "sparse=%s，%s"
                         % (_h, _len_g, _d["drive"], _d["drive"], _vfree_g, _pct,
                            ("yes" if _d["sparse"] else "no"), _btxt))
            if _pct >= VHDX_PCT_REBUILD:
                notes.append("%s %s: 已用 %.0f%%（>= %.0f%% 重建线）：按 2026-12-31 口径排计划内重建"
                             "（export→import，顺带回收 vhdx 已分配未用部分），不是压缩"
                             % (_h, _d["drive"], _pct, VHDX_PCT_REBUILD))
            if _delta is not None and _delta >= VHDX_GROW_NOTE_GB:
                notes.append("%s vhdx 24h 外推增长 %+.1fG（>= %.0fG）：查 sccache/target 目录增长与写放大"
                             % (_h, _delta, VHDX_GROW_NOTE_GB))
            _vx_new[_h] = {"len_g": round(_b_len, 4), "vfree_g": round(_vfree_g, 2),
                           "drive": _d["drive"], "pct": round(_pct, 1),
                           "sparse": 1 if _d["sparse"] else 0, "ts": _b_ts,
                           "seen_len_g": round(_len_g, 2)}
        try:
            _vx_new["updated_at"] = datetime.datetime.now().strftime("%Y-%m-%dT%H:%M:%S")
            _write_hit_state(VHDX_STATE, _vx_new)
        except Exception as _e:
            notes.append("WSL 盘状态写回失败（%s）：本轮差值基线不推进" % _e)
    else:
        notes.append("WSL 数据盘探针未取到（宿主侧 powershell 通道不可用）")

    # ---- unit drop-in 段落体检（只读）----
    _badconf, _audit_hosts = [], 0
    for _hn, _kind, _dis, _dst in HOSTS:
        try:
            _r3 = run_remote(_kind, _dst, _dis, DROPIN_AUDIT)
        except Exception:
            continue
        _t3 = ((_r3.stdout or "") + "").splitlines()
        if any(_x.startswith("AUDITDONE|") for _x in _t3):
            _audit_hosts += 1
        for _x in _t3:
            _p3 = _x.split("|")
            if len(_p3) >= 4 and _p3[0] == "BADCONF":
                _badconf.append("%s %s/%s 缺 [Unit]/[Service] 段落头（首行: %s）"
                                % (_hn, _p3[1].replace("actions.runner.paulwy-TOPEMS.", ""),
                                   _p3[2], _p3[3]))
    if _badconf:
        for _b in _badconf:
            problems.append(_b + " —— 整份 drop-in 被 systemd 丢弃，里面的限制未生效")
    elif _audit_hosts:
        notes.append("unit drop-in 段落体检：%d 个宿主、文件头全部合法" % _audit_hosts)
    else:
        notes.append("unit drop-in 段落体检未取到（远端通道不可用）")

    print("=== 巡检 %d 台 runner（%d 个宿主）===" % (len(rows), len(HOSTS)))
    by_host = {}
    for r in rows:
        by_host.setdefault(r["host"], []).append(r)
    for h, lst in by_host.items():
        act = sum(1 for x in lst if x["active"] == "active")
        print("  %-5s %2d 台  活跃 %2d  %s" % (h, len(lst), act,
              " ".join("%s:%s" % (x["unit"].replace("topems-", ""), x["active"][:3]) for x in lst)))
    for n in notes:
        print("  · " + n)

    if mentions:
        print("\n=== 点名 %d 项（85-89%%，仅记录不动手；口径见 issue #2547）===" % len(mentions))
        for m in mentions:
            print("  ~ " + m)

    if problems:
        print("\n=== 异常 %d 项 ===" % len(problems))
        for p in problems:
            print("  ! " + p)
    else:
        print("\n全部正常")

    if do_fix and problems:
        print("\n=== 执行修复 ===")
        tgt = {}
        for r in rows:
            if r["active"] != "active" or (r["listeners"] > 1 and r["workers"] == 0) or r["listeners"] == 0:
                tgt.setdefault((r["kind"], r["distro"], r["target"]), []).append(r["unit"])
        for (kind, distro, target), units in tgt.items():
            for u in units:
                msg, rc = fix_local(kind, target, distro, u)
                print("  %s %s -> %s (rc=%s)" % (target or "WS04", u, msg, rc))

    if problems and not do_fix:
        return 1
    if problems and do_fix:
        return 2
    return 0


if __name__ == "__main__":
    sys.exit(main())
