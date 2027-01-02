#!/bin/bash
# ──────────────────────────────────────────────────────────────────────────
# 门禁自证统一入口（Gate ST）
#
# 「门禁自己静默失效」是这个仓库踩过最多的一类坑（恒 SKIP、假红、空转）。
# 每条门禁补 --selftest 只解决一半：没人跑就等于没有。本脚本把各门禁的自证
# 串成一条命令，CI 与本地共用：
#
#   bash scripts/ci/run-gate-selftests.sh
#
# 退出码：0 = 全部自证通过；1 = 任一自证失败
# ──────────────────────────────────────────────────────────────────────────
set -uo pipefail

cd "$(dirname "${BASH_SOURCE[0]}")/../.." || exit 1

# 判据里有一批本身就是 python（依赖 PyYAML 等第三方包）。CI 上依赖齐全，本机系统
# python3 却常常没有：2026-12-20 实测裸跑，142 项里 2 项报 ModuleNotFoundError
# （自证覆盖率基线、迁移台账结构），把「环境缺包」伪装成门禁红，噪音会盖住真失败。
# 所以有仓库 .venv 且能 import yaml 时，把它前置到 PATH 与 CI 拉齐；没有就维持原样。
if [ -x .venv/bin/python ]; then
    if .venv/bin/python -c 'import yaml' >/dev/null 2>&1; then
        export PATH="$PWD/.venv/bin:$PATH"
        echo "── 环境：python3 → $(command -v python3)（仓库 .venv）"
    else
        echo "⚠️  .venv/bin/python 缺 PyYAML，沿用系统 python3；依赖 YAML 的判据可能假红"
    fi
fi

fails=0
total=0
# 自证标记：自证输出必须自己声明是自证，否则「静默忽略 --selftest、rc=0」的空转项
# 会被当成通过（2026-12-07 实测 audit_menu_consistency.py 就是这么空转的）。
SELFTEST_MARK_RE='selftest|自证|probe|探针|判红|双向'

# 单项自证的硬上限（秒）。这里是 pre-push 与 CI 共用的入口，任一项挂住（等网络、等锁、
# 死循环、npm/pip 卡在下载）都会让**整条入口**一起挂死：本地表现为「推不出去、且没有
# 任何输出说明卡在哪」，CI 上表现为 job 级 timeout 被杀、check 记 cancelled，同样定位
# 不到项。2027-01-02 实测：把某一项换成 `sleep 100`，只有外层 20 秒硬超时能杀掉它，
# 日志停在那一项的 label 上、全文没有任何「超时」字样。
# 300 秒是量出来的：全量 154 项里最慢的一项在 1 秒量级（`SECONDS` 精度下无一项超过 2 秒），
# 留两个数量级余量给冷启动与慢宿主；真要调，用环境变量覆盖，不要改这里的默认值。
GATE_ST_ITEM_TIMEOUT="${GATE_ST_ITEM_TIMEOUT:-300}"
run() {
    local label="$1"
    shift
    total=$((total + 1))
    echo "── ${label}"
    local out rc
    # --kill-after：先 SIGTERM 让常规脚本自己收尾；10 秒还不走再 SIGKILL，
    # 免得「忽略 SIGTERM 的挂住项」把入口继续拖住。
    out=$(timeout --kill-after=10 "$GATE_ST_ITEM_TIMEOUT" "$@" 2>&1)
    rc=$?
    if [ $rc -eq 124 ] || [ $rc -eq 137 ]; then
        # 超时时被杀的进程往往一个字都没写出来，所以这里不能只 tail —— 得先把「是哪一项、
        # 超过多少秒」说清楚，否则界面与日志里都看不出卡点（本改动就是为解决这个）。
        printf '%s\n' "$out" | tail -20
        echo "❌ ${label} 自证超时（>${GATE_ST_ITEM_TIMEOUT}s，已强杀；被杀项可能无输出）：$*" >&2
        fails=$((fails + 1))
        return
    fi
    if [ $rc -ne 0 ]; then
        printf '%s\n' "$out" | tail -60
        echo "❌ ${label} 自证失败：$*" >&2
        fails=$((fails + 1))
        return
    fi
    # 用 here-string 而非 `printf | grep -q`：grep -q 命中即提前退出，大输出时
    # printf 会收到 SIGPIPE；在 pipefail 下管道状态为 141，`if !` 会把“已命中”
    # 误判成“无标记/空转”（#1824/#1825 实测：翻译表单值 selftest 输出较大时间歇假红）。
    if ! grep -qiE "$SELFTEST_MARK_RE" <<<"$out"; then
        printf '%s\n' "$out" | tail -20
        echo "❌ ${label} 自证无标记（疑似空转：rc=0 但没跑断言）：$*" >&2
        fails=$((fails + 1))
    fi
}

