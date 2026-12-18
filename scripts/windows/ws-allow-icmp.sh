#!/usr/bin/env bash
#
# ws-allow-icmp.sh — 批量为 Windows 集群放行 ICMPv4 Echo Request（ping）
#
# 背景：
#   Windows 防火墙内置的「文件和打印机共享 (回显请求 - ICMPv4-In)」规则按
#   网络配置文件（Domain/Private/Public）分别启用。网卡处于 Private/Domain
#   时，若对应规则被禁用，ping 会被静默丢弃（SSH/RDP 不受影响）。
#
# 对每台主机幂等执行：
#   1. 启用内置 FPS-ICMP4-ERQ-In* 规则，并把配置文件范围设为 Any；
#   2. 创建/校正兜底规则 TOPEMS-Allow-ICMPv4-Echo
#      （入站、Allow、ICMPv4 type 8、Any 配置文件、任意来源）；
#   3. 回读兜底规则状态（VERIFY=OK），并在本机 ping 复核。
#
# 安全与网络约定：
#   - 仅使用 SSH 密钥认证（BatchMode），不接受密码；
#   - 主机的 IP / 用户 / 私钥均来自 ~/.ssh/config（见
#     docs/ops/ws04-ws09-ws10-cluster-plan-2026-12-11.md §4.2），
#     本脚本不硬编码任何内网地址、账号或密钥内容；
#   - 严格串行 + 台间间隔，避免短时间多机认证触发 Windows/上游防爆破。
#
# 用法：
#   scripts/windows/ws-allow-icmp.sh                 # 处理默认主机清单
#   scripts/windows/ws-allow-icmp.sh --only ws01,ws04
#   scripts/windows/ws-allow-icmp.sh --sleep 8 --no-ping
#   scripts/windows/ws-allow-icmp.sh --list
#   scripts/windows/ws-allow-icmp.sh --dry-run
#
# 回滚（如需撤销本次额外放行）：
#   在对应 Windows 上以管理员执行：
#     Remove-NetFirewallRule -Name TOPEMS-Allow-ICMPv4-Echo
#   内置 FPS-ICMP4-ERQ-In* 规则的 Profile/Enabled 如需还原，按该机原始
#   网络位置（Private/Public）单独调整。
#
# 退出码：0=全部成功；1=参数错误或至少一台失败。

set -uo pipefail

# 默认主机别名（连接参数由 ~/.ssh/config 解析）。
DEFAULT_HOSTS=(ws01 ws03 ws04 ws06 ws07 ws08 ws09 ws10)
SLEEP_SEC=5
CONNECT_TIMEOUT=10
DO_PING=1
DRY_RUN=0
ONLY=""

usage() {
    cat <<'EOF'
用法: ws-allow-icmp.sh [选项]

选项:
  --only a,b,c   只处理指定主机别名（逗号分隔），默认全部 8 台
  --sleep N      每台之间的间隔秒数（默认 5），用于规避 SSH 防爆破
  --no-ping      跳过本机 ping 复核（仅做远程规则配置与回读）
  --dry-run      只打印将执行的动作，不建立 SSH 连接
  --list         列出本次将处理的主机后退出
  -h, --help     显示本帮助

示例:
  scripts/windows/ws-allow-icmp.sh
  scripts/windows/ws-allow-icmp.sh --only ws04,ws07 --sleep 8
EOF
}

while [ $# -gt 0 ]; do
    case "$1" in
        --only)
            [ $# -ge 2 ] || { echo "错误: --only 需要参数" >&2; exit 2; }
            ONLY="$2"; shift 2 ;;
        --sleep)
            [ $# -ge 2 ] || { echo "错误: --sleep 需要参数" >&2; exit 2; }
            SLEEP_SEC="$2"; shift 2 ;;
        --no-ping) DO_PING=0; shift ;;
        --dry-run) DRY_RUN=1; shift ;;
        --list)
            printf '%s\n' "${DEFAULT_HOSTS[@]}"
            exit 0 ;;
        -h|--help) usage; exit 0 ;;
        *) echo "错误: 未知参数 $1" >&2; usage >&2; exit 2 ;;
    esac
done

case "$SLEEP_SEC" in
    ''|*[!0-9]*) echo "错误: --sleep 必须是非负整数，当前为 '$SLEEP_SEC'" >&2; exit 2 ;;
esac

HOSTS=()
if [ -n "$ONLY" ]; then
    IFS=',' read -ra HOSTS <<< "$ONLY"
else
    HOSTS=("${DEFAULT_HOSTS[@]}")
fi

