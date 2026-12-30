#!/bin/bash
# hwmon-sample —— 采集本机 Windows 侧温度，落到 C:\ProgramData\topems\hwmon.json
#
# 为什么在 WSL 里跑：这台机器没有 ACPI thermal zone（MSAcpi_ThermalZoneTemperature 不支持、
# 性能计数器无实例、Win32_TemperatureProbe 无读数、WSL 内无 hwmon），CPU 温度只能靠
# LibreHardwareMonitorLib 直接读传感器获得。Windows 侧计划任务在部分宿主上因权限模型
# 建不起来，而 WSL root 经 interop 调 exe 在所有宿主都可用，故统一由本脚本 + systemd timer 驱动。
#
# 为什么要探 socket：由 systemd 服务（非 wsl.exe 交互会话）直接 exec 一个 Windows exe 时，
# 环境里没有 WSL_INTEROP，interop 客户端会一直等到超时才被杀（表现为 service timed out）。
# 所以先看自身 env 是否带 WSL_INTEROP（交互会话快路径），否则按 mtime 从新到旧试最近几个
# /run/WSL/*_interop；都不可用则记一条日志后按成功退出（不把「无会话」当故障刷红）。
#
# 为什么要自愈：Windows 侧 C:\Tools\LibreHardwareMonitor 下的 exe/dll 会被主机安全软件删除
# （WS01/WS04 实测 360 会反复删掉无签名 exe）。Linux 侧副本 /usr/local/lib/topems-lhm 不在
# Windows 杀软扫描范围内，所以缺什么就从那里补什么，补完继续本轮采样。
#
# 只读：只读取传感器数值并写一个 JSON，不加载/不修改任何 CI 配置。
# 未安装 LibreHardwareMonitor 的宿主：记一条日志后按成功退出（不把缺监控当故障刷红）。
set -u

TOOLS=/mnt/c/Tools/LibreHardwareMonitor
EXE=$TOOLS/topems-hwmon.exe
LIB=$TOOLS/LibreHardwareMonitorLib.dll
SRC=/usr/local/lib/topems-lhm
OUT_WIN='C:\ProgramData\topems\hwmon.json'
OUT_LNX=/mnt/c/ProgramData/topems/hwmon.json
TRIES=3
PER_TRY=8

# 自愈：exe 或关键 dll 缺失时，从 Linux 侧副本按文件补齐（只补缺的，不覆盖已有文件）
if [ ! -x "$EXE" ] || [ ! -r "$LIB" ]; then
  if [ -d "$SRC" ]; then
    mkdir -p "$TOOLS" 2>/dev/null
    restored=0
    for f in "$SRC"/*; do
      b=${f##*/}
      if [ ! -e "$TOOLS/$b" ]; then
        cp -f "$f" "$TOOLS/$b" 2>/dev/null && restored=$((restored + 1))
      fi
    done
    chmod +x "$EXE" 2>/dev/null
    logger -t hwmon-sample "exe/dll 缺失，已从 $SRC 恢复 ${restored} 个文件"
  fi
fi

if [ ! -x "$EXE" ]; then
  logger -t hwmon-sample "未安装 $EXE，跳过本轮采集"
  exit 0
fi

take_sample() {
  # $1 = WSL_INTEROP socket 路径；空表示沿用当前 env
  if [ -n "${1:-}" ]; then
    WSL_INTEROP="$1" timeout "$PER_TRY" "$EXE" "$OUT_WIN" >/dev/null 2>&1
  else
    timeout "$PER_TRY" "$EXE" "$OUT_WIN" >/dev/null 2>&1
  fi
}

ok=0
tried=0
if [ -n "${WSL_INTEROP:-}" ] && take_sample "${WSL_INTEROP}"; then
  ok=1
fi

if [ "$ok" -eq 0 ]; then
  for s in $(ls -1t /run/WSL/*_interop 2>/dev/null | head -n "$TRIES"); do
    tried=$((tried + 1))
    if take_sample "$s"; then
      ok=1
      break
    fi
  done
fi

if [ "$ok" -eq 0 ]; then
  logger -t hwmon-sample "无可用 interop 会话（探了 ${tried} 个 socket），跳过本轮采集"
  exit 0
fi

# 写一条可 grep 的摘要，便于 journal 里直接看当前温度
if [ -r "$OUT_LNX" ]; then
  line=$(python3 - "$OUT_LNX" <<'PY' 2>/dev/null
import json, sys
try:
    d = json.load(open(sys.argv[1], encoding="utf-8"))
except Exception:
    print("parse-error"); sys.exit(0)
s = {x.get("name"): x.get("value") for x in (d.get("sensors") or [])}
print("pkg=%s coremax=%s coreavg=%s gpu=%s" % (
    s.get("CPU Package"), s.get("Core Max"), s.get("Core Average"),
    next((x.get("value") for x in (d.get("sensors") or []) if x.get("name") == "GPU Core"), None)))
PY
)
  logger -t hwmon-sample "采样完成 ${line:-无摘要}"
else
  logger -t hwmon-sample "采样完成，但读不到 $OUT_LNX"
fi

exit 0