# 本入口自己的自证：四项假门禁（正常 / 非零退出 / 挂住 / 无标记），验证 run() 的四条结论。
# 不把自己挂进下面的列表（会递归），runner 自身在 coverage 里是显式豁免项。
selftest() {
    # tmp 故意是全局：EXIT trap 在函数返回后才跑，`set -u` 下引用已出作用域的 local 会
    # 直接 unbound 报错（首次实测就是这样，自证 PASS 之后又炸出一行、退出码变 1）。
    local chk=0 t0 dt
    tmp=$(mktemp -d)
    trap 'rm -rf "$tmp"' EXIT
    printf '#!/usr/bin/env bash\necho "selftest ok：假门禁正常返回"\n' > "$tmp/ok.sh"
    printf '#!/usr/bin/env bash\necho "selftest bad：假门禁红了"\nexit 3\n' > "$tmp/bad.sh"
    printf '#!/usr/bin/env bash\nsleep 5\necho "selftest hang：假门禁本应被超时杀掉"\n' > "$tmp/hang.sh"
    chmod +x "$tmp/ok.sh" "$tmp/bad.sh" "$tmp/hang.sh"

    # 2 秒阈值 + sleep 5：既能触发超时，又让本自证自己只跑两秒左右。
    GATE_ST_ITEM_TIMEOUT=2
    fails=0; total=0

    run "假门禁 A·正常（rc=0 + 有标记）" bash "$tmp/ok.sh" > "$tmp/a.log" 2>&1
    [ "$fails" -eq 0 ] || { echo "[gate-st-selftest] FAIL A：正常项被判红" >&2; chk=$((chk+1)); }

    run "假门禁 B·非零退出" bash "$tmp/bad.sh" > "$tmp/b.log" 2>&1
    [ "$fails" -eq 1 ] || { echo "[gate-st-selftest] FAIL B：rc=3 未判红（fails=${fails}）" >&2; chk=$((chk+1)); }
    grep -q "自证失败" "$tmp/b.log" || { echo "[gate-st-selftest] FAIL B2：失败文案缺『自证失败』" >&2; chk=$((chk+1)); }

    t0=$SECONDS
    run "假门禁 C·挂住" bash "$tmp/hang.sh" > "$tmp/c.log" 2>&1
    dt=$((SECONDS - t0))
    [ "$fails" -eq 2 ] || { echo "[gate-st-selftest] FAIL C：挂住项未判红（fails=${fails}）" >&2; chk=$((chk+1)); }
    grep -q "自证超时" "$tmp/c.log" || { echo "[gate-st-selftest] FAIL C2：超时文案缺『自证超时』（真挂死时无法定位）" >&2; chk=$((chk+1)); }
    [ "$dt" -le 6 ] || { echo "[gate-st-selftest] FAIL C3：超时未生效，耗时 ${dt}s" >&2; chk=$((chk+1)); }
    grep -q "selftest hang" "$tmp/c.log" && { echo "[gate-st-selftest] FAIL C4：挂住项居然跑完了，超时阈值没起作用" >&2; chk=$((chk+1)); }

    run "假门禁 D·rc=0 但无自证标记" bash -c 'echo hi' > "$tmp/d.log" 2>&1
    [ "$fails" -eq 3 ] || { echo "[gate-st-selftest] FAIL D：空转项未判红（fails=${fails}）" >&2; chk=$((chk+1)); }
    grep -q "无标记" "$tmp/d.log" || { echo "[gate-st-selftest] FAIL D2：无标记文案缺失" >&2; chk=$((chk+1)); }

    if [ "$chk" -ne 0 ]; then
        echo "[gate-st-selftest] SELFTEST FAIL（${chk} 项）" >&2
        return 1
    fi
    echo "[gate-st-selftest] SELFTEST PASS：正常放行 / 非零退出判红 / 挂住 2 秒被杀且文案含『自证超时』 / 无标记判红，四项都按判据落地"
    return 0
}

if [ "${1:-}" = "--selftest" ]; then
    selftest
    exit $?
