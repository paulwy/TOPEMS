#!/usr/bin/env bash
# ──────────────────────────────────────────────────────────────────────────
# 取 PR 基准分支并落地为 refs/remotes/origin/<base>
#
# 用法：
#   bash scripts/ci/fetch-base-ref.sh [base]        # 默认 main
#   bash scripts/ci/fetch-base-ref.sh --selftest    # 反证 5 种宿主故障
#
# 为什么单独成脚本（2027-01-02）：
#   这段逻辑此前内联在 ci-heavy.yml 的 `Fetch base branch for migration gate` 里，
#   已经两次把「宿主侧传输故障」渲染成「代码红」：
#     · 2026-12-29 #2309：shim 短路成功——fetch 退出 0 却不写 FETCH_HEAD，
#       随后 rev-parse 以 exit 128 打穿 set -e；
#     · 2027-01-02 #2737：整步 1.77s 以 exit 128 结束且零 stdout，连自带的 3 次
#       重试都没走到。2027-01-02 用假 git 实测证明：脚本内任何 git 失败都会走满
#       重试并显式打 infra-red，所以那条红发生在 `run:` 之外（详见评估文档待办）。
#   抽出来之后三件事一起解决：
#     1) 单次 fetch 有内建超时——宿主 shim 挂住时不会再占 lane 到 job 级 timeout；
#     2) 所有失败路径统一 `::error title=infra-red::`，不再出现光秃秃的 exit 128；
#     3) --selftest 用假 git 注入 6 种故障，每 PR 在 Gate ST 里跑一遍。
#
#   2027-01-02 #2745 首轮 CI 又暴露一个失败点并就地收敛：fetch 一次就拿到了 sha，
#   但 `git update-ref refs/remotes/origin/main` 失败（残留 *.lock / .git 属主等），
#   整步被判红。基准其实不需要「写 ref」——`check-migrations.mjs` 自 2026-12-07 起
#   就支持 `MIGRATION_BASE_REF` 显式覆盖，且优先级最高。于是改为：
#     · 基准 sha 导出到 `$GITHUB_ENV` 的 `MIGRATION_BASE_REF`（门禁直接吃它）；
#     · update-ref 降级为「尽力而为」，失败只打 warning，不再阻断。
#
# 历史判据（都保留，不要「简化」掉）：
#   · 2026-12-07：check-migrations 的「禁止修改已提交迁移」现在比对基准分支，
#     而本作图默认 fetch-depth: 1（PR 场景只有 merge ref），必须显式补拉基准树，
#     否则工作区干净时该检查恒空转（#394 修改已提交迁移仍一路绿进 main）。
#   · 2026-12-21 #2006：--refmap= 是必须的。显式 refspec 之外宿主 topems-git-shim
#     会重试同一条 fetch（mirror → ghfast → gh-proxy → 直连），第一次已把
#     origin/main 强制更新成浅引用，第二次就撞
#     `fetching ref refs/remotes/origin/main failed: reference already exists`。
#     空 refmap 让 fetch 只写 FETCH_HEAD，重试多少次都不涉及「更新既有 ref」事务。
#   · 2026-12-30：每次尝试前必须删 FETCH_HEAD。actions/checkout 自己写过它（PR 场景
#     指向 merge ref），shim 又「短路成功」时 rev-parse 会读回残留，base ref 被指到
#     merge 提交（= 本 PR 自己的树），迁移门禁退化成「自己比自己」恒绿。
#
# 环境变量（默认值即生产值，改动只走 workflow 的 env）：
#   FETCH_TIMEOUT=90        单次 fetch 的硬超时（秒）
#   FETCH_ATTEMPTS=3        尝试次数
#   FETCH_BACKOFF_BASE=10   第 i 次失败后 sleep i*BASE 秒
#
# 退出码：0 = 已落地 base ref；1 = 宿主侧故障（带 infra-red 注解）；
#         --selftest 失败时非 0
# ──────────────────────────────────────────────────────────────────────────
set -uo pipefail

