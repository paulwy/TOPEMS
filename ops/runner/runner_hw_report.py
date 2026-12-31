#!/usr/bin/env python3
"""读取八台宿主的硬件监控快照（RunnerMonitor 采集的 JSON），返回巡检附注与异常。

由 runner-fleet-check.py 调用：hw_report() -> (notes:list[str], problems:list[str])

2026-12-29 入库（此前只存在于 WS04 /home/tykj/bin，属清单外无版本文件）。
同时修正 `ram_low` 判据：采集侧（RunnerMonitor/collect.ps1）只看宿主
`FreePhysicalMemory < 4GB` 就报 `ram_low`，但 WSL2 的 vmmem 会把大块内存吃成
buff/cache（WS07 实测 host free 2.7GB / vmmem 63.9GB，WSL 内 available 55.9GB），
这类「宿主空闲低但 WSL 可回收充足」不是内存压力。

2026-12-30 起判据改用 WSL 口径（owner 拍板「改用」）：遇到 `ram_low` 取一次 WSL
`MemAvailable` 与 `/proc/pressure/memory`，以 PSI 作主判据——
  · PSI some avg10 >= PSI_SOME_BAD(5.0)  → 真实内存压力，判异常
  · MemAvailable >= RAM_WSL_OK_GB(8.0)   → 降级为附注（宿主空闲低属 vmmem 缓存）
  · PSI some avg10 < PSI_SOME_OK(1.0) 且 MemAvailable >= RAM_WSL_MIN_GB(2.0)
                                          → 降级为附注（余量偏低但无可测压力）
  · 其余                                  → 判异常
取不到 WSL 读数时仍用 vmmem 占比兜底（RAM_VMMEM_RATIO）。
"""
import json
import os
import subprocess
import time

KEY = "/home/tykj/.ssh/id_ws_pool"
HOSTS = [
    ("WS04", None),
    ("WS01", "admin@192.168.130.10"),
    ("WS03", "admin@192.168.130.8"),
    ("WS06", "admin@192.168.130.5"),
    ("WS07", "admin@192.168.130.9"),
    ("WS08", "admin@192.168.130.11"),
    ("WS09", "admin@192.168.130.3"),
    ("WS10", "admin@192.168.130.16"),
]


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
    HOSTS = [(h, None if t is None else "admin@" + _IPMAP.get(h, t.split("@")[-1]))
             for h, t in HOSTS]


# WS01/WS06/WS08/WS09 未装公钥：key 认证失败时回退 admin 密码
def _load_ssh_pw():
    """口令不落盘：优先读 /etc/topems/ssh-pw，退 sudo -n cat，退环境变量。"""
    for get in (lambda: open("/etc/topems/ssh-pw").read().strip(),
                lambda: subprocess.run(["sudo", "-n", "cat", "/etc/topems/ssh-pw"],
                                       capture_output=True, text=True).stdout.strip(),
                lambda: os.environ.get("TOPEMS_SSH_PW", "")):
        try:
            v = get()
        except Exception:
            v = ""
        if v:
            return v
    return ""


SSH_PW = _load_ssh_pw()
STALE_MIN = 20
# ram_low 复核阈值（WSL 口径；2026-12-30 起以 PSI 为主判据）
# MemAvailable >= 8GB：直接按 vmmem 缓存处理，不判异常
RAM_WSL_OK_GB = 8.0
# MemAvailable 低于该值且 PSI 也无可测压力以外的情况，仍判异常
RAM_WSL_MIN_GB = 2.0
# PSI some avg10：>= 5.0 判真实内存压力；< 1.0 视为无可测压力
PSI_SOME_BAD = 5.0
PSI_SOME_OK = 1.0
# AppX wsl.exe 的绝对路径：远端 ssh 会话里 System32 的 wsl.exe 是 inbox stub，只回报错
_WSL_APPX = 'C:\\Program Files\\WSL\\wsl.exe'
# 各宿主 runner 所在发行版（显式 -d，避免默认发行版不是 runner 那个；取不到时回退默认）
WSL_DISTRO = {
    "WS01": "Ubuntu", "WS03": "Ubuntu-26.04", "WS04": "Ubuntu", "WS06": "Ubuntu",
    "WS07": "Ubuntu-26.04", "WS08": "Ubuntu", "WS09": "Ubuntu", "WS10": "Ubuntu",
}
# 取不到 WSL 读数时的兜底：vmmem 占宿主内存 >= 30% 且 host free+vmmem 仍过半，按缓存处理
RAM_VMMEM_RATIO = 0.30