fi

run "base64 覆盖判定（判红/放行）" python3 scripts/ci/check-base64-payload.py --selftest
run "合并绕过台账（带红合入必须留痕）" node scripts/ci/check-merge-bypass-ledger.mjs --selftest
run "自证覆盖率基线（不得回退）" python3 scripts/ci/gate-selftest-coverage.py --check
run "CI 测试库初始化（参数契约 / 锚点资产 / 角色标识符）" bash scripts/ci/init-test-db.sh --selftest
run "请求事务内写入后返回非 2xx（日志文案/注释不算写、别名 UPDATE 算写）" python3 scripts/ci/check-txn-write-non2xx.py --selftest
run "租户上下文 R2（受守卫 Db 池豁免 / 裸池仍判红）" node scripts/ci/check-tenant-context.cjs --selftest
run "i18n 硬编码中文扫描器" node scripts/ci/check-i18n.cjs --selftest
run "allow 名单防腐化" node scripts/ci/check-allowlist-integrity.mjs --selftest
run "CODEOWNERS 路径 owner 集合 + 别名默认值一致性 + 批准人∩owner" node scripts/ci/check-codeowners-paths.mjs --selftest
run "合并审计审批构成判据（集内/集外 × 零审批/自批/互批/集外批 × 台账对账）" node scripts/ci/merge-audit-criteria.mjs --selftest
run "合并保护审计（ruleset 八条判据 / legacy 回滚路径 / 空对象不误判）" node scripts/ci/check-merge-protection.mjs --selftest
run "并发策略（长跑作业不得被 cancel / 分片必须不取消）" python3 scripts/ci/check-concurrency-policy.py --selftest
run "门禁运行面覆盖（lefthook↔CI 差集登记放行 / 未登记判红）" python3 scripts/ci/check-gate-ci-coverage.py --selftest
run "shell 变量后紧跟全角标点（判红/花括号放行/注释与转义放行）" python3 scripts/ci/check-bash-var-cjk-punct.py --selftest
run "workflow node-version 主版本别名（别名判红/精确版本与表达式放行）" python3 scripts/ci/check-node-version-pin.py --selftest
run "源码被 base64 整文件覆盖（正常源码放行/被覆盖判红 双向）" python3 scripts/ci/check-base64-payload.py --selftest
run "Docker 构建上下文（patch 依赖必须进上下文/缺 COPY 命中/--from 不计）" python3 scripts/ci/check-docker-build-context.py --selftest
run "被复用路由 crate 的 /api 前缀（硬编码命中/相对写法放行/注释不算）" python3 scripts/ci/check-reused-route-prefix.py --selftest
run "租户上下文 R2（受守卫 Db 池豁免/裸池判红/fail-closed/CRLF）" node scripts/ci/check-tenant-context.cjs --selftest
run "请求事务内写入后返回非 2xx（日志文案不算写/真写入无 rollback 判红）" python3 scripts/ci/check-txn-write-non2xx.py --selftest
run "通知/IM/邮件 STUB 与真路由碰撞（归一化路径/同名不同方法放行）" node scripts/ci/check-notification-stub-collision.mjs --selftest
run "软删谓词 AND/OR 优先级（OR 在前/在后都判红，include_deleted 开关放行）" node scripts/ci/check-soft-delete-precedence.cjs --selftest
run "infra 红自动重跑（代码类红/超次数/超窗口/巡检自身一律不重跑）" python3 scripts/ci/rerun-infra-failures.py --selftest
run "runner 标签契约（拼错/孤儿/单点/同集合）" python3 scripts/ci/check-runner-labels.py --selftest
run "systemd 基线清单（sha 不符/源缺失/unit 未登记）" python3 scripts/ci/check-systemd-manifest.py --selftest
run "shellcheck 回归防线" bash scripts/ci/check-shellcheck.sh --selftest
run "gitleaks 全历史守卫" bash scripts/ci/check-gitleaks-full.sh --selftest
run "业务域运行态探活" bash scripts/dev/domain-probe.sh --selftest
run "迁移台账结构" python3 scripts/ci/check-manifest-yaml.py --selftest
run "已应用迁移不可变" python3 scripts/ci/check-migration-immutability.py --selftest
# 账本快照：导出/发布都要能自证——判据错了只会「静默产出空快照」，而消费方会把
# 「空账本」误读成「什么都没应用」。导出侧验版本 0/重复/unbound/空输入，发布侧验
# 单文件分支、force 更新、回读一致与拒绝面。
run "账本快照导出（版本口径 / 重复 / unbound / 空账本拒写）" python3 scripts/ci/export-migration-ledger.py --selftest
run "账本快照发布（单文件分支 / force 更新 / 回读一致 / 拒发面）" python3 scripts/ci/publish-ledger-snapshot.py --selftest
run "派生资产巡检脚本" bash scripts/ci/regen-derived.sh --selftest
run "OpenAPI 地板线" node scripts/ci/spec-floor-check.mjs --selftest
run "swagger-ui 离线包" bash scripts/ci/check-swagger-ui-vendor.sh --selftest
run "sqlx 离线缓存新鲜度" node scripts/ci/check-sqlx-cache-freshness.cjs --selftest
run "业务代码 search_path" node scripts/ci/check-search-path.mjs --selftest
run "运行期 DDL" node scripts/ci/check-runtime-ddl.mjs --selftest
run "硬编码口令" node scripts/ci/check-hardcoded-passwords.mjs --selftest
run "图标完整性" node scripts/ci/check-icons.cjs --selftest
run "破坏性 SQL 守卫" node scripts/ci/check-destructive-sql.mjs --selftest
run "兜底路由与真 handler 冲突（启动期 panic）" node scripts/ci/check-notification-stub-collision.mjs --selftest
run "请求事务复用" node scripts/ci/check-request-txn.mjs --selftest
run "软删谓词 AND/OR 优先级（OR 在前/在后都判红，include_deleted 开关放行）" node scripts/ci/check-soft-delete-precedence.cjs --selftest
run "运行期权限自举" node scripts/ci/check-no-runtime-permission-insert.mjs --selftest
run "迁移归档/判读表" node scripts/ci/check-migration-archive.mjs --selftest
run "池连接取用" node scripts/ci/check-pool-acquire.mjs --selftest
run "定向迁移命名" node scripts/ci/check-directed-migrations.mjs --selftest
run "schema 边界" node scripts/ci/check-schema-boundary.cjs --selftest
run "API 边界" node scripts/ci/check-api-boundary.cjs --selftest
run "真实模块租户中间件" node scripts/ci/check-real-module-tenant-middleware.mjs --selftest
run "错误出口" node scripts/ci/check-error-handling.cjs --selftest
run "租户数据一致性" node scripts/ci/check-tenant-integrity.mjs --selftest
run "scope 调用面" node scripts/ci/check-scope-api.mjs --selftest
run "导航↔路由" node scripts/ci/check-nav-route.cjs --selftest
run "seed 质量" node scripts/ci/check-seed-quality.mjs --selftest
run "aria-label 覆盖" node scripts/ci/check-a11y.cjs --selftest
run "设计令牌" node scripts/ci/check-design-tokens.cjs --selftest
run "glossary 术语" node scripts/ci/verify-glossary.cjs --selftest
run "schema 前缀" node scripts/ci/check-schema-prefix.mjs --selftest
run "配置真相源" node scripts/ci/check-config-sources.cjs --selftest
run "可空×非Option" node scripts/ci/check-nullable-mapping.mjs --selftest
run "prod 迁移入口" node scripts/ci/check-prod-migration-entry.mjs --selftest
run "OpenAPI 空 security 棘轮" python3 scripts/ci/check-openapi-security-ratchet.py --selftest
run "注解路径↔挂载" python3 scripts/ci/check-route-annotation-paths.py --selftest
run "cargo -p 包名" python3 scripts/ci/check-cargo-pkg-names.py --selftest
run "注解权限码↔真实门" python3 scripts/ci/check-annotation-gate-consistency.py --selftest
run "route-graph 同源二进制" bash scripts/ci/ensure-route-graph.sh --selftest
run "legacy 清单差额" node scripts/ci/spec-legacy-check.mjs --selftest
run "_doc_ 占位清单" node scripts/ci/spec-doc-placeholder-check.mjs --selftest
run "operationId 唯一性" node scripts/ci/spec-operation-id-check.mjs --selftest
run "空 handler" node scripts/ci/check-empty-handlers.mjs --selftest
run "翻译表单值" node scripts/ci/check-translated-form-values.mjs --selftest
run "schema 翻译值" node scripts/ci/check-schema-translated-values.mjs --selftest
run "axum 层序" node scripts/ci/check-axum-layer-order.cjs --selftest
run "基线完整性" node scripts/ci/check-baseline-integrity.mjs --selftest
run "受影响 crate 收窄（浅仓两点差分，PR 上不得恒回落 workspace）" node scripts/ci/rust-affected.mjs --selftest
run "聚合 OpenAPI 棘轮" node scripts/ci/check-openapi-aggregated.cjs --selftest
run "GROUP2 三向端口" node scripts/ci/check-group2-services.cjs --selftest
run "零租户写入源" node scripts/ci/check-tenant-write-sources.cjs --selftest
run "池直连+系统身份" python3 scripts/ci/check-pool-direct-system-scope.py --selftest
run "依赖审计" node scripts/ci/check-dependency-audit.cjs --selftest
run "OpenAPI 覆盖率" node scripts/ci/check-openapi-coverage.cjs --selftest
run "utoipa 请求体声明" node scripts/ci/check-openapi-request-body.mjs --selftest
run "RLS 策略形态" bash scripts/ci/check-rls-policy-shape.sh --selftest
# RLS 策略快照契约：判据是逐字比对，漏掉策略的任一字段就等于「策略被放宽也放行」。
run "RLS 策略快照契约（逐字/双向/对称）" node scripts/ci/check-rls-policy-snapshot.mjs --selftest
run "RLS 策略快照生成器（空判据/落盘往返/确定性）" node scripts/ci/gen-rls-policy-snapshot.mjs --selftest
run "状态目录（CHECK 值解析 + 漂移判据双向）" node scripts/ci/dump-status-checks.mjs --selftest
run "菜单权限码" node scripts/ci/check-menu-permission-codes.mjs --selftest
run "test-ignore 必须写原因" node scripts/ci/check-test-ignore-reason.mjs --selftest
run "search_path 必须带 env" node scripts/ci/check-search-path-env.mjs --selftest
run "模块写入对等" node scripts/ci/check-module-write-parity.mjs --selftest
run "rust 审计不变量" python3 scripts/ci/check-rust-audit-invariants.py --selftest
run "前端 mock 兜底" node scripts/ci/check-frontend-mock-fallback.mjs --selftest
run "demo 路由只进开发环境" node scripts/ci/check-dev-only-demo-routes.mjs --selftest
run "静默兜底" node scripts/ci/check-silent-fallback.mjs --selftest
run "Query 入参丢弃" node scripts/ci/check-query-param-discard.cjs --selftest
run "stale base" bash scripts/ci/check-stale-base.sh --selftest < /dev/null
run "本次变更判据（merge 上不把上游当新增）" bash scripts/ci/diff-base.sh --selftest
run "仓库层 nil 租户绑定" node scripts/ci/check-repo-tenant-nil-bind.cjs --selftest
run "账本核销（owner/超期/陈旧键）" node scripts/ci/check-ledger-staleness.mjs --selftest
run "launchd 明文密钥" bash scripts/ci/check-launchd-secrets.sh --selftest
run "本机 pg_hba 认证策略" bash scripts/ci/check-pg-auth-hardening.sh --selftest
run "推送 URL 明文凭证" bash scripts/ci/check-push-url.sh --selftest
run "菜单前后端对账" python3 scripts/audit_menu_consistency.py --selftest
run "上游重复依赖" python3 scripts/ci/check-duplicate-upstream.py --selftest
run "docker 构建上下文" python3 scripts/ci/check-docker-build-context.py --selftest
run "配置一致性" python3 scripts/dev/check-config-consistency.py --selftest
run "迁移清单生成" bash scripts/migration/gen-manifest.sh --selftest
run "账本 DDL 漂移" bash scripts/ci/check-ledger-ddl-drift.sh --selftest
run "迁移插入形态" bash scripts/ci/check-migration-insert-shape.sh --selftest
run "bootstrap schema 覆盖" python3 scripts/db/check-bootstrap-schema-coverage.py --selftest
run "cargo 变更执行器" bash scripts/ci/run-cargo-changed.sh --selftest
run "status 词表" node scripts/audit-status-vocabulary.mjs --selftest
run "status 出处" node scripts/ci/check-status-provenance.mjs --selftest
run "status 前后端一致" python3 scripts/audit-status-fe-be-parity.py --selftest
run "status 流转闭环" python3 scripts/audit-status-flow-closure.py --selftest
run "影子副本" node scripts/check-shadow-copies.mjs --selftest
run "auth cookie 加固" node scripts/check-auth-cookie-hardening.mjs --selftest
run "RLS grant 上下文" node scripts/ci/check-rls-grant-context.cjs --selftest
run "复用路由前缀" python3 scripts/ci/check-reused-route-prefix.py --selftest
run "迁移顺序" python3 scripts/ci/check-migration-order.py --selftest
run "workflow 禁止注入 git 镜像地址" python3 scripts/ci/check-no-git-mirror-env.py --selftest
# SQL 占位符错位（PR #2040）：判据必须能证明「$10 抢在 $8 前面」被判红、
# 复用占位符 / 无列清单 / 单参数不被误伤，否则它只是一份永远 PASS 的摆设。
run "SQL INSERT 占位符同序" python3 scripts/ci/check-sql-insert-param-order.py --selftest
# #1953 只修了解析器（`- id:` 首行、重试阶梯），但这个判据此前没有任何执行入口：
# 不跑的 gate 等于没有，故接进 Gate ST。
run "continue-on-error 聚合判定（缺 id / 无汇总 / 无 always）" node scripts/ci/check-nonblocking-aggregation.mjs --selftest
run "501 契约⇄实现" python3 scripts/ci/check-501-contract-coverage.py --selftest
run "P6 页面→API 声明解析" node scripts/p6-api-audit-v5.cjs --selftest
run "decode 契约" node scripts/ci/check-decode-contract.mjs --selftest
run "schema 防御" node scripts/migration/check-schema-defense.mjs --selftest
run "design tokens 全量" node scripts/check-design-tokens.mjs --selftest
run "CSS 变量死引用（未定义且无回退必须判红 / 动态拼接名不误判）" node scripts/check-css-vars.mjs --selftest
run "token 分层冲突" node scripts/check-token-layers.mjs --selftest
run "公共写路由" node scripts/audit-public-write-routes.mjs --selftest
run "前端权限码" node scripts/audit-fe-permission-codes.mjs --selftest
run "portal 前端覆盖" node scripts/audit-portal-frontend-coverage.mjs --selftest
run "portal 内存态存储" python3 scripts/audit-portal-memory-store.py --selftest
run "portal REST 消费者" python3 scripts/audit-memory-store-endpoints.py --selftest
run "权限三向对账" python3 scripts/audit_permission_consistency.py --selftest
run "菜单权限码对齐" python3 scripts/ci/check-menu-permission-alignment.py --selftest
run "WMS 锁预算" python3 scripts/audit-wms-lock-budget.py --selftest
run "WMS 提交后发布（反证）" python3 scripts/audit-wms-post-commit-publish.py --probe
run "取基准分支（短路 / 128 / 挂住超时 / rev-parse 失联 五条反证）" bash scripts/ci/fetch-base-ref.sh --selftest
run "长跑失败归因（全 infra / 非 infra / 无失败 step / 读不到 / 明细为空 / 重试 / 两条反例）" bash scripts/ci/heavy-failure-attribution.sh --selftest
run "迁移事务块（反证）" python3 scripts/ci/check-migration-txn-blocks.py --probe
run "shell pipefail+grep -q（反证）" python3 scripts/ci/check-shell-pipefail-grepq.py --probe
run "status 写入值对齐（反证）" python3 scripts/audit-status-code-vs-check.py --probe
run "status 生成型判据（mutation 反证）" python3 scripts/ci/selftest-status-generators.py
run "status 候选应用器" python3 scripts/apply-status-candidates.py --selftest
run "菜单全局租户键（零 UUID vs NULL）" node scripts/ci/check-core-menu-tenant.mjs --selftest
run "K 缺陷登记条目结构（重号/撞编号/缺状态/--new 自动取号）" node scripts/ci/check-gate-defect-entries.mjs --selftest
# 构建身份链路：判据跨 Rust/Dockerfile/发布脚本三段，必须验「改坏也能判红」
run "构建身份链路（漏注入/写 unknown/丢 ARG/不注入 sha）" node scripts/ci/check-build-identity.mjs --selftest

