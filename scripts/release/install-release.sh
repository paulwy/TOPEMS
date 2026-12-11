#!/bin/bash
# =====================================================================
# install-release.sh — xingzhai 侧安装（校验 → 备份 → 替换 → 重启 → 探针 → 留痕）
# =====================================================================
# 用法: ./install-release.sh <pkg.tar.gz>
# 替换之后的任何失败都会自动回滚到 bin/topems-server.prev 并重启，然后 exit 1。
# =====================================================================
set -euo pipefail

REPO="/Users/xingzhai/topems"
BIN="$REPO/bin/topems-server"
PREV="$REPO/bin/topems-server.prev"
RELEASES="$REPO/releases"
LABEL="com.topems.server"
BFF="http://127.0.0.1:8099/health"

pkg="${1:-}"
[ -n "$pkg" ] || { echo "用法: $0 <pkg.tar.gz>" >&2; exit 2; }
[ -f "$pkg" ] || { echo "包不存在: $pkg" >&2; exit 2; }

# 发布互斥：同一个 launchd 单元与同一个 bin/topems-server 会被多个入口写
# （本脚本、switch-db-env.sh、并行 agent 会话）。拿不到锁就放弃，不排队。
LOCK="$REPO/scripts/release/release-lock.sh"
if [ -x "$LOCK" ]; then
  bash "$LOCK" acquire "install-release $(basename "$pkg")" --pid $$ || {
    echo "ERROR: 另一个发布/切库正在进行（见 $HOME/.topems-release.lock/owner），放弃本次安装" >&2
    exit 3
  }
  trap 'bash "$LOCK" release --pid '$$' >/dev/null 2>&1 || true' EXIT
else
  echo "警告：缺 ${LOCK}，跳过发布互斥（并发安装有互相覆盖风险）" >&2
fi

log() { printf '%s\n' "$*"; }
die() { printf 'ERROR: %s\n' "$*" >&2; exit 2; }