# 远程 PowerShell：幂等启用内置回显规则 + 兜底规则，并回读验证。
# 用 read -d '' 直接接收 heredoc，避免 $(cat <<EOF) 在 bash 3.2 下的解析问题；
# PowerShell 命令保持单行，不使用反引号续行。
read -r -d '' PS_SCRIPT <<'EOF' || true
$ProgressPreference = 'SilentlyContinue'
try { [Console]::OutputEncoding = [Text.Encoding]::UTF8 } catch {}
$cat = (Get-NetConnectionProfile -ErrorAction SilentlyContinue | Select-Object -First 1).NetworkCategory
"PROFILE=$cat"
foreach ($n in @('FPS-ICMP4-ERQ-In','FPS-ICMP4-ERQ-In_1','FPS-ICMP4-ERQ-In-NoScope')) {
    $r = Get-NetFirewallRule -Name $n -ErrorAction SilentlyContinue
    if ($r) {
        try { Enable-NetFirewallRule -Name $n -ErrorAction Stop; Set-NetFirewallRule -Name $n -Profile Any -ErrorAction Stop; "BUILTIN_OK $n" }
        catch { "BUILTIN_FAIL $n" }
    }
}
$tag = 'TOPEMS-Allow-ICMPv4-Echo'
if (Get-NetFirewallRule -Name $tag -ErrorAction SilentlyContinue) {
    try { Set-NetFirewallRule -Name $tag -Enabled True -Profile Any -Action Allow -Direction Inbound -ErrorAction Stop; "RULE_UPDATED" }
    catch { "RULE_FAIL $($_.Exception.Message)" }
} else {
    try { New-NetFirewallRule -Name $tag -DisplayName 'Allow ICMPv4 Echo Request (ping)' -Protocol ICMPv4 -IcmpType 8 -Direction Inbound -Action Allow -Profile Any -RemoteAddress Any -ErrorAction Stop | Out-Null; "RULE_CREATED" }
    catch { "RULE_FAIL $($_.Exception.Message)" }
}
$m = Get-NetFirewallRule -Name $tag -ErrorAction SilentlyContinue
if ($m -and $m.Enabled -eq 'True' -and $m.Action -eq 'Allow' -and "$($m.Profile)" -eq 'Any') { "VERIFY=OK" } else { "VERIFY=BAD" }
EOF

# Windows PowerShell -EncodedCommand 要求 UTF-16LE Base64。
encode_ps() {
    printf '%s' "$1" | iconv -f UTF-8 -t UTF-16LE | base64 | tr -d '\n'
}

# 不建立连接，仅从 ssh config 解析 HostName（用于 ping 复核）。
resolve_hostname() {
    ssh -G "$1" 2>/dev/null | awk '/^hostname /{print $2; exit}' || true
}

ping_ok() {
    local target="$1"
    if [ "$(uname -s)" = "Darwin" ]; then
        ping -c 2 -t 2 "$target" >/dev/null 2>&1
    else
        ping -c 2 -W 2 "$target" >/dev/null 2>&1
    fi
}

ok_count=0
fail_count=0
failed_hosts=()

for host in ${HOSTS[@]+"${HOSTS[@]}"}; do
    echo "===== $host ====="

    if [ "$DRY_RUN" -eq 1 ]; then
        echo "[dry-run] ssh -o BatchMode=yes $host \"powershell -NoProfile -ExecutionPolicy Bypass -EncodedCommand <base64>\""
        continue
    fi

    encoded="$(encode_ps "$PS_SCRIPT")"
    if ! out="$(ssh \
        -o BatchMode=yes \
        -o ConnectTimeout="$CONNECT_TIMEOUT" \
        -o ServerAliveInterval=15 \
        -o StrictHostKeyChecking=accept-new \
        "$host" \
        "powershell -NoProfile -ExecutionPolicy Bypass -EncodedCommand $encoded" 2>&1)"; then
        echo "SSH_FAIL: $(printf '%s\n' "$out" | tail -n 3)"
        fail_count=$((fail_count + 1))
        failed_hosts+=("$host")
    else
        # Windows PowerShell 远程输出常带 CRLF，先去掉 \r 再做行首/行尾匹配。
        out="$(printf '%s\n' "$out" | tr -d '\r')"
        printf '%s\n' "$out" | grep -E 'PROFILE=|BUILTIN_|RULE_|VERIFY=' || true
        if printf '%s\n' "$out" | grep -q '^VERIFY=OK$'; then
            echo "RESULT=OK"
            ok_count=$((ok_count + 1))
        else
            echo "RESULT=FAIL（未收到 VERIFY=OK）"
            fail_count=$((fail_count + 1))
            failed_hosts+=("$host")
        fi
    fi

    if [ "$DO_PING" -eq 1 ]; then
        target="$(resolve_hostname "$host")"
        if [ -n "$target" ] && ping_ok "$target"; then
            echo "PING=UP ($target)"
        else
            echo "PING=DOWN ($target)"
        fi
    fi

    # 最后一台无需等待。
    if [ "$SLEEP_SEC" -gt 0 ]; then
        sleep "$SLEEP_SEC"
    fi
done

echo "----------------------------------------"
echo "SUMMARY ok=$ok_count fail=$fail_count"
if [ "${#failed_hosts[@]}" -gt 0 ]; then
    printf 'FAILED: %s\n' "${failed_hosts[*]}"
    exit 1
fi
exit 0