# 合并判定脚本：它决定「能不能合」，自证必须进 CI。判定只读 state=，退出码不承载结论；
# 自证本身失败才返回非 0（rc=1），所以这里可以用退出码直接判红。
run "合并脚本 CI 四分类（cancelled≠红 / 读不到算 error）" bash scripts/pr-merge.sh 0 --selftest
run "PR 失败归类（infra / cascade / code / unknown；零 step 与只结算 Set up job 都算未进入执行）" bash scripts/pr-infra-report.sh --selftest
# 降级判据判错的方向是「少跑门禁」（改门禁的 PR 反而不被门禁校验），
# 所以两侧都要反证：白名单内的运维 .sh 降级、门禁脚本与非 .sh 一律全量。
run "PR 降级判定（默认全算门禁 / 白名单只收 .sh / pr-merge.sh 不降级）" bash scripts/ci/classify-pr-scripts.sh --selftest
# 两份 workflow 的同名过滤器（gate_scripts）必须逐条一致：漂移的方向是「一侧省了、另一侧照排」
# 或反向漏跑，两种都不会自己报错。判据只比条目集合，注释不参与。
run "过滤器定义双份一致（gate_scripts ci↔ci-heavy）" python3 scripts/ci/check-workflow-filter-parity.py --selftest

run "模块服务映射（反证）" node scripts/generate-module-service-map.mjs --selftest