ALERT_ZH = {
    "not_elevated": "采集进程非管理员",
    "lhm_unavailable": "传感器库未加载",
    "fan_zero_under_load": "负载下风扇 0 转速",
    "cpu_temp_critical": "CPU 温度≥90°C",
    "cpu_temp_high": "CPU 温度≥85°C",
    "disk_temp_high": "磁盘温度过高",
    "disk_wear_high": "SSD 寿命消耗≥80%",
    "disk_io_errors": "磁盘 IO 错误",
    "disk_health": "磁盘健康状态异常",
    "cpu_throttled_1h": "近 1 小时 CPU 降频次数（按时间戳去重）",
    "whea_error_1h": "近 1 小时硬件错误",
    "ram_low": "可用内存不足",
}


def _read(host, target):
    fn = "%s.json" % host.lower()
    if target is None:
        p = "/mnt/c/ProgramData/RunnerMonitor/mon/" + fn
        if not os.path.exists(p):
            return None, "未安装采集"
        try:
            with open(p, encoding="utf-8-sig") as f:
                return json.load(f), None
        except Exception:
            return None, "快照损坏"
    cmd = [
        "ssh", "-i", KEY, "-o", "StrictHostKeyChecking=no",
        "-o", "ConnectTimeout=8", "-o", "BatchMode=yes", target,
        'powershell.exe -NoProfile -Command "Get-Content C:\\ProgramData\\RunnerMonitor\\mon\\%s -Raw"' % fn,
    ]
    try:
        r = subprocess.run(cmd, capture_output=True, text=True, timeout=45)
        out = (r.stdout or "").strip()
        if not out and r.returncode != 0:
            # 该机没装公钥：回退密码认证
            fb = ["sshpass", "-p", SSH_PW, "ssh", "-o", "StrictHostKeyChecking=no",
                  "-o", "PreferredAuthentications=password", "-o", "ConnectTimeout=8",
                  target, cmd[-1]]
            r2 = subprocess.run(fb, capture_output=True, text=True, timeout=45)
            out = (r2.stdout or "").strip()
        if not out:
            return None, "未安装采集"
        return json.loads(out), None
    except subprocess.TimeoutExpired:
        return None, "读取超时"
    except Exception:
        return None, "快照解析失败"


def _psi_field(line, key):
    """从 PSI 行里取 `key=value`（如 avg10=0.00）。取不到返回 None。"""
    for tok in line.split():
        if tok.startswith(key + "="):
            try:
                return float(tok.split("=", 1)[1])
            except ValueError:
                return None
    return None


def _wsl_out(target, argv, distro=None, appx=False):
    """在宿主的 WSL 里跑一条无 shell 元字符的命令，返回 stdout（取不到返回空串）。

    argv 只传简单词（如 ["-e", "cat", "/proc/meminfo"]）：远端 ssh 经 cmd.exe，
    带空格/引号/分号的复合命令会被 cmd 吃掉，一律不传复合命令。
    appx=True 时用 AppX 包的 wsl.exe（WinAppSDK 路径）：WS01 这类机器的
    System32 `wsl.exe`（inbox stub）在非交互会话只回一句本地化报错，必须走 AppX。
    """
    if appx:
        head = ['"' + _WSL_APPX + '"'] if target is not None else ["/mnt/c/Program Files/WSL/wsl.exe"]

    else:
        head = ["wsl.exe"] if target is not None else ["/mnt/c/Windows/System32/wsl.exe"]
    base = head if distro is None else head + ["-d", distro]
    if target is None:
        cmd = base + argv
    else:
        cmd = ["ssh", "-i", KEY, "-o", "StrictHostKeyChecking=no", "-o", "ConnectTimeout=8",
               "-o", "BatchMode=yes", target] + base + argv
    try:
        r = subprocess.run(cmd, capture_output=True, text=True, timeout=25)
    except Exception:
        return ""
    out = r.stdout or ""
    if out or target is None or not SSH_PW:
        return out
    # 该机没装公钥：回退密码认证（与 _read 同一套路）
    fb = ["sshpass", "-p", SSH_PW, "ssh", "-o", "StrictHostKeyChecking=no",
          "-o", "PreferredAuthentications=password", "-o", "ConnectTimeout=8", target] + base + argv
    try:
        r2 = subprocess.run(fb, capture_output=True, text=True, timeout=25)
    except Exception:
        return out
    return r2.stdout or out


