#!/usr/bin/env python3
"""读取八台宿主的硬件监控快照（RunnerMonitor 采集的 JSON），返回巡检附注与异常。

由 runner-fleet-check.py 调用：hw_report() -> (notes:list[str], problems:list[str])

2026-12-29 入库（此前只存在于 WS04 /home/tykj/bin，属清单外无版本文件）。
同时修正 `ram_low` 判据：采集侧（RunnerMonitor/collect.ps1）只看宿主
`FreePhysicalMemory < 4GB` 就报 `ram_low`，但 WSL2 的 vmmem 会把大块内存吃成
buff/cache（WS07 实测 host free 2.7GB / vmmem 63.9GB，WSL 内 available 55.9GB），
这类「宿主空闲低但 WSL 可回收充足」不是内存压力。现在遇到 `ram_low` 会补一次
WSL `available` 读数：>= RAM_WSL_OK_GB 降级为附注，取不到时用 vmmem 占比兜底。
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
    ("WS10", "admin@192.168.130.4"),
]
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
# ram_low 复核阈值：WSL 内 available >= 8GB 视为「宿主空闲低是 vmmem 缓存」，不判异常
RAM_WSL_OK_GB = 8.0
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


# 2026-12-29（#2521 建议①）：远端先试 AppX 全路径，再退 %SystemRoot% 全路径、最后才裸名——
# 裸 wsl.exe 在 WS01/WS06/WS08/WS09 的默认 shell 里不可用，那四台还会因未装公钥直接失败，
# 之前会静默落到 vmmem 兜底、让「WSL available 复核」在它们身上形同虚设。
WSL_EXE_CANDIDATES = (
    r'"C:\Program Files\WSL\wsl.exe"',
    r'"%SystemRoot%\System32\wsl.exe"',
    "wsl.exe",
)


def _wsl_avail_gb(target):
    """取该宿主的 WSL2 available（GB）。返回 (available_gb, 取不到时的原因)。

    只在出现 ram_low 时调用，正常轮次不产生额外 ssh。口令回退与 _read 同一套通道
    （WS01/WS06/WS08/WS09 没装公钥，只能走 sshpass）。
    """
    if target is None:
        cmds = [["/mnt/c/Windows/System32/wsl.exe", "-e", "free", "-m"]]
    else:
        cmds = [["ssh", "-i", KEY, "-o", "StrictHostKeyChecking=no", "-o", "ConnectTimeout=8",
                 "-o", "BatchMode=yes", target, "%s -e free -m" % exe]
                for exe in WSL_EXE_CANDIDATES]
    why = None
    for cmd in cmds:
        try:
            r = subprocess.run(cmd, capture_output=True, text=True, timeout=25)
            out = (r.stdout or "").strip()
        except Exception:
            out = ""
        if not out and target is not None and SSH_PW:
            fb = ["sshpass", "-p", SSH_PW, "ssh", "-o", "StrictHostKeyChecking=no",
                  "-o", "PreferredAuthentications=password", "-o", "ConnectTimeout=8",
                  target, cmd[-1]]
            try:
                out = (subprocess.run(fb, capture_output=True, text=True, timeout=25).stdout or "").strip()
            except Exception:
                out = ""
        for ln in out.splitlines():
            if ln.strip().startswith("Mem:"):
                cols = ln.split()
                if len(cols) >= 2:
                    try:
                        return float(cols[-1]) / 1024.0, ""
                    except ValueError:
                        why = "free -m 输出无法解析"
                        break
    return None, why or "wsl.exe 未命中或该台无公钥/口令"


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
                wa, wa_why = _wsl_avail_gb(target)
                if wa is not None and wa >= RAM_WSL_OK_GB:
                    notes.append("%s 宿主可用内存 %s，WSL available %.0fGB（vmmem 缓存，可回收）：不判异常"
                                 % (host, detail.replace(":", " ").strip(), wa))
                    continue
                cache, tail = _is_vmmem_cache(data)
                if cache:
                    if wa is None:
                        _why = "WSL available 未取到：%s" % wa_why
                    else:
                        _why = "WSL available 仅 %.1fGB（<%.0fGB）" % (wa, RAM_WSL_OK_GB)
                    notes.append("%s 宿主可用内存 %s%s，按 vmmem 缓存观察（%s）"
                                 % (host, detail.replace(":", " ").strip(), tail, _why))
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