# 原生绑定自证：前端 job 在 Install dependencies 之后都要跑它；它若自己判断错了，
# 要么把好机器判红、要么把坏机器放过去，所以基线判据必须在 CI 里证一遍。
run "原生绑定齐全性（rolldown 缺则重链）" node scripts/ci/ensure-native-bindings.mjs --selftest

run "tag 账本 attestation 复验（缺块/过期/坏结构）" bash scripts/ci/tag-ledger-attestation.sh --selftest

# pnpm install 的 store 自愈包装：ci.yml 里 7 处 install 都走它。判据写错的后果是
# 「把业务红重试成绿」或「该自愈的照样红」，两种都得在这里先证一遍。
run "pnpm store 自愈（坏 store 重试一次 / 业务红不重试）" bash scripts/ci/pnpm-install-retry.sh --selftest

# 前端契约尺子：它的三层判据（路径归一 / 命名空间解析 / 台账失效）错了都不会报错，
# 只会「一条都不缺」地放行，必须自证。
run "前端调用 ↔ OpenAPI 对账尺子" node scripts/ci/api-contract.mjs --selftest

# 命名空间尺子：判据错了只会「全部放行」，所以四种夹具态（存在 / 整组缺失 / 扁平键首段 /
# 无点号不判）必须自证。
run "i18n 顶层命名空间引用" node scripts/ci/check-i18n-namespace-refs.mjs --selftest
run "i18n 引用键逐条存在性" node scripts/ci/check-i18n-referenced-keys.mjs --selftest
# 占位提示尺子：判据错了只会「一处都不报」，所以四种夹具态（干净/中文占位/键形态占位/
# 测试·故事·语言包·领域枚举不判）必须自证。
run "用户可见占位提示" node scripts/ci/check-ui-placeholder-prompts.mjs --selftest