def _wsl_read(target, path, distro, marker):
    """读 WSL 内某个 proc 文件，直到拿到含 marker 的输出；读不到返回空串。

    依次尝试：显式发行版 → 默认发行版 → 以上两者配 AppX wsl.exe。
    """
    variants = []
    if distro is not None:
        variants.append((distro, False))
    variants.append((None, False))
    if distro is not None:
        variants.append((distro, True))
    variants.append((None, True))
    for d, appx in variants:
        out = _wsl_out(target, ["-e", "cat", path], d, appx)
        if marker in out:
            return out
    return ""


def _wsl_mem(target):
    """取该宿主的 WSL2 内存读数：MemAvailable(GB)、PSI some/full avg10。

    只在出现 ram_low 时调用，正常轮次不产生额外 ssh。
    返回 (avail_gb, psi_some, psi_full)，任一项取不到为 None。
    """
    host = None
    for h, t in HOSTS:
        if t == target:
            host = h
            break
    distro = WSL_DISTRO.get(host or "", None)
    mi = _wsl_read(target, "/proc/meminfo", distro, "MemAvailable:")
    avail = None
    for ln in mi.splitlines():
        if ln.startswith("MemAvailable:"):
            try:
                avail = float(ln.split()[1]) / 1048576.0
            except (IndexError, ValueError):
                avail = None
            break
    pr = _wsl_read(target, "/proc/pressure/memory", distro, "some ")
    psi_some, psi_full = None, None
    for ln in pr.splitlines():
        s = ln.strip()
        if s.startswith("some "):
            psi_some = _psi_field(s, "avg10")
        elif s.startswith("full "):
            psi_full = _psi_field(s, "avg10")
    return avail, psi_some, psi_full




def _is_vmmem_cache(data):
    """ram_low 是否属于「vmmem 把内存吃成缓存」。返回 (是否判缓存, 说明)。"""
    mem = data.get("mem") or {}
    free = mem.get("free_gb")
    vmmem = mem.get("vmmem_gb")
    total = mem.get("total_gb")
    try:
        free = float(free) if free is not None else None
        vmmem = float(vmmem) if vmmem is not None else None
        total = float(total) if total is not None else None
    except (TypeError, ValueError):
        return False, ""
    if not total:
        return False, ""
    tail = "（宿主 free %.1fGB / 共 %.1fGB" % (free, total) if free is not None else "（共 %.1fGB" % total
    if vmmem is not None:
        tail += "，vmmem %.1fGB" % vmmem
    tail += "）"
    if vmmem is not None and vmmem / total >= RAM_VMMEM_RATIO:
        # 2026-12-29 owner 拍板 A（#2521）：注释宣称的第二道保护必须真的生效——只有
        # host free + vmmem 仍过半（说明大头确实被 vmmem 占着、free 低只是表象）才按缓存处理。
        # 否则「占比到 30% 就给降级」会把真实内存短缺静默降级成附注。
        if free is None:
            return True, tail + "，free 缺失，仅按 vmmem 占比判定"
        if (free + vmmem) >= total / 2.0:
            return True, tail
        return False, tail + "，free+vmmem=%.1fGB 未过半数（<%.1fGB），按真实内存短缺处理" % (
            free + vmmem, total / 2.0)
    return False, tail