# ── 自证（--selftest）───────────────────────────────────────────────────────
# 反证判据本身，而不是只证明「脚本能跑」。五种宿主故障各一组，全部在临时仓库里
# 用假 git 注入，不依赖网络：
#   1) 正常：真 git 从本地 bare 取到 → base ref 落地成 bare 的 sha
#   2) 短路：fetch 退出 0 但不写 FETCH_HEAD → 必须走满 3 次并打 infra-red
#   3) 128 ：fetch 退出 128 → 同上（不能光秃秃地 128 收场）
#   4) 挂住：fetch 不返回 → 必须被内建超时打断，整体耗时有上界
#   5) rev-parse 失联：--git-dir 拿不到 → 立刻 infra-red（不再撞 set -e）
#   6) update-ref 撞残留 *.lock：必须降级为 warning、rc 仍为 0（基准走 MIGRATION_BASE_REF）
selftest() {
    local fails=0
    local self_dir tmp bare repo fakebin seed_sha out rc t0 t1 took
    self_dir="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
    # 模板末尾必须是 X（BSD mktemp 用 -t 时同样要求结尾 X；GNU 也只认结尾 X）。
    # 写成 "XXXXXX.XXXXXX" 这类中缀形态时两端都不替换，$repo 建不出来，自证会假红。
    tmp="$(mktemp -d "${TMPDIR:-/tmp}/topems-fetch-base-selftest.XXXXXX")"
    # 真 git 用哪个：LAN 镜像宿主上 /usr/bin/git 是 shim（真身 /usr/bin/git.real），
    # 普通开发机/CI 上根本没有 git.real。这里优先 git.real，没有就取 PATH 上 git 的
    # 绝对路径——测试期间 PATH 前面会插假 git，所以必须用绝对路径，不能裸写 git。
    if [ -z "${GIT_BIN:-}" ]; then
        if [ -x /usr/bin/git.real ]; then
            GIT_BIN=/usr/bin/git.real
        else
            GIT_BIN="$(command -v git || true)"
        fi
    fi
    # 导出给假 git（FAKEGIT 末尾 `exec "$GIT_BIN" "$@"` 要把非 fetch 的调用转给真 git；
    # 不导出的话子进程里 GIT_BIN 为空，exec 一个空命令 → 全部 git 调用失败，
    # 自证会以「rev-parse --git-dir 失联」假红收场）。
    export GIT_BIN
    if [ -z "$GIT_BIN" ] || [ ! -x "$GIT_BIN" ]; then
        echo "[fetch-base-selftest] FAIL 找不到可用的真 git（GIT_BIN 未设置且 PATH 无 git）" >&2
        rm -rf "$tmp"
        return 1
    fi

    bare="$tmp/bare.git"
    repo="$tmp/repo"
    fakebin="$tmp/bin"

    "$GIT_BIN" init -q --bare "$bare" >/dev/null 2>&1
    "$GIT_BIN" init -q -b main "$repo" >/dev/null 2>&1
    (
        cd "$repo" || exit 1
        "$GIT_BIN" -c user.name=selftest -c user.email=selftest@local \
            commit -q --allow-empty -m seed >/dev/null 2>&1
        "$GIT_BIN" remote add origin "$bare" >/dev/null 2>&1
        "$GIT_BIN" push -q origin main >/dev/null 2>&1
    ) || true
    seed_sha="$("$GIT_BIN" -C "$repo" rev-parse main 2>/dev/null || true)"
    if [ -z "$seed_sha" ]; then
        echo "[fetch-base-selftest] FAIL 临时仓库构造失败（无法给判据喂输入）" >&2
        rm -rf "$tmp"
        return 1
    fi

    mkdir -p "$fakebin"
    cat > "$fakebin/git" <<'FAKEGIT'
#!/usr/bin/env bash
case "${FAKE_MODE:-}" in
    short) [ "$1" = "fetch" ] && exit 0 ;;
    fetch128) [ "$1" = "fetch" ] && exit 128 ;;
    # 用 exec 顶掉假 git 自己，别再让 case 走完落到下面的 exec 真 git：
    # ① 若不 exit，超时器打断 sleep 后 bash 还活着，会继续 exec 真 git —— 「挂住」
    #    这一例变成「真取回成功」，判据被证伪成 rc=0（2027-01-02 macOS 实测）；
    # ② 若只 `sleep 30; exit`，bash 等前台子进程睡完才退，TERM 打不到 sleep，
    #    3 次重试拖成 93s（同一次实测）。exec 让 sleep 直接成为被超时的那个进程。
    hang) if [ "$1" = "fetch" ]; then exec sleep 30; fi ;;
    gdirfail)
        [ "$1" = "rev-parse" ] && [ "$2" = "--git-dir" ] && exit 128
        ;;
