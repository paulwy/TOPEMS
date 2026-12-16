#!/usr/bin/env bash
# check-launchd-secrets.sh — launchd 单元里不得出现明文密钥
#
# 背景（2026-11-18）：com.topems.server.plist 曾把 DATABASE_URL（生产口令）、
# JWT_SECRET、JWT_REFRESH_SECRET、ENCRYPTION_KEY、ENCRYPTION_MASTER_KEY、SMTP_PASSWORD
# 全部明文写在 EnvironmentVariables 里。已迁到 macOS System Keychain，
# 由 scripts/deploy/launch-with-keychain.sh 启动时注入。
# 2026-12-15：INTERNAL_API_TOKEN 同值迁入 login Keychain（account=topems）并加入
# TOPEMS_KEYCHAIN_KEYS，本门禁同步覆盖该键，防止以后再把服务间 token 写回 plist。
#
# 本门禁防止后续手改把密钥又写回 plist（Keychain 锁定时排查问题很容易这么干）。
#
# 用法：bash scripts/ci/check-launchd-secrets.sh
# 退出码：0=合规 1=发现明文密钥 0=跳过（目录不存在时）
#
# 开发/临时单元豁免口径（hbtykj 建议）：
#   - 本门禁只扫描 GATE_LAUNCHD_DIR（默认 ~/Library/LaunchAgents）下匹配 com.topems*.plist
#     的【已安装 launchd 单元】。刻意不提供“行内忽略标记”，因为那会成为明文密钥的绕过口。
#   - 本地开发/临时调试若确需明文 token：不要把它放进 LaunchAgents 下的 com.topems*.plist；
#     改用环境变量注入、非 com.topems 前缀的临时文件名，或用 GATE_LAUNCHD_DIR 指向独立夹具
#     目录（本脚本 --selftest 即如此）。临时单元用完即删，不要长期留在 LaunchAgents。
#   - 新增敏感键时，除在下方正则登记外，还要同步 launch-with-keychain.sh 的键名、
#     secret-rotation.md 的键清单，以及本文件 selftest 的正/反例。

set -uo pipefail

# 自证：三种盘面——明文密钥拦截 / Keychain 引用放行 / 空目录跳过。
selftest() {
  local tmp fails=0
  tmp="$(mktemp -d)"
  mkdir -p "$tmp/plist"
  # 夹具里的连接串必须拼接生成：源码里出现完整 `postgres://user:pass@` 字面量
  # 会被 .gitleaks.toml 的 topems-database-url 规则命中，自证反而把仓库扫红。
  local scheme="postgres://" dbuser="topems" dbpw="secretpass123" dbhost="127.0.0.1/topems"
  cat >"$tmp/plist/com.topems.server.plist" <<EOP
<key>EnvironmentVariables</key>
<dict>
  <key>DATABASE_URL</key>
  <string>${scheme}${dbuser}:${dbpw}@${dbhost}</string>
</dict>
EOP
  if GATE_LAUNCHD_DIR="$tmp/plist" bash "$0" >/dev/null 2>&1; then
    echo "  FAIL 明文 DSN 未被拦截（rc=0）"
    fails=$((fails + 1))
  else
    echo "  ok   明文 DSN → 拦截"
  fi

  cat >"$tmp/plist/com.topems.server.plist" <<'EOP'
<key>EnvironmentVariables</key>
<dict>
  <key>TOPEMS_KEYCHAIN_KEYS</key>
  <string>DATABASE_URL JWT_SECRET INTERNAL_API_TOKEN</string>
</dict>
EOP
  if GATE_LAUNCHD_DIR="$tmp/plist" bash "$0" >/dev/null 2>&1; then
    echo "  ok   Keychain 引用（含 INTERNAL_API_TOKEN 键名）→ 放行"
  else
    echo "  FAIL Keychain 引用被误拦"
    fails=$((fails + 1))
  fi

  # INTERNAL_API_TOKEN 明文内联必须被拦（2026-12-15 迁移后补的回归用例）。
  cat >"$tmp/plist/com.topems.server.plist" <<'EOP'
<key>EnvironmentVariables</key>
<dict>
  <key>INTERNAL_API_TOKEN</key>
  <string>internal-token-fixture-0123456789</string>
</dict>
EOP
  if GATE_LAUNCHD_DIR="$tmp/plist" bash "$0" >/dev/null 2>&1; then
    echo "  FAIL 明文 INTERNAL_API_TOKEN 未被拦截（rc=0）"
    fails=$((fails + 1))
  else
    echo "  ok   明文 INTERNAL_API_TOKEN → 拦截"
  fi

  rm -rf "$tmp/plist"
  mkdir -p "$tmp/plist"
  if GATE_LAUNCHD_DIR="$tmp/plist" bash "$0" >/dev/null 2>&1; then
    echo "  ok   无 topems 单元 → 跳过（非阻断）"
  else
    echo "  FAIL 空目录被误拦"
    fails=$((fails + 1))
  fi

  rm -rf "$tmp"
  if [ "$fails" -ne 0 ]; then
    echo "SELFTEST FAIL（$fails 项）" >&2
    return 1
  fi
  echo "SELFTEST PASS（明文拦截 / Keychain 放行 / 空目录跳过）"
  return 0
}

if [ "${1:-}" = "--selftest" ]; then
  selftest
  exit $?
fi

DIR="${GATE_LAUNCHD_DIR:-${HOME}/Library/LaunchAgents}"
if [ ! -d "$DIR" ]; then
  echo "⚠️ [launchd-secrets] 无 ${DIR}，跳过（非阻断）"
  exit 0
fi

files="$(find "$DIR" -maxdepth 1 -name 'com.topems*.plist' 2>/dev/null)"
if [ -z "$files" ]; then
  echo "⚠️ [launchd-secrets] 未找到 com.topems*.plist，跳过（非阻断）"
  exit 0
fi

issues=""
for f in $files; do
  # 1) 连接串内嵌口令：scheme://user:pass@
  dsn="$(grep -nE '://[^<:@/ ]+:[^<@/ ]{6,}@' "$f" 2>/dev/null || true)"
  # 2) 敏感键的值非空（值在下一行 <string>...</string>）
  keys="$(grep -nA1 -E '<key>(DATABASE_URL|MIGRATE_URL|JWT_SECRET|JWT_REFRESH_SECRET|ENCRYPTION_KEY|ENCRYPTION_MASTER_KEY|SMTP_PASSWORD|INTERNAL_API_TOKEN)</key>' "$f" 2>/dev/null \
    | grep -E '<string>.+</string>' || true)"
  if [ -n "$dsn" ] || [ -n "$keys" ]; then
    issues="${issues}
[$(basename "$f")]
${dsn}${keys}"
  fi
done

if [ -n "$issues" ]; then
  echo "❌ [launchd-secrets] 单元里出现明文密钥：" >&2
  # 输出前统一遮蔽口令段，避免门禁本身泄露密钥
  printf '%s\n' "$issues" | sed -E 's#(:)[^@/<>[:space:]]{4,}@#\1***@#g' | sed 's/^/    /' >&2
  echo "" >&2
  echo "修复：把密钥存入 System Keychain（service=topems-<变量名小写短横线>），" >&2
  echo "     plist 只保留 TOPEMS_KEYCHAIN_KEYS，启动命令前置 scripts/deploy/launch-with-keychain.sh。" >&2
  exit 1
fi

echo "✅ [launchd-secrets] $(printf '%s\n' "$files" | wc -l | tr -d ' ') 个 topems 单元无明文密钥"