def hw_report():
    notes, problems = [], []
    ssd_temps, hdd_temps, wears, fans, powers = [], [], [], [], []
    missing = []
    cpu_temp_ok = 0

    for host, target in HOSTS:
        data, err = _read(host, target)
        if data is None:
            if err != "未安装采集":
                problems.append("%s 硬件采集异常：%s" % (host, err))
            missing.append(host)
            continue

        try:
            age = time.time() - time.mktime(time.strptime(data.get("ts", ""), "%Y-%m-%dT%H:%M:%S"))
        except Exception:
            age = None
        if age is not None and age > STALE_MIN * 60:
            problems.append("%s 硬件采集已停 %.0f 分钟" % (host, age / 60))

        cpu = data.get("cpu") or {}
        if cpu.get("temp_max") is not None:
            cpu_temp_ok += 1
        if cpu.get("power_w") is not None:
            powers.append((host, cpu["power_w"]))
        fm = data.get("fan_max")
        if fm:
            fans.append((host, fm))

        for d in data.get("disks") or []:
            t, w, name = d.get("temp"), d.get("wear"), d.get("name") or "?"
            if t is not None:
                (ssd_temps if (d.get("media") == "SSD") else hdd_temps).append((host, name, t))
            if w is not None and w > 0:
                wears.append((host, name, w))

        for a in data.get("alerts") or []:
            code, _, detail = a.partition(":")
            zh = ALERT_ZH.get(code, code)
            if code == "ram_low":
                wa, psi_s, psi_f = _wsl_mem(target)
                d = detail.replace(":", " ").strip()
                psi_txt = ("PSI some avg10 %.2f" % psi_s) if psi_s is not None else "PSI 未取到"
                if wa is not None:
                    if psi_s is not None and psi_s >= PSI_SOME_BAD:
                        problems.append("%s 硬件告警：%s %s（WSL MemAvailable %.0fG，%s，判真实内存压力）"
                                        % (host, zh, d, wa, psi_txt))
                        continue
                    if wa >= RAM_WSL_OK_GB:
                        notes.append("%s 宿主可用内存 %s，WSL MemAvailable %.0fGB（%s）：不判异常"
                                     % (host, d, wa, psi_txt))
                        continue
                    if psi_s is not None and psi_s < PSI_SOME_OK and wa >= RAM_WSL_MIN_GB:
                        notes.append("%s 宿主可用内存 %s，WSL MemAvailable %.0fGB 偏低但%s，无可测压力：不判异常"
                                     % (host, d, wa, psi_txt))
                        continue
                    problems.append("%s 硬件告警：%s %s（WSL MemAvailable %.0fG，%s）"
                                    % (host, zh, d, wa, psi_txt))
                    continue
                cache, tail = _is_vmmem_cache(data)
                if cache:
                    notes.append("%s 宿主可用内存 %s%s，按 vmmem 缓存观察（WSL 读数未取到）"
                                 % (host, detail.replace(":", " ").strip(), tail))
                    continue
                problems.append("%s 硬件告警：%s %s%s" % (host, zh, detail.replace(":", " ").strip(), tail))
                continue
            problems.append("%s 硬件告警：%s %s" % (host, zh, detail.replace(":", " ").strip()))

    parts = []
    if ssd_temps:
        h, n, t = max(ssd_temps, key=lambda x: x[2])
        parts.append("SSD 温度最高 %s %d°C" % (h, t))
    if hdd_temps:
        h, n, t = max(hdd_temps, key=lambda x: x[2])
        parts.append("HDD 温度最高 %s %d°C" % (h, t))
    if wears:
        parts.append("SSD 磨损最高 %s %d%%" % (wears[0][0], max(x[2] for x in wears)))
    else:
        parts.append("SSD 磨损 0%")
    if fans:
        parts.append("风扇 %d-%d rpm" % (min(x[1] for x in fans), max(x[1] for x in fans)))
    if powers:
        parts.append("CPU 功耗 %d-%d W" % (min(x[1] for x in powers), max(x[1] for x in powers)))
    parts.append("CPU 温度 %s" % ("已采集 %d/%d 台" % (cpu_temp_ok, len(HOSTS)) if cpu_temp_ok else "不可用（PawnIO 驱动缺失或未生效）"))
    if parts:
        notes.append("硬件 " + "｜".join(parts))

    if missing and len(missing) < len(HOSTS):
        notes.append("硬件采集未安装：" + " ".join(missing))
    return notes, problems


if __name__ == "__main__":
    n, p = hw_report()
    for x in n:
        print("  · " + x)
    for x in p:
        print("  ! " + x)
