# shellcheck shell=bash
# =============================================
# TOPEMS lib/maintain.sh（自 scripts/topems.sh 拆分，2026-11-02）
# =============================================

_clean_cov_remnants() {
    local dry_run=false
    [ "$1" = "--dry-run" ] && dry_run=true

    local cov_dirs=(
        "$PROJECT_ROOT/target/llvm-cov-target"
        "$PROJECT_ROOT/lib"/*/target
        "$PROJECT_ROOT/svc"/*/target
    )
    local cleaned=0
    for cov_dir in "${cov_dirs[@]}"; do
        if [ -d "$cov_dir" ]; then
            local size
            size=$(du -xsh "$cov_dir" 2>/dev/null | awk '{print $1}')
            if $dry_run; then
                info "[DRY-RUN] 将删除 coverage/target 残留: $cov_dir ($size)"
            else
                _assert_safe_path "$cov_dir" || return 1
                info "清理 coverage 残留: $cov_dir ($size)"
                rm -rf "$cov_dir"
                detail "已清理 $cov_dir"
            fi
            cleaned=1
        fi
    done
    return $cleaned
}

# 累计本次清理释放的空间（供 clean_project 结束报告；只在实际删除前调用）
# 用法: _acc_freed <目录/文件>

_acc_freed() {
    [ -e "$1" ] || return 0
    local k
    k=$(_dir_kb "$1")
    _CLEAN_FREED_KB=$((_CLEAN_FREED_KB + k))
    return 0
}

# 目录/文件占用（KB，整数）。一次 du 同时供"展示"和"释放统计"用，
# 避免原来 du -sh 展示 + _acc_freed 再 du 一次的重复遍历（target 40G 时等于多扫一遍）。
_dir_kb() {
    [ -e "$1" ] || { echo 0; return 0; }
    local k
    k=$(du -xsk "$1" 2>/dev/null | awk '{print $1}')
    [ -n "$k" ] || k=0
    echo "$k"
    return 0
}

# KB → 人类可读（29G / 646M / 92K），替代 du -sh 的第二次扫描
_fmt_kb() {
    awk -v k="${1:-0}" 'BEGIN {
        if (k >= 1048576)      printf "%.0fG", k / 1048576;
        else if (k >= 1024)    printf "%.0fM", k / 1024;
        else                   printf "%.0fK", k;
    }'
}

# =============================================
# 安全护栏（2026-11 磁盘清理评审）
# =============================================

# 受保护 worktree：任何清理分支都不允许触碰（其它并行工作流的现场）
_PROTECTED_WORKTREES=(
    "/private/tmp/topems-scm"
    "/private/tmp/topems-ehs"
    "/private/tmp/topems-wms"
    "/private/tmp/topems-base"
    "/private/tmp/topems-wire"
    "/private/tmp/topems-deploy-65a360877"
)

_is_protected_worktree() {
    local p="$1" w
    for w in "${_PROTECTED_WORKTREES[@]}"; do
        [ "$p" = "$w" ] && return 0
    done
    return 1
}

# 危险路径断言：所有 rm -rf 前统一调用；命中保护清单即 abort 并打印路径。
# 用法: _assert_safe_path [--allow-sqlx] <path>...
#   --allow-sqlx  仅 --sqlx 显式清理分支使用（.sqlx 为可恢复的离线编译缓存）
_assert_safe_path() {
    local allow_sqlx=false
    if [ "${1:-}" = "--allow-sqlx" ]; then
        allow_sqlx=true
        shift
    fi
    local p
    for p in "$@"; do
        if [ -z "$p" ] || [ "$p" = "/" ]; then
            error "拒绝删除非法路径: '${p}'"
            return 1
        fi
        if printf '%s\n' "$p" | grep -Eq '(^|/)(backups|database|\.git|\.env|secret)(/|$)|docs/quality/evidence'; then
            error "拒绝删除受保护路径（命中 backups|database|.git|.env|secret|docs/quality/evidence）: $p"
            return 1
        fi
        if [ "$allow_sqlx" = false ] && printf '%s\n' "$p" | grep -Eq '(^|/)\.sqlx(/|$)'; then
            error "拒绝删除受保护路径（.sqlx 为离线编译缓存）: $p"
            error "  如确需清理，请使用显式选项: $0 clean --sqlx"
            return 1
        fi
    done
    return 0
}

