#!/bin/bash
# hwmon-sample —— 采集本机 Windows 侧温度，落到 C:\ProgramData\topems\hwmon.json
#
# 为什么在 WSL 里跑：这台机器没有 ACPI thermal zone（MSAcpi_ThermalZoneTemperature 不支持、
# 性能计数器无实例、Win32_TemperatureProbe 无读数、WSL 内无 hwmon），CPU 温度只能靠
# LibreHardwareMonitorLib 直接读传感器获得。Windows 侧计划任务在部分宿主上因权限模型
# 建不起来，而 WSL root 经 interop 调 exe 在所有宿主都可用，故统一由本脚本 + systemd timer 驱动。
#
# 只读：只读取传感器数值并写一个 JSON，不加载/不修改任何 CI 配置。
# 未安装 LibreHardwareMonitor 的宿主：记一条日志后按成功退出（不把缺监控当故障刷红）。
set -u

EXE=/mnt/c/Tools/LibreHardwareMonitor/topems-hwmon.exe
OUT_WIN='C:\ProgramData\topems\hwmon.json'
OUT_LNX=/mnt/c/ProgramData/topems/hwmon.json

if [ ! -x "$EXE" ]; then
  logger -t hwmon-sample "未安装 $EXE，跳过本轮采集"
  exit 0
fi

if ! "$EXE" "$OUT_WIN" >/dev/null 2>&1; then
  logger -t hwmon-sample "采集失败：$EXE 返回非 0"
  exit 1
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