uid="$(id -u)"
probe_bff()   { curl -s -o /dev/null -w '%{http_code}' --max-time 5 "$BFF" 2>/dev/null; }
probe_nginx() { curl -sk -o /dev/null -w '%{http_code}' --max-time 5 https://localhost/health 2>/dev/null; }
probe_menu()  { ( cd "$REPO" && python3 scripts/audit_menu_consistency.py >/tmp/menu-gate.log 2>&1 ); echo $?; }
restart()     { launchctl kickstart -k "gui/$uid/$LABEL" >/dev/null 2>&1 || true; }

installed=0
rollback() {
  log "!! 回滚：恢复 .prev 并重启"
  cp -p "$PREV" "$BIN"
  restart
  local n=0
  while [ "$n" -lt 15 ]; do
    [ "$(probe_bff)" = "200" ] && break
    n=$((n+1)); sleep 2
  done
  log "!! 回滚后 BFF=$(probe_bff) nginx=$(probe_nginx)"
}
fail() {
  printf 'ERROR: %s\n' "$1" >&2
  [ "$installed" = "1" ] && rollback
  exit 1
}

# ---------- 1 校验 sha256 ----------
[ -f "$pkg.sha256" ] || die "缺少 $pkg.sha256，拒绝安装"
expected="$(awk '{print $1}' "$pkg.sha256")"
actual="$(shasum -a 256 "$pkg" | awk '{print $1}')"
[ "$expected" = "$actual" ] || die "sha256 不匹配：期望 $expected 实际 $actual"
log "[1/6] sha256 校验通过: $actual"

# ---------- 2 解包校验 ----------
name="$(basename "$pkg" .tar.gz)"
stage="$RELEASES/$name"
rm -rf "$stage"
tar xzf "$pkg" -C "$RELEASES"
[ -x "$stage/topems-server" ] || fail "包内缺 topems-server"
file "$stage/topems-server" | grep -q arm64 || fail "架构不是 arm64"
log "[2/6] 解包: $stage"
log "      $(grep -E '^(commit|toolchain)=' "$stage/VERSION" | tr '\n' ' ')"
# ---------- 2.5 包来源校验（2026-12-08 新增，2026-12-11 改为硬校验）----------
# 目的：拦住「在别的机器/本地分支构建、commit 根本不在 origin/main」的包。
# 发布端只有 air：包内 built_by 必须是 fastlane@air*；commit 必须在 origin/main 祖先链上。
# 判不了（本机无该 commit / 无 origin/main / git 不可用）时只告警，避免网络问题挡住发布。
# 确需装非常规包时显式置 TOPEMS_ALLOW_UNVERIFIED_PKG=1。
ALLOW_UNVERIFIED_PKG="${TOPEMS_ALLOW_UNVERIFIED_PKG:-0}"
source_commit="$(grep '^commit=' "$stage/VERSION" 2>/dev/null | cut -d= -f2 || true)"
source_built_by="$(grep '^built_by=' "$stage/VERSION" 2>/dev/null | cut -d= -f2- || true)"
# fetch 只用于刷新 origin/main 判据：加超时（无 timeout 时裸跑），失败降级为告警——
# 网络抖动不能把「包合法」误判成「非主干代码」而挡住发布。
fetch_ok=0
if command -v timeout >/dev/null 2>&1; then
  timeout 30 git -C "$REPO" fetch -q origin main >/dev/null 2>&1 && fetch_ok=1
else
  git -C "$REPO" fetch -q origin main >/dev/null 2>&1 && fetch_ok=1
fi
if [ -n "$source_built_by" ]; then
  case "$source_built_by" in
    fastlane@air*) echo "      包来源校验：built_by=${source_built_by}" ;;
    *)
      if [ "$ALLOW_UNVERIFIED_PKG" = "1" ]; then
        echo "警告：包 built_by=${source_built_by} 不是发布机 air，按 TOPEMS_ALLOW_UNVERIFIED_PKG=1 放行" >&2
      else
        fail "拒绝安装：包 built_by=${source_built_by} 不是发布机 air（发布端只有 air）"
      fi
      ;;
  esac
fi
if [ -n "$source_commit" ]; then
  if ! git -C "$REPO" rev-parse --verify -q "${source_commit}^{commit}" >/dev/null 2>&1; then
    echo "警告：包 commit ${source_commit} 在本机仓库中不存在（构建端本地提交？）" >&2
  elif git -C "$REPO" rev-parse --verify -q origin/main >/dev/null 2>&1 \
     && ! git -C "$REPO" merge-base --is-ancestor "${source_commit}" origin/main >/dev/null 2>&1; then
    if [ "$ALLOW_UNVERIFIED_PKG" = "1" ]; then
      echo "警告：包 commit ${source_commit} 不在 origin/main 祖先链上，按 ALLOW 放行" >&2
    elif [ "$fetch_ok" != "1" ]; then
      echo "警告：fetch 未成功，origin/main 可能过期，无法判定 ${source_commit} 是否在主干上，按告警放行" >&2
    else
      fail "拒绝安装：包 commit ${source_commit} 不在 origin/main 祖先链上（非主干代码不进生产）"
    fi
  else
    echo "      包来源校验通过：commit=${source_commit} 在 origin/main 上"
  fi
fi


# ---------- 3 备份当前二进制 ----------
cp -p "$BIN" "$PREV"
log "[3/6] 已备份 → $PREV"

# ---------- 4 替换 + 重启 ----------
installed=1
cp "$stage/topems-server" "$BIN"
chmod +x "$BIN"
# 签名：strip 之后的 adhoc 签名在 launchd 下不可靠 —— 2026-12-05 实测装后
# 502、last exit reason=OS_REASON_CODESIGNING、runs=70 反复被 SIGKILL；
# `codesign --verify --strict` 仍 exit 0、字节与旧版相同，说明校验通过不等于
# launchd 认。替换后强制重签一次 adhoc 并复核，失败即走同一回滚路径。
if ! codesign --force --sign - "$BIN" >/dev/null 2>&1 \
   || ! codesign --verify --strict "$BIN" >/dev/null 2>&1; then
  fail "重签失败：codesign adhoc 未通过（${BIN}）"