esac
exec "$GIT_BIN" "$@"
FAKEGIT
    chmod +x "$fakebin/git"

    expect() {
        local label="$1" mode="$2" want_rc="$3" want_re="$4" max_secs="$5"
        t0=$(date +%s)
        if [ -n "$mode" ]; then
            out="$(cd "$repo" && GITHUB_ENV="$tmp/github_env" FAKE_MODE="$mode" \
                PATH="$fakebin:$PATH" FETCH_TIMEOUT=2 FETCH_BACKOFF_BASE=1 FETCH_ATTEMPTS=3 \
                bash "$self_dir/fetch-base-ref.sh" main 2>&1)"
        else
            out="$(cd "$repo" && GITHUB_ENV="$tmp/github_env" FETCH_TIMEOUT=30 \
                FETCH_BACKOFF_BASE=1 bash "$self_dir/fetch-base-ref.sh" main 2>&1)"
        fi
        rc=$?
        t1=$(date +%s)
        took=$((t1 - t0))
        if [ "$rc" -ne "$want_rc" ]; then
            echo "[fetch-base-selftest] FAIL ${label}：rc=${rc} 期望 ${want_rc}" >&2
            printf '%s\n' "$out" | tail -8 >&2
            fails=$((fails + 1))
            return
        fi
        if ! grep -qE "$want_re" <<<"$out"; then
            echo "[fetch-base-selftest] FAIL ${label}：输出不含 ${want_re}" >&2
            printf '%s\n' "$out" | tail -8 >&2
            fails=$((fails + 1))
            return
        fi
        if [ "$max_secs" -gt 0 ] && [ "$took" -gt "$max_secs" ]; then
            echo "[fetch-base-selftest] FAIL ${label}：耗时 ${took}s 超过上界 ${max_secs}s（内建超时未生效）" >&2
            fails=$((fails + 1))
        fi
    }

    # 1) 正常路径：MIGRATION_BASE_REF 必须真的导出成 bare 的 sha（这是门禁真正吃的入口）
    (cd "$repo" && "$GIT_BIN" update-ref -d refs/remotes/origin/main) >/dev/null 2>&1 || true
    rm -f "$tmp/github_env"
    expect "正常取回" "" 0 'base ref main -> ' 30
    if ! grep -q "MIGRATION_BASE_REF=${seed_sha}" "$tmp/github_env" 2>/dev/null; then
        echo "[fetch-base-selftest] FAIL 正常取回：GITHUB_ENV 未写入 MIGRATION_BASE_REF=${seed_sha}" >&2
        fails=$((fails + 1))
    fi
    local got
    got="$("$GIT_BIN" -C "$repo" rev-parse refs/remotes/origin/main 2>/dev/null || true)"
    if [ "$got" != "$seed_sha" ]; then
        echo "[fetch-base-selftest] FAIL 正常取回：兼容 ref 指向 ${got:-空}，期望 ${seed_sha}" >&2
        fails=$((fails + 1))
    fi

    # 2) 短路成功：3 次重试 + infra-red，且不能冒充代码红（不再出现裸 exit 128）
    expect "短路成功（fetch rc=0 但不写 FETCH_HEAD）" short 1 'infra-red' 60
    expect "短路成功的重试次数" short 1 '3/3' 60

    # 3) fetch 返回 128
    expect "fetch 返回 128" fetch128 1 'infra-red' 60

    # 4) fetch 挂住：内建超时必须把它打断（3 次 × 2s + 退避 3s ≪ 20s）
    expect "fetch 挂住（内建超时）" hang 1 'infra-red' 20

    # 5) rev-parse --git-dir 失联：立刻 infra-red，不撞 set -e
    expect "rev-parse 失联" gdirfail 1 'infra-red' 10

    # 6) update-ref 撞残留锁：必须降级成 warning、rc 仍为 0
    #    （2027-01-02 #2745 真实事故：fetch 一次拿到 sha，update-ref 却失败把整步判红。
    #     基准现在走 MIGRATION_BASE_REF，ref 只是兼容落地，失败不该阻断门禁。）
    mkdir -p "$repo/.git/refs/remotes/origin"
    : > "$repo/.git/refs/remotes/origin/main.lock"
    expect "update-ref 撞残留锁（降级为 warning）" "" 0 'update-ref' 30
    rm -f "$repo/.git/refs/remotes/origin/main.lock"

    rm -rf "$tmp"
    if [ "$fails" -ne 0 ]; then
        echo "[fetch-base-selftest] SELFTEST FAIL（${fails} 项）" >&2
        return 1
    fi
    echo "[fetch-base-selftest] SELFTEST PASS：正常取回（MIGRATION_BASE_REF 已导出）/ 短路 / 128 / 挂住超时 / rev-parse 失联 / update-ref 撞锁降级 六种情形全部按判据判红或放行"
    return 0
}

