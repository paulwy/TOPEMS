#!/usr/bin/env bash
# 一键刷新 route-graph 基线并跑 OpenAPI 覆盖门禁。
#
# 用途：发版前 / 每周巡检，确认「AST 抽到的真实路由」与 docs/api/openapi.json
# 之间的漂移仍然只剩已知的两类（假缺口 known-gaps + 设计豁免 design_exemptions）。
#
# 用法：
#   bash scripts/ci/refresh-route-graph-baseline.sh            # 重编译 + 重跑 AST + 校验
#   bash scripts/ci/refresh-route-graph-baseline.sh --csv /tmp/x.csv   # 复用已有 CSV，跳过 AST
#   bash scripts/ci/refresh-route-graph-baseline.sh --prune    # 额外把已不再复现的假缺口从清单收紧
#
# 产出：
#   $OUT                        live 路由 CSV（默认 /tmp/route-graph-live.csv）
#   $OUT.non-contract.txt       非契约面剔除明细（reason/method/path/file:line）
set -euo pipefail
cd "$(dirname "$0")/../.."

OUT="/tmp/route-graph-live.csv"
PRUNE=0
CSV=""
while [ $# -gt 0 ]; do
  case "$1" in
    --csv) CSV="$2"; shift 2 ;;
    --out) OUT="$2"; shift 2 ;;
    --prune) PRUNE=1; shift ;;
    *) echo "未知参数: $1" >&2; exit 2 ;;
  esac
done

if [ -n "$CSV" ]; then
  OUT="$CSV"
  echo "[1/3] 复用现有 CSV: $OUT"
else
  echo "[1/3] 编译 route-graph（release）"
  cargo build --release --manifest-path tools/route-graph/Cargo.toml
  echo "[2/3] 重跑 AST 抽取 → ${OUT}（约 15-20 分钟）"
  ./target/release/route-graph --repo . --out "$OUT"
fi

echo "[3/3] OpenAPI 覆盖校验"
if [ "$PRUNE" = "1" ]; then
  node scripts/ci/check-openapi-coverage.cjs --live-csv "$OUT" --prune-known-gaps
else
  node scripts/ci/check-openapi-coverage.cjs --live-csv "$OUT"
fi

echo
echo "非契约面剔除明细: ${OUT}.non-contract.txt"
awk -F'\t' '{print $1}' "${OUT}.non-contract.txt" 2>/dev/null | sort | uniq -c | sed 's/^/  /' || true