fi
log "      codesign adhoc 重签并校验通过"
restart

# DSN 断言：2026-12-05 事故 —— plist 的 EnvironmentVariables 被改成 topems_dev 后，
# `kickstart -k` 只重启进程、不重读 plist，新进程静默继承 dev 库；全站登录报
# "user not found"，而 `/` 与 `/health` 仍 200，外部完全看不出症状（影响 55 分钟）。
# 故重启后立刻从进程 env 取 DATABASE_URL，库名必须以 _prod 结尾，否则按 fail 回滚。
# 取「launchd 交给该 job 的环境」而不是 ps 的进程 environ：macOS 上 `ps eww`/`-E`
# 读不到其它进程的 environ（同一用户也不行，实测只回显命令、无 env 块），
# `ps -eww` 又会忽略 -p 列出全系统。launchctl print 的环境块即 bootstrap 时的 plist 快照，
# 「plist 改了但没 bootstrap」在这里表现为旧值，正好是我们要抓的漂移。
# 日志脱敏：postgres://user:pass@host/db → postgres://***:***@host/db
mask_dsn() { printf '%s' "$1" | sed -E 's#://[^@/]*@#://***:***@#'; }

proc_dsn() {
  launchctl print "gui/$(id -u)/$LABEL" 2>/dev/null \
    | sed -n '/^[[:space:]]*environment = {/,/^[[:space:]]*}/p' \
    | sed -n 's#^[[:space:]]*DATABASE_URL => ##p' | head -1
}
keychain_dsn() {
  local svc="${TOPEMS_KEYCHAIN_PREFIX:-topems}-database-url" value=""
  for kc in /Library/Keychains/System.keychain ""; do
    if value="$(security find-generic-password -s "$svc" -w ${kc:+"$kc"} 2>/dev/null)" && [ -n "$value" ]; then
      printf '%s' "$value"
      return 0
    fi
  done
  return 1
}
plist="$HOME/Library/LaunchAgents/$LABEL.plist"
wrapper="$(/usr/libexec/PlistBuddy -c 'Print :ProgramArguments:0' "$plist" 2>/dev/null || true)"
if [[ "$wrapper" == *launch-with-keychain.sh* ]]; then
  # launchd 单元经 Keychain 包装脚本 exec，DATABASE_URL 不在 launchctl 的 plist
  # 环境快照里，只存在于执行时的子进程环境；此时以 Keychain 的实际取值为准。
  dsn="$(keychain_dsn || true)"
  case "$dsn" in
    *"/topems_prod"*) ;;
    *) fail "Keychain topems-database-url 不是 topems_prod（当前: $(mask_dsn "${dsn:-<未取到>}")）；检查 Keychain 注入值" ;;
  esac
  log "      DSN 断言通过（Keychain）：$(mask_dsn "${dsn%%\?*}")"
else
  dsn=""
  n=0
  while [ "$n" -lt 15 ]; do
    dsn="$(proc_dsn || true)"
    [ -n "$dsn" ] && break
    n=$((n+1)); sleep 2
  done
  case "$dsn" in
    *"/topems_prod"*) ;;
    *) fail "进程 DATABASE_URL 不是 topems_prod（当前: $(mask_dsn "${dsn:-<未取到>}")）；plist 是否被改成别的库？" ;;
  esac
  expected_dsn="$(/usr/libexec/PlistBuddy -c 'Print :EnvironmentVariables:DATABASE_URL' \
    "$plist" 2>/dev/null | sed -n '/^postgres/p' | head -1)"
  if [ -n "$expected_dsn" ] && [ "$dsn" != "$expected_dsn" ]; then
    fail "进程 DSN 与 plist 不一致（进程: $(mask_dsn "$dsn") / plist: $(mask_dsn "$expected_dsn")）；plist 未重载？"
  fi
  log "      DSN 断言通过：$(mask_dsn "${dsn%%\?*}")"