if [ "${1:-}" = "--selftest" ]; then
    selftest
    exit $?
fi

BASE="${1:-main}"
FETCH_TIMEOUT="${FETCH_TIMEOUT:-90}"
ATTEMPTS="${FETCH_ATTEMPTS:-3}"
BACKOFF_BASE="${FETCH_BACKOFF_BASE:-10}"

infra_red() {
    echo "::error title=infra-red::[infra-red] $*"
    exit 1
}

git_dir="$(git rev-parse --git-dir 2>/dev/null || true)"
if [ -z "$git_dir" ]; then
    infra_red "git rev-parse --git-dir 失联（不在 git 工作区，或宿主 shim 短路），无法取基准分支 ${BASE}"
fi

echo "fetch base ${BASE}：git_dir=${git_dir} timeout=${FETCH_TIMEOUT}s attempts=${ATTEMPTS}"

ok=0
sha=""
i=1
while [ "$i" -le "$ATTEMPTS" ]; do
    rm -f "${git_dir}/FETCH_HEAD" 2>/dev/null || true
    rc=0
    timeout "$FETCH_TIMEOUT" git fetch --no-tags --depth=1 --refmap= origin "refs/heads/${BASE}" || rc=$?
    sha="$(git rev-parse --verify -q 'FETCH_HEAD^{commit}' 2>/dev/null || true)"
    if [ -n "$sha" ]; then
        ok=1
        break
    fi
    if [ "$i" -lt "$ATTEMPTS" ]; then
        echo "::warning::git fetch ${BASE} 第 ${i}/${ATTEMPTS} 次未拿到 FETCH_HEAD（fetch rc=${rc}），退避 $((i * BACKOFF_BASE))s"
        sleep $((i * BACKOFF_BASE))
    else
        echo "::warning::git fetch ${BASE} 第 ${i}/${ATTEMPTS} 次未拿到 FETCH_HEAD（fetch rc=${rc}），不再重试"
    fi
    i=$((i + 1))
done

if [ "$ok" -ne 1 ]; then
    infra_red "git fetch ${BASE} 连续 ${ATTEMPTS} 次失败（宿主侧传输，不是代码结论）"
fi

# 落地：基准 sha 走 MIGRATION_BASE_REF（check-migrations.mjs 的最高优先级入口，2026-12-07 起支持），
# 不依赖写 refs —— .git 属主、浅仓库、残留 *.lock 都不会再让这一步失败（2027-01-02 #2745）。
if [ -n "${GITHUB_ENV:-}" ]; then
    printf 'MIGRATION_BASE_REF=%s\n' "$sha" >> "$GITHUB_ENV"
else
    echo "::warning::未设置 GITHUB_ENV，基准 sha 只能留在日志里（本地手动运行可忽略）"
fi

# 兼容落地：仍尽量写 refs/remotes/origin/<base>（供别处按 ref 名取基准的老用法），失败只告警。
if ! uref_err="$(git update-ref "refs/remotes/origin/${BASE}" "$sha" 2>&1 >/dev/null)"; then
    echo "::warning::update-ref refs/remotes/origin/${BASE} 失败（不阻断：基准已由 MIGRATION_BASE_REF 传递）：${uref_err%%$'\n'*}"
fi
echo "base ref ${BASE} -> ${sha:0:9}"