# 收集独立 worktree 路径（git worktree list --porcelain + /private/tmp/topems-* + $HOME/topems-wt-*）
# 排除：主仓自身、_PROTECTED_WORKTREES、不存在的路径、重复项
_collect_worktrees() {
    local -a raw=()
    local -a out=()
    local line g p q dup
    while IFS= read -r line; do
        [ -n "$line" ] && raw+=("$line")
    done < <(git -C "$PROJECT_ROOT" worktree list --porcelain 2>/dev/null | sed -n 's/^worktree //p')
    for g in /private/tmp/topems-* "$HOME"/topems-wt-*; do
        [ -d "$g" ] || continue
        # 2026-11 P3：原来只按目录名 glob 收集，任何 /private/tmp/topems-* 目录都会被当 worktree
        # （例如 /private/tmp/topems-audit-target 只是产物目录），配 --include-worktrees --yes 会被整目录删。
        # 改为必须见到 git 工作树标记：普通 worktree 是 .git 文件（gitdir 指针），独立 clone 是 .git 目录。
        if [ -f "$g/.git" ] || [ -d "$g/.git" ]; then
            raw+=("$g")
        else
            detail "跳过 ${g}（无 .git，不是 git 工作树）"
        fi
    done
    for p in "${raw[@]}"; do
        [ -d "$p" ] || continue
        [ "$p" = "$PROJECT_ROOT" ] && continue
        _is_protected_worktree "$p" && continue
        dup=false
        for q in "${out[@]}"; do
            [ "$q" = "$p" ] && { dup=true; break; }
        done
        [ "$dup" = false ] && out+=("$p")
    done
    [ ${#out[@]} -gt 0 ] && printf '%s\n' "${out[@]}"
    return 0
}

# 运行态占用探测：lsof -a -d txt +D，覆盖 debug/release 与任意 worktree 的进程
# 输出: 每个占用进程一行 "PID <pid>  <进程名>（持有 <n> 个文件）"
#   2026-11：原实现按"进程×文件"逐行输出，满编一次就刷 300+ 行 .rmeta 路径，无法阅读；
#            改为按 PID 聚合（只报数量与进程名），让"谁在用 target"一眼可辨。
_runtime_busy_procs() {
    local t
    for t in "$@"; do
        [ -d "$t" ] || continue
        lsof -a -d txt +D "$t" -Fpn 2>/dev/null \
            | awk '
                /^p/ { pid = substr($0, 2) }
                /^n/ { if (pid != "") print pid "\t" substr($0, 2) }
              '
    done | sort -u \
         | awk -F'\t' '{ c[$1]++ } END { for (p in c) printf "%s %d\n", p, c[p] }' \
         | while read -r pid n; do
             [ -n "$pid" ] || continue
             printf 'PID %s  %s（持有 %s 个文件）\n' "$pid" "$(ps -o comm= -p "$pid" 2>/dev/null || echo '?')" "$n"
           done
    return 0
}

# 磁盘空间守卫 & target 水位
# 用法: _check_disk_space [need_gb] [场景标签]
#   need_gb  本次操作预估所需空间（GiB）。给出时按"可用 < 所需"阻断——默认的
#            DISK_BLOCK_GB=5 只够防"立刻写满"，挡不住冷编跑到一半 ENOSPC（release 20G / debug 30G）。
# 返回: 0=磁盘充足, 1=磁盘不足（阻断）
#
# 2026-12-13：本机满盘事故（Data 卷剩 193MB，工具连临时目录都建不出来）。根因有两条：
#   a) target 通过软链落在另一块盘（$PROJECT_ROOT/target -> ~/cargo-target/topems）时，
#      原来的 df 只量 $PROJECT_ROOT 所在的卷，真正会被写满的那块盘根本没被检查；
#   b) 守卫只看"当前剩多少"，不看 target 自己的增长速度（debug/incremental 单机可到 100G+）。
# 因此这里改成：解析 target 的真实路径与所在卷，两个卷都量，取更紧的那块判定。

# target 的真实路径（跟随软链；目录尚不存在时解析到最近已存在的父目录）
_target_root() {
    local t="${CARGO_TARGET_DIR:-$PROJECT_ROOT/target}"
    case "$t" in
        /*) ;;
        *) t="$PROJECT_ROOT/$t" ;;
    esac
    if [ -d "$t" ]; then
        (cd "$t" 2>/dev/null && pwd -P) || printf '%s\n' "$t"
        return 0
    fi
    local p="$t"
    while [ ! -d "$p" ] && [ "$p" != "/" ]; do p=$(dirname "$p"); done
    local tail_part="${t#"$p"}"
    (cd "$p" 2>/dev/null && printf '%s%s\n' "$(pwd -P)" "$tail_part") || printf '%s\n' "$t"
}

# 最近一个已存在的祖先目录（df 对不存在的路径不出结果）
_existing_ancestor() {
    local p="$1"
    while [ ! -d "$p" ] && [ "$p" != "/" ]; do p=$(dirname "$p"); done
    printf '%s\n' "$p"
}

# 路径所在卷的设备名（用于判断 target 与仓库是否同一块盘）
_volume_of() {
    df -k "$(_existing_ancestor "$1")" 2>/dev/null | awk 'NR==2 {print $1}'
}

# 路径所在卷的可用空间（GiB）；拿不到输出时返回 1
_avail_gb_of() {
    local kb
    kb=$(df -k "$(_existing_ancestor "$1")" 2>/dev/null | awk 'NR==2 {print $4}')
    [ -z "$kb" ] && return 1
    printf '%s\n' $((kb / 1024 / 1024))
}

# shellcheck disable=SC2120  # 预留参数：调用方可传 need_gb/label
_check_disk_space() {
    local need_gb="${1:-}"
    local label="${2:-本次构建}"
    local block_gb="${DISK_BLOCK_GB:-5}"
    local warn_gb="${DISK_WARN_GB:-10}"

    local target_root repo_vol target_vol
    target_root=$(_target_root)
    repo_vol=$(_volume_of "$PROJECT_ROOT")
    target_vol=$(_volume_of "$target_root")

    # 同卷只量一次；不同卷两块都量（target 走软链时这是常态）
    local -a pairs=()
    if [ -n "$target_vol" ] && [ "$target_vol" = "$repo_vol" ]; then
        pairs=("仓库(含 target):$PROJECT_ROOT")
    else
        pairs=("target:$target_root" "仓库:$PROJECT_ROOT")
    fi

    local tight_name="" tight_gb="" pair name path avail
    for pair in "${pairs[@]}"; do
        name="${pair%%:*}"; path="${pair#*:}"
        avail=$(_avail_gb_of "$path") || continue
        if [ -z "$tight_gb" ] || [ "$avail" -lt "$tight_gb" ]; then
            tight_name="$name"; tight_gb="$avail"
        fi
    done
    [ -z "$tight_gb" ] && return 0

    # 只在 target 确实落在别处（软链 / CARGO_TARGET_DIR 覆盖）时才多打一行路径，避免噪音
    local where=""
    if [ "$target_root" != "$PROJECT_ROOT/target" ] && { [ -L "$PROJECT_ROOT/target" ] || [ -n "${CARGO_TARGET_DIR:-}" ]; }; then
        where="（target 真实路径 ${target_root}）"
    fi

    if [ -n "$need_gb" ] && [ "$tight_gb" -lt "$need_gb" ]; then
        error "${tight_name}卷仅剩 ${tight_gb}GiB${where}，低于${label}预估所需 ${need_gb}GiB（中途会 ENOSPC）"
        error "  建议先: $0 disk（看水位）或 $0 clean --debug-full（保留 release 产物，释放最快）；跳过检查: --skip-disk-check"
        return 1
    fi
    if [ "$tight_gb" -lt "$block_gb" ]; then
        error "${tight_name}卷仅剩 ${tight_gb}GiB${where}！即将满盘，请先执行: $0 disk --prune-incremental（最快）或 $0 clean-all（全量释放）"
        return 1
    elif [ "$tight_gb" -lt "$warn_gb" ]; then
        warn "${tight_name}卷仅剩 ${tight_gb}GiB${where}，建议执行: $0 disk 查看水位，或 clean（增量）"
    fi
    return 0
}

# target 水位报告 / 可选回收
# 用法: target_watermark [--prune-incremental] [--yes] [--fast]
#   --prune-incremental  删除 <target>/debug/incremental（纯缓存，只影响下次编译速度，不动 deps/release 产物）
#   --fast               跳过 du 体积统计（只报可用空间与判定）
# 返回: 0=正常, 1=低于阻断阈值, 2=低于警告阈值
target_watermark() {
    local prune=0 assume_yes=0 fast=0 arg
    for arg in "$@"; do
        case "$arg" in
            --prune-incremental) prune=1 ;;
            --yes|-y) assume_yes=1 ;;
            --fast) fast=1 ;;
            *)
                error "disk: 未知参数 ${arg}（可用: --prune-incremental / --yes / --fast）"
                return 1
                ;;
        esac
    done

    local block_gb="${DISK_BLOCK_GB:-5}"
    local warn_gb="${DISK_WARN_GB:-10}"
    local target_root
    target_root=$(_target_root)
    local vol avail_gb
    vol=$(_volume_of "$target_root")
    avail_gb=$(_avail_gb_of "$target_root") || avail_gb=0

    echo ""
    info "================================================"
    info "  cargo target 水位"
    info "================================================"
    detail "  target    : $target_root"
    detail "  所在卷    : ${vol:-未知}"
    detail "  可用空间  : ${avail_gb}GiB（阈值: 警告 <${warn_gb}GiB / 阻断 <${block_gb}GiB）"

    local total_h="" inc_h="" deps_h="" rel_h=""
    if [ "${fast}" = 0 ] && [ -d "${target_root}" ]; then
        total_h=$(du -shx "${target_root}" 2>/dev/null | awk '{print $1}')
        [ -d "${target_root}/debug/incremental" ] && inc_h=$(du -shx "${target_root}/debug/incremental" 2>/dev/null | awk '{print $1}')
        [ -d "${target_root}/debug/deps" ] && deps_h=$(du -shx "${target_root}/debug/deps" 2>/dev/null | awk '{print $1}')
        [ -d "${target_root}/release" ] && rel_h=$(du -shx "${target_root}/release" 2>/dev/null | awk '{print $1}')
        detail "  体积      : 合计 ${total_h:-?}（debug/incremental ${inc_h:-无} / debug/deps ${deps_h:-无} / release ${rel_h:-无}）"
    fi
    local rc=0
    if [ "$avail_gb" -lt "$block_gb" ]; then
        error "  判定      : 阻断——${avail_gb}GiB 已低于 ${block_gb}GiB，下一次构建很可能 ENOSPC"
        rc=1
    elif [ "$avail_gb" -lt "$warn_gb" ]; then
        warn "  判定      : 警告——${avail_gb}GiB 低于 ${warn_gb}GiB"
        rc=2
    else
        detail "  判定      : 正常"
    fi

    if [ "$prune" = 1 ]; then
        local inc="$target_root/debug/incremental"
        if [ ! -d "$inc" ]; then
            detail "  回收      : 没有 debug/incremental，跳过"
        else
            local inc_h_before
            inc_h_before=$(du -shx "$inc" 2>/dev/null | awk '{print $1}')
            inc_h_before=${inc_h_before:-?}
            if [ "$assume_yes" = 0 ]; then
                if [ ! -t 0 ]; then
                    error "  回收      : 非交互环境需显式 --yes 才会删除（未删除任何文件）"
                    return $rc
                fi
                printf '删除 %s（约 %s，纯增量缓存）？[y/N] ' "$inc" "$inc_h_before"
                local ans=""
                read -r ans
                case "$ans" in
                    y|Y|yes|YES) ;;
                    *) detail "  回收      : 已取消"; return $rc ;;
                esac
            fi
            rm -rf "$inc"
            local after_gb
            after_gb=$(_avail_gb_of "$target_root") || after_gb=$avail_gb
            detail "  回收      : 已删除 debug/incremental，可用 ${avail_gb}GiB → ${after_gb}GiB"
            avail_gb=$after_gb
            [ "$avail_gb" -lt "$block_gb" ] && rc=1 || { [ "$avail_gb" -lt "$warn_gb" ] && rc=2 || rc=0; }
        fi
    elif [ "$rc" -ne 0 ] && [ -d "$target_root/debug/incremental" ]; then
        detail "  建议      : $0 disk --prune-incremental（删 debug/incremental，纯缓存）"
    fi
    echo ""
    return $rc
}

# =============================================
# 内存守卫 & 构建锁（V70+）
# =============================================
# 检查可用内存
# 返回: 0=充足(>2GB), 1=偏低(1-2GB, WARN), 2=不足(<1GB, FAIL)

_check_available_memory() {
    local avail_kb=0
    local threshold_gb_fatal=${BUILD_MEMORY_FATAL_GB:-1}
    local threshold_gb_warn=${BUILD_MEMORY_WARN_GB:-2}

    case "$(uname -s)" in
        Darwin)
            # macOS: free + inactive 都属于可回收内存
            local pages_free pages_inactive page_size
            pages_free=$(vm_stat 2>/dev/null | grep "Pages free" | awk '{print $3}' | tr -d '.')
            pages_inactive=$(vm_stat 2>/dev/null | grep "Pages inactive" | awk '{print $3}' | tr -d '.')
            page_size=$(vm_stat 2>/dev/null | head -1 | grep -oE 'page size of [0-9]+' | grep -oE '[0-9]+' || echo 4096)
            [ -z "$pages_free" ] && return 0
            : "${pages_inactive:=0}"
            avail_kb=$(( (pages_free + pages_inactive) * page_size / 1024 ))
            ;;
        Linux)
            avail_kb=$(grep MemAvailable /proc/meminfo 2>/dev/null | awk '{print $2}')
            ;;
        *)
            return 0
            ;;
    esac

    [ -z "$avail_kb" ] || [ "$avail_kb" -eq 0 ] && return 0
    local avail_gb=$((avail_kb / 1024 / 1024))
    local avail_mb=$((avail_kb / 1024))

    if [ "$avail_gb" -lt "$threshold_gb_fatal" ]; then
        error "可用内存仅 ${avail_mb}MB！低于安全阈值 ${threshold_gb_fatal}GiB，构建可能失败。"
        error "建议: 关闭其他应用或增加 swap，然后重试。"
        return 2
    elif [ "$avail_gb" -lt "$threshold_gb_warn" ]; then
        warn "可用内存 ${avail_mb}MB，低于推荐阈值 ${threshold_gb_warn}GiB，将自动启用安全模式（串行+节流）。"
        return 1
    else
        detail "可用内存 ${avail_gb}GiB，充足"
        return 0
    fi
}

# 构建锁机制：防止多个 build-all 并发执行导致 cargo 包缓存锁竞争
# 锁文件: /tmp/topems-build.lock
_BUILD_LOCK="/tmp/topems-build.lock"


# shellcheck disable=SC2120  # 预留参数：调用方可传 force
_acquire_build_lock() {
    local force=${1:-false}
    if [ -f "$_BUILD_LOCK" ]; then
        local lock_pid
        lock_pid=$(cat "$_BUILD_LOCK" 2>/dev/null)
        # 本进程已持有（clean-all 取锁后又进 clean_project，或重复调用）→ 直接成功，
        # 否则会把自己的锁当成"另一个构建"而误报
        if [ "$lock_pid" = "$$" ]; then
            return 0
        fi
        if [ -n "$lock_pid" ] && kill -0 "$lock_pid" 2>/dev/null; then
            if [ "$force" = "true" ]; then
                warn "构建锁被 PID=$lock_pid 占用，强制获取..."
                kill "$lock_pid" 2>/dev/null || true
                sleep 1
            else
                error "检测到另一个构建正在运行 (PID=$lock_pid)，请等待其完成。"
                error "如需强制获取锁，使用 --force 参数。"
                return 1
            fi
        else
            warn "发现过期的构建锁 (PID=$lock_pid 已不存在)，清理..."
            rm -f "$_BUILD_LOCK"
        fi
    fi
    echo "$$" > "$_BUILD_LOCK"
    return 0
}


_release_build_lock() {
    if [ -f "$_BUILD_LOCK" ]; then
        local lock_pid
        lock_pid=$(cat "$_BUILD_LOCK" 2>/dev/null)
        if [ "$lock_pid" = "$$" ]; then
            rm -f "$_BUILD_LOCK"
            detail "构建锁已释放 (PID=$$)"
        fi
    fi
}

# 构建完成时自动释放锁
trap '_release_build_lock' EXIT

# =============================================
# 主流程预检（轻量模式，调用 clean_project --preflight）
# 在 run_all / start_dev / build / test 等主流程入口自动调用。
# 接受 --skip-preflight 参数跳过（CI 场景或已清理过的情况）。
# =============================================

_preflight_check() {
    local -a args=("$@")
    for a in "${args[@]}"; do
        [ "$a" = "--skip-preflight" ] && { detail "已指定 --skip-preflight，跳过预检"; return 0; }
    done
    clean_project --preflight
}

# 显示帮助
# =============================================
# 清理缓存命令
# =============================================

clean_project() {
    local clean_rust=false
    local clean_frontend=false
    local clean_cache=false
    local clean_system_cache=false
    local clean_logs=false
    local clean_ollama=false
    local clean_all=false
    local clean_deep=false
    local clean_debug=false
    local clean_debug_full=false
    local clean_sccache=false
    local clean_analyze=false
    local clean_sqlx=false
    local clean_tmp_logs=false
    local clean_include_worktrees=false
    local clean_yes=false
    local dry_run=false
    local preflight=false
    local prune_done=false
    local clean_kill_cargo=false
    local clean_no_kill=false

    # IDE 编译保护模式（2026-11）：CLEAN_KILL_CARGO=1 强制终止 / =0 一律不终止（拒绝清理）/ 未设置=auto
    case "${CLEAN_KILL_CARGO:-auto}" in
        1|true|yes) clean_kill_cargo=true ;;
        0|false|no) clean_no_kill=true ;;
    esac

    for arg in "$@"; do
        case "$arg" in
            --rust)              clean_rust=true ;;
            --debug)             clean_debug=true ;;
            --debug-full)        clean_debug_full=true ;;
            --sccache)           clean_sccache=true ;;
            --analyze)           clean_analyze=true ;;
            --sqlx)              clean_sqlx=true ;;
            --frontend)          clean_frontend=true ;;
            --cache)             clean_cache=true ;;
            --system-cache)      clean_system_cache=true ;;
            --logs)              clean_logs=true ;;
            --tmp-logs)          clean_tmp_logs=true ;;
            --include-worktrees) clean_include_worktrees=true ;;
            --yes|-y)            clean_yes=true ;;
            --kill-cargo)        clean_kill_cargo=true ;;
            --no-kill-cargo)     clean_no_kill=true ;;
            --ollama)            clean_ollama=true ;;
            --all)               clean_all=true ;;
            --deep)              clean_deep=true ;;
            --dry-run)           dry_run=true ;;
            --preflight)         preflight=true ;;
            *)
                error "未知参数: $arg"
                echo "可用选项: --rust --debug --debug-full --sccache --analyze --sqlx --frontend --cache --system-cache --ollama --logs --tmp-logs --include-worktrees --kill-cargo --no-kill-cargo --yes --all --deep --dry-run --preflight"
                return 1
                ;;
        esac
    done

    # 全局累计：本次清理合计释放（供结束报告）
    _CLEAN_FREED_KB=0

    # ── --analyze：磁盘占用分析（只读，不删除任何文件）──────────
    if [ "$clean_analyze" = true ]; then
        echo ""
        info "================================================"
        info "  TOPEMS 磁盘占用分析（只读，不删除任何文件）"
        info "================================================"
        echo ""
        local analyze_dirs=(
            "$PROJECT_ROOT/target"
            "$PROJECT_ROOT/target/debug/incremental"
            "$PROJECT_ROOT/target/debug/deps"
            "$PROJECT_ROOT/target/debug"
            "$PROJECT_ROOT/target/release"
            "$PROJECT_ROOT/node_modules"
            "$PROJECT_ROOT/apps/web/node_modules"
            "$PROJECT_ROOT/apps/desktop/node_modules"
            "$PROJECT_ROOT/apps/mobile/node_modules"
            "$PROJECT_ROOT/apps/web/dist"
            "$PROJECT_ROOT/storybook-static"
            "$PROJECT_ROOT/test-results"
            "$PROJECT_ROOT/logs"
            "$PROJECT_ROOT/.sqlx"
            "$HOME/.cargo/registry"
            "$HOME/Library/Caches/Mozilla.sccache"
            "$HOME/.ollama/models"
        )
        # 补充 svc/lib 嵌套 target 残留（glob 展开）
        local rem
        for rem in "$PROJECT_ROOT"/svc/*/target "$PROJECT_ROOT"/lib/*/target; do
            [ -e "$rem" ] && analyze_dirs+=("$rem")
        done
        # 补充独立 worktree 与 /private/tmp 临时目录占用
        local wt_paths
        wt_paths=$(_collect_worktrees)
        if [ -n "$wt_paths" ]; then
            local wt
            while IFS= read -r wt; do
                [ -z "$wt" ] && continue
                [ -d "$wt/target" ] && analyze_dirs+=("$wt/target")
                [ -d "$wt/node_modules" ] && analyze_dirs+=("$wt/node_modules")
                analyze_dirs+=("$wt")
            done <<< "$wt_paths"
        fi
        for rem in /private/tmp/topems-*; do
            [ -d "$rem" ] && analyze_dirs+=("$rem")
        done
        [ -d "$HOME/.ollama" ] && analyze_dirs+=("$HOME/.ollama")
        # 去重（worktree 路径与 /private/tmp/topems-* glob 会重复）
        local -a analyze_uniq=()
        local x y seen
        for x in "${analyze_dirs[@]}"; do
            seen=false
            for y in "${analyze_uniq[@]}"; do
                [ "$y" = "$x" ] && { seen=true; break; }
            done
            [ "$seen" = false ] && analyze_uniq+=("$x")
        done
        {
            local d
            for d in "${analyze_uniq[@]}"; do
                if [ -e "$d" ]; then
                    du -xsh "$d" 2>/dev/null
                fi
            done
        } | sort -rh | head -20
        echo ""
        info "Worktree 占用汇总:"
        if [ -z "$wt_paths" ]; then
            detail "  未发现可清理的独立 worktree"
        else
            local wt
            while IFS= read -r wt; do
                # du 遇到无权限子目录会返回非 0；set -e 下会直接中断分析（表现为 analyze 退出码 1）
                [ -n "$wt" ] && { du -xsh "$wt" 2>/dev/null || true; }
            done <<< "$wt_paths"
        fi
        echo ""
        info "Docker 占用汇总:"
        if command -v docker >/dev/null 2>&1; then
            docker system df 2>/dev/null || detail "  docker 未运行或不可用，跳过"
        else
            detail "  未安装 docker，跳过"
        fi
        echo ""
        info "Ollama 占用汇总:"
        if [ -d "$HOME/.ollama" ]; then
            du -xsh "$HOME/.ollama" 2>/dev/null || true
            local mcount
            mcount=$(ollama list 2>/dev/null | tail -n +2 | grep -c . 2>/dev/null || true)
            detail "  已安装模型数: ${mcount:-0}"
        else
            detail "  未安装 Ollama，跳过"
        fi
        echo ""
        info "磁盘当前可用: $(df -h "$PROJECT_ROOT" | awk 'NR==2 {print $4}')（$(df -h "$PROJECT_ROOT" | awk 'NR==2 {print $5}') 已用）"
        echo ""
        detail "清理建议: 日常 topems clean（增量，保留依赖）| 大扫除 topems clean-all（全量）"
        return 0
    fi

    # ── 轻量预检模式（主流程自动调用入口）─────────────────────────
    if $preflight; then
        local issues=0
        echo ""
        info "================================================"
        info "  TOPEMS 预检（轻量清理）"
        info "================================================"
        echo ""

        # 1. 杀后台 cargo 进程（函数在清理后返回 1，不能让 set -e 误判为失败）
        if ! _kill_background_cargo; then issues=$((issues + 1)); fi

        # 2. 清 coverage 残留（同理：清理过则返回 1）
        if ! _clean_cov_remnants; then issues=$((issues + 1)); fi

        # 3. 磁盘守卫
        _check_disk_space || return 1

        if [ $issues -gt 0 ]; then
            success "预检完成（自动修复 $issues 项）"
        else
            detail "预检通过 ✅"
        fi
        return 0
    fi

    # 默认增量清理（保留 release 产物与依赖；全量需显式 --all / --rust / --debug-full）
    if [ "$clean_rust" = false ] && [ "$clean_debug" = false ] && \
       [ "$clean_debug_full" = false ] && [ "$clean_sccache" = false ] && \
       [ "$clean_frontend" = false ] && \
       [ "$clean_cache" = false ] && [ "$clean_system_cache" = false ] && \
       [ "$clean_ollama" = false ] && [ "$clean_logs" = false ] && \
       [ "$clean_sqlx" = false ] && [ "$clean_tmp_logs" = false ] && \
       [ "$clean_include_worktrees" = false ] && [ "$clean_all" = false ]; then
        clean_debug=true
    fi
    if [ "$clean_all" = true ]; then
        clean_rust=true
        clean_frontend=true
        clean_cache=true
        clean_logs=true
    fi
    # --deep 必须配合 --frontend（deep 清理在 frontend 块内执行）
    if [ "$clean_deep" = true ]; then
        clean_frontend=true
    fi

    # ── 构建锁（2026-11 P3）────────────────────────────────────────────────
    #    原来只有 clean-all 取锁；直接 `clean --rust/--debug/--sccache` 不取锁，
    #    两个终端同时跑会和正在构建的 cargo 互相踩（先杀进程再 rm -rf，可能删掉
    #    对方刚写出的产物，或与 cargo 的 package cache 锁死锁）。
    if [ "$dry_run" = false ] && [ "$preflight" = false ]; then
        if [ "$clean_rust" = true ] || [ "$clean_debug" = true ] || [ "$clean_debug_full" = true ] || [ "$clean_sccache" = true ]; then
            _acquire_build_lock || return 1
        fi
    fi

    # ── IDE 编译保护（2026-11 磁盘清理评审）──────────────────────────────
    #    rust/debug 分支会终止仓库内 cargo/rustc。若这些编译是 IDE（Trae/VS Code/Cursor/
    #    rust-analyzer）拉起的，杀掉后 IDE 会全量重编，等于"清理反而更吃磁盘"，且打断开发。
    #    默认：命中 IDE 编译即拒绝清理；--kill-cargo / CLEAN_KILL_CARGO=1 强制终止；
    #          --no-kill-cargo / CLEAN_KILL_CARGO=0 任何后台编译一律不终止（直接拒绝）。
    #    位置：放在 lsof 运行态守卫之前——IDE 编译往往同时持有 target 文件，先给出可读原因。
    if [ "$dry_run" = false ] && { [ "$clean_rust" = true ] || [ "$clean_debug" = true ] || [ "$clean_debug_full" = true ]; }; then
        local _bp _ide
        _bp=$(_repo_build_procs)
        if [ -n "$_bp" ]; then
            _ide=$(printf '%s\n' "$_bp" | awk -F'\t' '$2 ~ /^IDE:/')
            if [ "$clean_no_kill" = true ]; then
                error "检测到本仓库有后台编译在跑，已拒绝清理（--no-kill-cargo / CLEAN_KILL_CARGO=0）："
                printf '%s\n' "$_bp" | awk -F'\t' '{printf "    PID %s  来源 %s\n", $1, $2}' >&2
                error "  请等编译结束，或去掉该开关后重试（--kill-cargo 可强制终止）"
                return 1
            fi
            if [ -n "$_ide" ] && [ "$clean_kill_cargo" = false ]; then
                error "检测到 IDE 正在编译本仓库，已拒绝清理（清 target 会打断编译并触发 IDE 全量重编）："
                printf '%s\n' "$_ide" | awk -F'\t' '{printf "    PID %s  来源 %s\n", $1, $2}' >&2
                error "  确认要终止 IDE 编译：加 --kill-cargo（或 CLEAN_KILL_CARGO=1）"
                return 1
            fi
        fi
    fi

    # ── D1/D2: 运行态占用检测（lsof -a -d txt +D，覆盖 debug/release 与任意 worktree）──
    #    命中即拒绝删除（fail-closed），并输出 PID 与进程路径，避免删除运行中服务的产物。
    local -a runtime_targets=()
    local __d __wt __wts
    if [ "$clean_rust" = true ] && [ -d "$PROJECT_ROOT/target" ]; then
        runtime_targets+=("$PROJECT_ROOT/target")
    fi
    if [ "$clean_debug" = true ] || [ "$clean_debug_full" = true ]; then
        for __d in "$PROJECT_ROOT/target/debug/incremental" "$PROJECT_ROOT/target/release/incremental" "$PROJECT_ROOT/target/tmp"; do
            [ -d "$__d" ] && runtime_targets+=("$__d")
        done
        if [ "$clean_debug_full" = true ]; then
            for __d in deps build examples; do
                [ -d "$PROJECT_ROOT/target/debug/$__d" ] && runtime_targets+=("$PROJECT_ROOT/target/debug/$__d")
            done
        fi
    fi
    if [ "$clean_include_worktrees" = true ]; then
        __wts=$(_collect_worktrees)
        if [ -n "$__wts" ]; then
            while IFS= read -r __wt; do
                [ -z "$__wt" ] && continue
                if [ "$clean_yes" = true ]; then
                    [ -d "$__wt/target" ] && runtime_targets+=("$__wt/target")
                else
                    [ -d "$__wt/target/debug/incremental" ] && runtime_targets+=("$__wt/target/debug/incremental")
                fi
            done <<< "$__wts"
        fi
    fi
    if [ "$dry_run" = false ] && [ ${#runtime_targets[@]} -gt 0 ]; then
        local busy_procs
        busy_procs=$(_runtime_busy_procs "${runtime_targets[@]}")
        if [ -n "$busy_procs" ]; then
            error "检测到进程正在使用待清理目录，已拒绝删除（请先停止服务或构建）:"
            printf '%s\n' "$busy_procs" | sed 's/^/    /'
            return 1
        fi
    fi
    if ps aux | grep -v grep | grep -qE "cargo (nextest )?(test|build|bench|run|check|clippy|fmt)|cargo-(llvm-cov|nextest|test|build|bench)|rustc"; then
        warning "检测到活跃构建进程（cargo/rustc），本仓库相关的将在清理时被终止（并行构建请先停手）"
    fi

    # ── --all: 执行前打印删除计划并确认；非 TTY 且未带 --yes 直接拒绝 ──
    if [ "$clean_all" = true ] && [ "$dry_run" = false ]; then
        echo ""
        warn "全量清理计划（--all）:"
        echo "  - Rust 编译产物: $PROJECT_ROOT/target"
        echo "  - 前端产物: apps/{web,desktop,mobile}/dist、coverage/、playwright-report/"
        echo "  - 项目缓存: apps/web/.lighthouseci、cli/.pytest_cache、node_modules/.cache（cli/.venv 保留，需 --deep 才删）"
        echo "  - 日志: logs/ 与仓库根目录 *.log / *.out"
        if [ "$clean_include_worktrees" = true ]; then
            echo "  - Worktree: 各 worktree 的 target/debug/incremental（整 target 需同时给 --include-worktrees --yes）"
        fi
        echo ""
        if [ "$clean_yes" = true ]; then
            detail "已指定 --yes，跳过交互确认"
        elif [ ! -t 0 ]; then
            error "非交互环境（stdin 非 TTY）执行全量清理必须显式加 --yes；已拒绝执行。"
            return 1
        else
            local confirm_all=""
            # read 在 EOF（管道耗尽）时返回非 0，需容忍，否则 set -e 会直接退出
            read -r -p "确认执行全量清理？(y/N): " confirm_all || true
            if [ "$confirm_all" != "y" ] && [ "$confirm_all" != "Y" ]; then
                warn "已取消全量清理。"
                return 1
            fi
        fi
    fi

    # --system-cache 是危险操作，需要二次确认
    local did_clean=false
    if [ "$clean_system_cache" = true ] && [ "$dry_run" = false ]; then
        warn "即将清理系统级缓存，这将影响其他应用并触发全量重新下载！"
        echo "  包括: pnpm 缓存、Cargo registry、IDE 缓存、SCCache 等"
        echo ""
        # 2026-11：原实现 read 在 stdin 非 TTY（EOF）时返回非 0，配合 topems.sh 的 set -e
        #           会直接静默退出——用户既看不到提示，也不知道被拦。改为显式拒绝。
        if [ ! -t 0 ]; then
            error "非交互环境（stdin 非 TTY）执行 --system-cache 必须显式加 --yes；已拒绝执行。"
            return 1
        fi
        local confirm=""
        read -r -p "确认继续？(y/N): " confirm || true
        if [ "$confirm" != "y" ] && [ "$confirm" != "Y" ]; then
            warn "已取消系统缓存清理。"
            clean_system_cache=false
        fi
    fi

    echo ""
    info "================================================"
    info "  TOPEMS 清理命令"
    info "================================================"
    info "提示: 默认 clean = 增量清理（保留产物与依赖）；全量用 clean-all（= clean --all）/ --rust；更轻量可用 ./scripts/clean_target.sh"
    echo ""

    # ── 公共前置：杀后台 cargo/rustc 进程 + 清独立 target 残留 ──
    #    （rust/debug/debug-full 均需避免与运行中构建冲突、避免残留目录复发）
    if [ "$clean_rust" = true ] || [ "$clean_debug" = true ] || [ "$clean_debug_full" = true ]; then
        # shellcheck disable=SC2046
        if ! _kill_background_cargo $( $dry_run && echo --dry-run ); then did_clean=true; fi
        # shellcheck disable=SC2046
        if ! _clean_cov_remnants $( $dry_run && echo --dry-run ); then did_clean=true; fi
    fi

    # ── 空间基线（用于结束报告 target/ 前后对比；必须在终止进程之后测量，
    #     否则与运行中构建的并发写入竞争，baseline 会失真导致报告显示 0.0G）──
    #    2026-11：只在真的会动 target 时测量（原先无条件执行：默认增量 clean 也要
    #              先把 40G 的 target 扫一遍，纯属白付几十秒）。同时这份结果直接复用为
    #              "本次释放"，不再第二次 du。
    local target_before_kb=0
    if [ "$clean_rust" = true ]; then
        target_before_kb=$(_dir_kb "$PROJECT_ROOT/target")
    fi

    if [ "$clean_rust" = true ]; then
        # target/ 完整清理
        local dir="$PROJECT_ROOT/target"
        if [ -d "$dir" ]; then
            local size
            size=$(_fmt_kb "$target_before_kb")
            if [ "$dry_run" = true ]; then
                info "[DRY-RUN] 将删除 Rust 编译产物: $dir ($size)"
            else
                _assert_safe_path "$dir" || return 1
                info "清理 Rust 编译产物（直接删除 target/，等效 cargo clean 且更快）..."
                # 复用基线结果：一次 du 同时用于展示与释放统计（原先是 du -sh + _acc_freed 两次全扫）
                _CLEAN_FREED_KB=$((_CLEAN_FREED_KB + target_before_kb))
                rm -rf "$dir"
                success "已清理 target/ ($size)"
                did_clean=true
            fi
        else
            detail "target/ 不存在，跳过"
        fi

    fi

    # ── --include-worktrees: 清理独立 worktree 的编译缓存 ──
    #    默认只删 <wt>/target/debug/incremental 一档；删整个 <wt>/target 必须显式 --include-worktrees --yes。
    if [ "$clean_include_worktrees" = true ]; then
        local wt_list
        wt_list=$(_collect_worktrees)
        if [ -z "$wt_list" ]; then
            detail "未发现可清理的独立 worktree，跳过"
        else
            local wt wt_dir wt_size wt_kb
            while IFS= read -r wt; do
                [ -n "$wt" ] || continue
                if [ "$clean_yes" = true ]; then
                    wt_dir="$wt/target"
                else
                    wt_dir="$wt/target/debug/incremental"
                fi
                if [ -d "$wt_dir" ]; then
                    wt_kb=$(_dir_kb "$wt_dir")
                    wt_size=$(_fmt_kb "$wt_kb")
                    if [ "$dry_run" = true ]; then
                        info "[DRY-RUN] 将删除 worktree 缓存: $wt_dir ($wt_size)"
                    else
                        _assert_safe_path "$wt_dir" || return 1
                        _CLEAN_FREED_KB=$((_CLEAN_FREED_KB + wt_kb))
                        rm -rf "$wt_dir"
                        detail "已删除 $wt_dir ($wt_size)"
                        did_clean=true
                    fi
                fi
            done <<< "$wt_list"
        fi
    fi

    # ── .sqlx 离线编译缓存（默认不删，已入库 git；--sqlx 或 CLEAN_SQLX=true 才清理）──
    if [ "$clean_sqlx" = true ] || [ "${CLEAN_SQLX:-false}" = "true" ]; then
        local sqlx_dir="$PROJECT_ROOT/.sqlx"
        if [ -d "$sqlx_dir" ]; then
            local sqlx_size
            sqlx_size=$(du -xsh "$sqlx_dir" 2>/dev/null | awk '{print $1}')
            if [ "$dry_run" = true ]; then
                info "[DRY-RUN] 将删除 SQLx 缓存: $sqlx_dir ($sqlx_size)"
            else
                _assert_safe_path --allow-sqlx "$sqlx_dir" || return 1
                _acc_freed "$sqlx_dir"
                rm -rf "$sqlx_dir"
                detail "已清理 .sqlx ($sqlx_size)"
                warning "注意：.sqlx 为 SQLx 离线编译缓存（已入库 git）。清理后离线编译/启动会依赖它，"
                warning "  如需恢复：git checkout -- .sqlx，或运行 ./scripts/dev/sqlx-prepare.sh 重新生成。"
                did_clean=true
            fi
        else
            detail ".sqlx 不存在，跳过"
        fi
    else
        detail "默认跳过 .sqlx 缓存清理（已入库git，删除会导致离线编译失败）"
        detail "  如需强制清理.sqlx，请执行: $0 clean --sqlx"
    fi

    # ── --debug / --debug-full：只清 Rust 增量/依赖缓存，保留 release 产物 ──
    if [ "$clean_debug" = true ] || [ "$clean_debug_full" = true ]; then
        local debug_dirs=(
            "$PROJECT_ROOT/target/debug/incremental"
            "$PROJECT_ROOT/target/release/incremental"
            "$PROJECT_ROOT/target/tmp"
        )
        if [ "$clean_debug_full" = true ]; then
            debug_dirs+=(
                "$PROJECT_ROOT/target/debug/deps"
                "$PROJECT_ROOT/target/debug/build"
                "$PROJECT_ROOT/target/debug/examples"
            )
        fi
        local debug_cleaned=false
        for dir in "${debug_dirs[@]}"; do
            if [ -d "$dir" ]; then
                # 一次 du 同时供展示与释放统计（原先 du -sh + _acc_freed 各扫一遍；
                # deps/incremental 动辄 20G+，满编后这里是最贵的重复扫描）
                local size_kb size
                size_kb=$(_dir_kb "$dir")
                size=$(_fmt_kb "$size_kb")
                if [ "$dry_run" = true ]; then
                    info "[DRY-RUN] 将删除: $dir ($size)"
                else
                    _assert_safe_path "$dir" || return 1
                    _CLEAN_FREED_KB=$((_CLEAN_FREED_KB + size_kb))
                    rm -rf "$dir"
                    detail "已删除 $dir ($size)"
                    did_clean=true
                    debug_cleaned=true
                fi
            fi
        done
        if [ "$dry_run" = false ]; then
            local debug_mode="Rust 增量缓存（debug+release incremental）"
            [ "$clean_debug_full" = true ] && debug_mode="debug 产物（增量+依赖+构建脚本+examples）"
            if [ "$debug_cleaned" = true ]; then
                info "已清理 ${debug_mode}；target/release 产物与 target/debug 二进制保留"
            else
                detail "$debug_mode 无残留，跳过"
            fi
        fi
    fi

    # ── --sccache：清空 sccache 编译缓存（下次构建冷启动）─────────
    if [ "$clean_sccache" = true ]; then
        local sccache_dir="$HOME/Library/Caches/Mozilla.sccache"
        local sccache_kb sccache_size
        sccache_kb=$(_dir_kb "$sccache_dir")
        sccache_size=$(_fmt_kb "$sccache_kb")
        if [ "$sccache_kb" -gt 0 ]; then
            if [ "$dry_run" = true ]; then
                info "[DRY-RUN] 将清空 sccache 缓存: $sccache_dir ($sccache_size)"
            else
                sccache --stop-server >/dev/null 2>&1 || true
                _assert_safe_path "$sccache_dir" || return 1
                _CLEAN_FREED_KB=$((_CLEAN_FREED_KB + sccache_kb))
                rm -rf "${sccache_dir:?}/"* 2>/dev/null
                detail "已清空 sccache 编译缓存 ($sccache_size)"
                did_clean=true
            fi
        else
            detail "sccache 缓存为空或不存在，跳过"
        fi
    fi

    if [ "$clean_frontend" = true ]; then
        local fe_dirs=(
            "$PROJECT_ROOT/apps/web/dist"
            "$PROJECT_ROOT/apps/web/coverage"
            "$PROJECT_ROOT/apps/web/playwright-report"
            "$PROJECT_ROOT/apps/web/test-results"
            "$PROJECT_ROOT/apps/desktop/dist"
            "$PROJECT_ROOT/apps/mobile/dist"
            "$PROJECT_ROOT/apps/web/.vite"
        )
        for dir in "${fe_dirs[@]}"; do
            if [ -d "$dir" ]; then
                local size_kb size
                size_kb=$(_dir_kb "$dir")
                size=$(_fmt_kb "$size_kb")
                if [ "$dry_run" = true ]; then
                    info "[DRY-RUN] 将删除: $dir ($size)"
                else
                    _assert_safe_path "$dir" || return 1
                    _CLEAN_FREED_KB=$((_CLEAN_FREED_KB + size_kb))
                    rm -rf "$dir"
                    detail "已删除 $dir ($size)"
                    did_clean=true
                fi
            fi
        done

        # node_modules 内部缓存
        local nm_cache_dirs=(
            "$PROJECT_ROOT/apps/web/node_modules/.vite"
        )
        for dir in "${nm_cache_dirs[@]}"; do
            if [ -d "$dir" ]; then
                local size
                size=$(du -xsh "$dir" 2>/dev/null | awk '{print $1}')
                if [ "$dry_run" = true ]; then
                    info "[DRY-RUN] 将删除: $dir ($size)"
                else
                    _assert_safe_path "$dir" || return 1
                    _acc_freed "$dir"
                    rm -rf "$dir"
                    detail "已删除 $dir ($size)"
                    did_clean=true
                fi
            fi
        done

        # --deep: 深度清理所有 node_modules（解决 dual versions / lockfile 漂移 / 本机污染）
        if [ "$clean_deep" = true ]; then
            warn "--deep 模式: 将删除所有 node_modules 目录并 pnpm store prune"
            warn "  用于解决 dual @types/react 残留 / node_modules 与 lockfile 不一致等系统性问题"
            # 2026-11 P3：cli/.venv 只在 --deep 删（普通 --cache 保留），
            # 删后下次使用 core CLI 会自动重建并联网装依赖
            local deep_dirs=(
                "$PROJECT_ROOT/node_modules"
                "$PROJECT_ROOT/apps/web/node_modules"
                "$PROJECT_ROOT/apps/desktop/node_modules"
                "$PROJECT_ROOT/apps/mobile/node_modules"
                "$PROJECT_ROOT/cli/.venv"
            )
            [ -d "$PROJECT_ROOT/cli/.venv" ] && warn "  cli/.venv 将一并删除：下次用 core CLI 会重建 venv（需联网 pip）"
            # 补齐 packages/*/node_modules
            local pkg_dir
            for pkg_dir in "$PROJECT_ROOT/packages"/*/node_modules; do
                [ -d "$pkg_dir" ] && deep_dirs+=("$pkg_dir")
            done
            for dir in "${deep_dirs[@]}"; do
                if [ -d "$dir" ]; then
                    local size_kb size
                    size_kb=$(_dir_kb "$dir")
                    size=$(_fmt_kb "$size_kb")
                    if [ "$dry_run" = true ]; then
                        info "[DRY-RUN] 将删除: $dir ($size)"
                    else
                        _assert_safe_path "$dir" || return 1
                        _CLEAN_FREED_KB=$((_CLEAN_FREED_KB + size_kb))
                        rm -rf "$dir"
                        detail "已删除 $dir ($size)"
                        did_clean=true
                    fi
                fi
            done
            # pnpm store prune（清理未引用包，不影响其他项目）
            if [ "$prune_done" = false ] && command -v pnpm &>/dev/null; then
                prune_done=true
                if [ "$dry_run" = true ]; then
                    info "[DRY-RUN] 将执行 pnpm store prune"
                else
                    info "执行 pnpm store prune..."
                    pnpm store prune 2>/dev/null
                    detail "pnpm store 已清理"
                    did_clean=true
                fi
            fi
            success "深度清理完成。下次运行 build/dev 时会自动 pnpm install 重新安装"
        fi
    fi

    # 项目级缓存（仅影响本项目，安全）
    if [ "$clean_cache" = true ]; then
        # 2026-11 P3：cli/.venv 不再随 --cache 删除——它是 Python 工具链现场，
        # 删掉后下次用 core CLI 要联网重建（pip 安装失败则 CLI 直接不可用）。改到 --deep。
        local project_cache_dirs=(
            "$PROJECT_ROOT/apps/web/.lighthouseci"
            "$PROJECT_ROOT/cli/.pytest_cache"
            "$PROJECT_ROOT/apps/web/node_modules/.cache"
        )
        [ -d "$PROJECT_ROOT/cli/.venv" ] && detail "保留 cli/.venv（Python CLI 现场，删后需联网重建；需清理请用 --deep）"
        for dir in "${project_cache_dirs[@]}"; do
            if [ -d "$dir" ]; then
                local size
                size=$(du -xsh "$dir" 2>/dev/null | awk '{print $1}')
                if [ "$dry_run" = true ]; then
                    info "[DRY-RUN] 将删除项目缓存: $dir ($size)"
                else
                    _assert_safe_path "$dir" || return 1
                    _acc_freed "$dir"
                    rm -rf "$dir"
                    detail "已删除 $dir ($size)"
                    did_clean=true
                fi
            fi
        done

        # pnpm store prune （仅清理未引用包，不影响其他项目）
        if [ "$prune_done" = false ] && command -v pnpm &>/dev/null; then
            prune_done=true
            if [ "$dry_run" = true ]; then
                info "[DRY-RUN] 将执行 pnpm store prune"
            else
                info "执行 pnpm store prune..."
                pnpm store prune 2>/dev/null
                detail "pnpm store 已清理"
                did_clean=true
            fi
        fi
    fi

    # 系统级缓存（危险，影响其他应用）
    if [ "$clean_system_cache" = true ]; then
        local system_cache_dirs=(
            "$HOME/Library/Caches/pnpm"
            "$HOME/Library/Caches/Google"
            "$HOME/Library/Caches/Mozilla.sccache"
            "$HOME/Library/Caches/com.trae.app.ShipIt"
            "$HOME/Library/Caches/Trae CN"
        )
        for dir in "${system_cache_dirs[@]}"; do
            if [ -d "$dir" ]; then
                local size_kb size
                size_kb=$(_dir_kb "$dir")
                size=$(_fmt_kb "$size_kb")
                if [ "$dry_run" = true ]; then
                    info "[DRY-RUN] 将删除系统缓存: $dir ($size)"
                else
                    _assert_safe_path "$dir" || return 1
                    _CLEAN_FREED_KB=$((_CLEAN_FREED_KB + size_kb))
                    rm -rf "$dir"
                    detail "已删除 $dir ($size)"
                    did_clean=true
                fi
            fi
        done

        if [ -d "$HOME/.cargo/registry" ]; then
            local cargo_kb cargo_size
            cargo_kb=$(_dir_kb "$HOME/.cargo/registry")
            cargo_size=$(_fmt_kb "$cargo_kb")
            if [ "$dry_run" = true ]; then
                info "[DRY-RUN] 将删除 Cargo registry: $HOME/.cargo/registry ($cargo_size)"
            else
                _assert_safe_path "$HOME/.cargo/registry" || return 1
                _CLEAN_FREED_KB=$((_CLEAN_FREED_KB + cargo_kb))
                rm -rf "$HOME/.cargo/registry"
                detail "已删除 Cargo registry ($cargo_size)"
                did_clean=true
            fi
        fi
    fi

    # Ollama 模型清理（保留项目使用的模型，删除其他）
    if [ "$clean_ollama" = true ]; then
        # 从 .env 读取项目实际使用的模型
        local required_models=()
        if [ -f "$PROJECT_ROOT/.env" ]; then
            local ollama_model embed_model
            ollama_model=$(grep "^OLLAMA_MODEL=" "$PROJECT_ROOT/.env" | cut -d'=' -f2 | tr -s ' ' | xargs)
            embed_model=$(grep "^EMBEDDING_MODEL=" "$PROJECT_ROOT/.env" | cut -d'=' -f2 | tr -s ' ' | xargs)
            [ -n "$ollama_model" ] && required_models+=("$ollama_model")
            [ -n "$embed_model" ] && required_models+=("$embed_model")
        fi
        # 默认保留的模型
        if [ ${#required_models[@]} -eq 0 ]; then
            required_models=("qwen2.5:7b-instruct" "nomic-embed-text")
        fi

        info "项目需要保留的 Ollama 模型: ${required_models[*]}"

        if ! command -v ollama &>/dev/null; then
            warn "未安装 ollama，跳过模型清理"
        else
            local installed_models
            installed_models=$(ollama list 2>/dev/null | tail -n +2 | awk '{print $1}')
            if [ -z "$installed_models" ]; then
                detail "无已安装的 Ollama 模型"
            else
                for model in $installed_models; do
                    local is_required=false
                    for req in "${required_models[@]}"; do
                        # 兼容 tag 后缀：ollama list 返回 "name:tag"（如 nomic-embed-text:latest），
                        # required 为 "name" 或 "name:tag"，须前缀匹配，否则会把保留模型误判为多余
                        case "$model" in
                            "$req"|"$req:"*) is_required=true ;;
                        esac
                        [ "$is_required" = true ] && break
                    done
                    if [ "$is_required" = true ]; then
                        detail "保留项目模型: $model"
                    else
                        if [ "$dry_run" = true ]; then
                            info "[DRY-RUN] 将删除 Ollama 模型: $model"
                        else
                            ollama rm "$model" 2>/dev/null
                            detail "已删除 Ollama 模型: $model"
                            did_clean=true
                        fi
                    fi
                done
            fi
        fi

        # 清理 Ollama blobs 孤儿残留：只删未被任何 manifest 引用的 blob，保留模型的 blob 绝不触碰
        local ollama_blobs="$HOME/.ollama/models/blobs"
        local ollama_manifests="$HOME/.ollama/models/manifests"
        if [ -d "$ollama_blobs" ] && [ -d "$ollama_manifests" ] && [ -n "$(ls -A "$ollama_manifests" 2>/dev/null)" ]; then
            local blob_count=0 orphan_count=0
            local blob
            for blob in "$ollama_blobs"/sha256-*; do
                [ -e "$blob" ] || continue
                blob_count=$((blob_count + 1))
                local digest
                digest=$(basename "$blob" | sed 's/^sha256-/sha256:/')
                if ! grep -rlq "$digest" "$ollama_manifests" 2>/dev/null; then
                    if [ "$dry_run" = true ]; then
                        info "[DRY-RUN] 将删除孤儿 blob: $(basename "$blob")"
                    else
                        _acc_freed "$blob"
                        rm -f "$blob" 2>/dev/null || true
                        detail "已删除孤儿 blob: $(basename "$blob")"
                        did_clean=true
                    fi
                    orphan_count=$((orphan_count + 1))
                fi
            done
            if [ "$blob_count" -eq 0 ]; then
                detail "无 Ollama blobs，跳过"
            elif [ "$orphan_count" -eq 0 ]; then
                detail "无孤儿 blob（$blob_count 个 blob 均被模型引用），跳过"
            fi
        else
            warn "Ollama blobs/manifests 目录缺失，跳过 blob 清理（避免误删）"
        fi
    fi

    if [ "$clean_logs" = true ]; then
        local log_dirs=(
            "$PROJECT_ROOT/logs"
        )
        for dir in "${log_dirs[@]}"; do
            if [ -d "$dir" ]; then
                # 2026-11：原实现 _acc_freed "$dir" 把整个 logs/ 目录算成"已释放"，
                # 但这里只删 *.log/*.out —— 未删除的内容被虚增进报表。改为只统计待删文件。
                local logs_kb size
                logs_kb=$(find "$dir" \( -name "*.log" -o -name "*.out" \) -type f -exec du -k {} + 2>/dev/null \
                          | awk '{s+=$1} END{print s+0}')
                size=$(_fmt_kb "$logs_kb")
                if [ "$dry_run" = true ]; then
                    info "[DRY-RUN] 将清空: $dir (${size}，仅 *.log / *.out)"
                else
                    _CLEAN_FREED_KB=$((_CLEAN_FREED_KB + logs_kb))
                    find "$dir" \( -name "*.log" -o -name "*.out" \) -type f -delete 2>/dev/null
                    detail "已清空 $dir 下的日志（*.log / *.out，${size}）"
                    did_clean=true
                fi
            fi
        done

        local root_logs
        root_logs=$(find "$PROJECT_ROOT" -maxdepth 1 \( -name "*.log" -o -name "*.out" \) -type f 2>/dev/null)
        if [ -n "$root_logs" ]; then
            if [ "$dry_run" = true ]; then
                info "[DRY-RUN] 将删除根目录日志文件（*.log / *.out）"
            else
                find "$PROJECT_ROOT" -maxdepth 1 \( -name "*.log" -o -name "*.out" \) -type f -delete 2>/dev/null
                detail "已删除根目录日志文件"
                did_clean=true
            fi
        fi
    fi

    # ── --tmp-logs: 清理 /private/tmp/topems*.log（构建/服务临时日志；默认不删）──
    if [ "$clean_tmp_logs" = true ]; then
        local tmp_logs
        tmp_logs=$(find /private/tmp -maxdepth 1 -name "topems*.log" -type f 2>/dev/null)
        if [ -n "$tmp_logs" ]; then
            if [ "$dry_run" = true ]; then
                info "[DRY-RUN] 将删除 /private/tmp/topems*.log:"
                printf '%s\n' "$tmp_logs" | sed 's/^/    /'
            else
                local _lf
                while IFS= read -r _lf; do
                    [ -n "$_lf" ] || continue
                    _acc_freed "$_lf"
                    rm -f "$_lf" 2>/dev/null || true
                done <<< "$tmp_logs"
                detail "已删除 /private/tmp/topems*.log"
                did_clean=true
            fi
        else
            detail "/private/tmp 下无 topems*.log，跳过"
        fi
    fi

    echo ""
    if [ "$dry_run" = true ]; then
        info "[DRY-RUN] 完成。无文件被实际删除。"
    elif [ "$did_clean" = true ]; then
        success "清理完成！"
        echo ""
        # 空间报告：target/ 前后对比 + 磁盘可用
        #   2026-11：只有 --rust 才需要再量一次 target（其它分支删的都是 target 之外的东西），
        #            否则这里又会把 40G 的 target 白扫一遍。
        if [ "$clean_rust" = true ]; then
            local target_after_kb=0
            [ -d "$PROJECT_ROOT/target" ] && target_after_kb=$(_dir_kb "$PROJECT_ROOT/target")
            local freed_kb=$(( target_before_kb - target_after_kb ))
            [ "$freed_kb" -lt 0 ] && freed_kb=0
            info "target/ 占用: $(_fmt_kb "$target_before_kb") → $(_fmt_kb "$target_after_kb")（本次节省 $(_fmt_kb "$freed_kb")）"
        fi
        local total_freed_kb="${_CLEAN_FREED_KB:-0}"
        if [ "$total_freed_kb" -gt 0 ]; then
            info "本次清理合计释放: $(_fmt_kb "$total_freed_kb")"
        fi
        local avail_kb
        avail_kb=$(df -k "$PROJECT_ROOT" 2>/dev/null | awk 'NR==2 {print $4}')
        [ -n "$avail_kb" ] && info "磁盘当前可用: $(awk -v a="$avail_kb" 'BEGIN{printf "%.1fGiB", a/1024/1024}')"
        echo ""
        detail "后续建议:"
        detail "  Rust:    cargo build  (重建 target/)"
        detail "  前端:    pnpm install && pnpm build"
        detail "  Python:  cd cli && python3 -m venv .venv && source .venv/bin/activate && python3 -m pip install -e ."
    else
        warn "未执行任何清理操作。"
        echo "  使用 --dry-run 预览将清理的内容，或指定具体选项如 --rust --cache 等。"
    fi
}

# ============================================================================
# [2026-10-02 A] doctor：多机环境自举（门禁一致性）
# 新机器 / 换机器 / 门禁失效后跑一次：
#   检测 git/lefthook → 注册 git 钩子（pre-commit/pre-push）→ 核对 rust 工具链
#   → sccache（可选）→ lefthook.yml 配置校验 → 提示 sync_base
# 效果：钩子注册在 git 层面（.git/hooks），此后该机任何 git push 都触发
#   本地 pre-push 门禁——TRAE 事故（无门禁机器直推坏提交）的本地根治。
# ============================================================================

doctor_env() {
    local fail=0
    local REPO_ROOT="$SCRIPT_DIR/.."

    echo "==> TOPEMS 环境自检（doctor）"

    echo "    [1/6] git"
    if command -v git &> /dev/null; then
        info "  git: $(git --version)"
    else
        error "  git 未安装 — 请先安装: brew install git"
        fail=1
    fi

    echo "    [2/6] lefthook（本地门禁引擎）"
    local lf=""
    if command -v lefthook &> /dev/null; then
        lf="lefthook"
    else
        lf=$(ls "$REPO_ROOT"/node_modules/.pnpm/lefthook-*/node_modules/lefthook-*/bin/lefthook 2>/dev/null | head -1)
    fi
    if [ -z "$lf" ]; then
        error "  lefthook 未安装 — 安装: brew install lefthook；或 cd $REPO_ROOT && pnpm add -D lefthook"
        fail=1
    else
        info "  lefthook: $("$lf" version 2>/dev/null | head -1 || echo 'found')"

        echo "    [3/6] 注册 git 钩子（pre-commit / pre-push）"
        if (cd "$REPO_ROOT" && "$lf" install) &> /dev/null; then
            if [ -x "$REPO_ROOT/.git/hooks/pre-push" ] && [ -x "$REPO_ROOT/.git/hooks/pre-commit" ]; then
                info "  钩子已注册: .git/hooks/pre-commit + pre-push（此后任何 git push 都触发门禁）"
            else
                error "  钩子文件缺失（lefthook install 声称成功但文件不在）"
                fail=1
            fi
        else
            error "  lefthook install 失败"
            fail=1
        fi
    fi

    echo "    [4/6] rust 工具链（rust-toolchain.toml 锁定 nightly-2026-07-01）"
    if command -v rustup &> /dev/null; then
        local want
        want=$(grep -E '^channel\s*=' "$REPO_ROOT/rust-toolchain.toml" 2>/dev/null | head -1 | sed 's/.*= *"//; s/"$//')
        if [ -z "$want" ]; then
            warn "  rust-toolchain.toml 缺失或 channel 未解析 — 仓库异常，请检查"
        elif rustup toolchain list 2>/dev/null | grep -q "$want"; then
            info "  工具链 $want 已安装"
        else
            warn "  工具链 $want 未安装，尝试安装..."
            if rustup toolchain install "$want" &> /dev/null; then
                info "  $want 安装完成"
            else
                error "  工具链安装失败 — 手动: rustup toolchain install $want"
                fail=1
            fi
        fi
    else
        warn "  rustup 未安装 — 手动: curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh"
    fi

    echo "    [5/6] 编译缓存（sccache，可选）"
    if command -v sccache &> /dev/null; then
        info "  sccache: $(sccache --version | head -1)"
    else
        warn "  sccache 未安装（可选，加速重复编译）— brew install sccache"
    fi

    echo "    [6/6] 配置校验"
    if [ -n "$lf" ] && (cd "$REPO_ROOT" && "$lf" validate) &> /dev/null; then
        info "  lefthook.yml 配置有效"
    else
        error "  lefthook.yml 配置校验失败"
        fail=1
    fi

    if [ "$fail" -eq 0 ]; then
        info "✅ 环境就绪。"
        echo "    下一步（每次开工必跑，新机器必跑）: bash scripts/sync_base.sh"
    else
        error "❌ 环境存在问题，按上述提示修复后重跑: topems doctor"
        return 1
    fi
}

# ============================================================================
# [2026-10-02 C] push：收敛推送入口（先自检门禁，再 git push）
# 用法: topems push [--skip-check] [git push 参数...]
#   --skip-check  跳过前置自检（仅门禁刚全绿、纯传输场景用）
# ============================================================================

push_guard() {
    local skip=false
    local args=()
    local REPO_ROOT="$SCRIPT_DIR/.."
    for arg in "$@"; do
        case "$arg" in
            --skip-check) skip=true ;;
            *) args+=("$arg") ;;
        esac
    done

    if [ "$skip" = false ]; then
        echo "==> push 前自检（门禁钩子 + lefthook 可用性）"
        if [ ! -x "$REPO_ROOT/.git/hooks/pre-push" ] || [ ! -x "$REPO_ROOT/.git/hooks/pre-commit" ]; then
            error "本地门禁钩子未注册 — 先运行: topems doctor"
            return 1
        fi
        if ! command -v lefthook &> /dev/null \
            && [ -z "$(ls "$REPO_ROOT"/node_modules/.pnpm/lefthook-*/node_modules/lefthook-*/bin/lefthook 2>/dev/null | head -1)" ]; then
            error "lefthook 不可用 — 先运行: topems doctor"
            return 1
        fi
        info "  自检通过（钩子已注册、lefthook 可用），进入门禁+传输"
    fi

    echo "==> git push ${args[*]:-}"
    git push "${args[@]}"
}