fi

log "[4/6] 已替换并重启 $LABEL"

# ---------- 5 探针 ----------
# 窗口 120s：kickstart -k 先等旧进程优雅停机（实测 ~13s），新进程再初始化
# 31 个模块与 DB 池（实测 ~18s），两者相加已顶到旧 30s 门限，2026-12-02 因此
# 误判失败并把刚装好的二进制回滚掉。放宽到 120s，真挂的进程仍会在窗口结束时暴露。
ok=0
for _ in $(seq 1 60); do
  [ "$(probe_bff)" = "200" ] && { ok=1; break; }
  sleep 2
done
[ "$ok" = "1" ] || fail "BFF /health 未在 120s 内恢复"

bff="$(probe_bff)"; ngx="$(probe_nginx)"; menu="$(probe_menu)"
log "[5/6] 探针: BFF=$bff nginx=$ngx menu-gate-exit=$menu"
[ "$bff" = "200" ] || fail "BFF 探针异常"
[ "$ngx" = "200" ] || fail "nginx 探针异常"
[ "$menu" = "0" ]   || fail "菜单门禁未通过（详见 /tmp/menu-gate.log）"

# ---------- 6 留痕 ----------
commit="$(grep '^commit=' "$stage/VERSION" | cut -d= -f2)"
{
  echo "## $(date '+%Y-%m-%d %H:%M:%S') ${commit}"
  echo "- 包: $(basename "$pkg")"
  echo "- sha256: ${actual}"
  echo "- 探针: BFF=${bff} nginx=${ngx} menu=${menu}"
  echo "- 回滚锚点: bin/topems-server.prev（$(stat -f '%Sm' -t '%Y-%m-%d %H:%M:%S' "$PREV")）"
  echo ""
} >> "$RELEASES/RELEASES.md"

# 发布账本：记录"哪一份二进制真的在跑"，供 health-gate 比对未留痕替换
/usr/bin/python3 - "$REPO/ops/release-ledger.jsonl" "$BIN" "$commit" "$(basename "$pkg")" <<'PY'
import hashlib, json, sys, datetime, os
path, binp, commit, pkg = sys.argv[1:5]
h = hashlib.sha256(open(binp, "rb").read()).hexdigest()
os.makedirs(os.path.dirname(path), exist_ok=True)
rec = {"installed_at": datetime.datetime.now().astimezone().isoformat(timespec="seconds"),
       "bin_sha256": h, "size": os.path.getsize(binp), "commit": commit, "pkg": pkg, "via": "install-release.sh"}
open(path, "a", encoding="utf-8").write(json.dumps(rec, ensure_ascii=False) + "\n")
PY
# 落盘当前二进制的 sha，供人工核对（此前只有旧 installer 写这个文件，长期不同步）
shasum -a 256 "$BIN" | awk '{print $1"  topems-server"}' > "$REPO/bin/topems-server.sha256"

installed=0
log "[6/6] 发布完成，记录已写入 $RELEASES/RELEASES.md"

# ---------- 7 保留策略 ----------
# 只装不清会让 releases/ 无限膨胀：2026-12-11 一天装了 5 次，从 810M 涨到 2.0G。
# 默认留最近 3 份（目录 + tar.gz + sha256 成组），并始终保留账本里正在跑的那份。
# 保留策略失败不影响本次发布——发布已经成功落地，清理是后续动作。
KEEP="${TOPEMS_KEEP_RELEASES:-3}"
if [ -x "$REPO/scripts/release/prune-releases.sh" ]; then
  TOPEMS_REPO="$REPO" bash "$REPO/scripts/release/prune-releases.sh" --keep "$KEEP" \
    || echo "警告：releases 保留策略执行失败（保留 $KEEP 份），可手动跑 scripts/release/prune-releases.sh" >&2
else
  echo "警告：缺 $REPO/scripts/release/prune-releases.sh，跳过保留策略" >&2
fi