# 重复端点尺子：判据错了只会「一条都不缺」地放行，所以四个夹具态（跨模块重复 /
# 各管各的 / 同文件多次 / 动态段归一）必须自证。
run "前端 API 端点重复绑定尺子" node scripts/ci/check-duplicate-api-endpoints.mjs --selftest
# 行尾门禁：--staged 必须按索引 blob 判定（autocrlf 下「索引 LF / 工作区 CRLF」不得误判），
# 策略与 .gitattributes 必须一致。两条都是「静默放行」高发点，夹具进 CI 才作数。
run "行尾策略与索引语义（索引/工作区分开判）" node scripts/ci/check-eol.mjs --selftest

# 发布链路两把尺子：都读「人写的台账」，判据错了只会安静放行（陈旧发布没人管 /
# 过期开窗被自动批准），所以过期端点、重复版本、尾部坏行、交替 skip 这些边界都要自证。
run "发布新鲜度（>24h 与连续同因跳过升级）" node scripts/ci/check-release-freshness.mjs --selftest
run "破坏性迁移开窗记忆（过期/重复/坏结构一律拒绝）" node scripts/release/release-window.mjs --selftest

# 外部 mutation 抽查：selftest 夹具与实现同源时可能一起绿；这里用独立构造的坏输入再验一遍 red 支
run "mutation 抽查（23 类外部坏输入）" python3 scripts/ci/mutation-spot-check.py

if [[ $fails -ne 0 ]]; then
    echo "GATE_SELFTEST_FAIL（${fails} 项）" >&2
    exit 1
fi
echo "GATE_SELFTEST_OK（${total} 项自证全部通过）"