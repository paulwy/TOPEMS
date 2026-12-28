#!/usr/bin/env bash
# docker-vol-gc.sh —— 回收 GitHub Actions service container 留下的匿名卷
#
# 为什么要它：ci-heavy 的 db 作业用 services: pgvector/pgvector:pg18。postgres 镜像自带
# VOLUME /var/lib/postgresql/data，runner 回收 service container 时**不删**这个匿名卷，
# 每个约 198M，跑一轮 db 作业多一个。2026-12-28 实测 8 台全攒起来了：
#   WS10 655 卷 119.9G（把 /mnt/c 顶到 90%）、WS09 470 卷、WS08 319 卷、WS06 287 卷、
#   WS01 254 卷。手工 prune 共回收约 216G；本单元负责让它不再攒。
#
# 三条同时满足才删：
#   1. 没有任何容器引用（所有容器 Mounts 的并集之外，含已停止容器）；
#   2. 创建时间早于 AGE_MIN 分钟 —— job 刚 docker create、还没 start 的那几十秒里，
#      service 容器的卷同样是「未被引用」，只看第 1 条会在那个窗口删掉它，
#      之后 postgres 起来看到空数据目录、初始化失败，比攒卷更难查；
#   3. 全卷数达到 MIN_VOLS 才动手，稳态下每轮只读不删。
set -u
LOG="${DOCKER_VOL_GC_LOG:-/var/log/topems-docker-vol-gc.log}"
AGE_MIN="${DOCKER_VOL_GC_AGE_MIN:-30}"
MIN_VOLS="${DOCKER_VOL_GC_MIN_VOLS:-20}"
LOCK="${DOCKER_VOL_GC_LOCK:-/run/topems-docker-vol-gc.lock}"
note() { echo "$(date '+%F %T') $*" >> "$LOG"; }

mkdir -p "$(dirname "$LOCK")" 2>/dev/null || true
exec 9>"$LOCK" 2>/dev/null || exit 0
flock -n 9 || { note "skip: another round still running"; exit 0; }

docker info >/dev/null 2>&1 || exit 0

mapfile -t vols < <(docker volume ls -q 2>/dev/null)
total=${#vols[@]}
[ "$total" -lt "$MIN_VOLS" ] && exit 0

# 一次 inspect 取全部卷的创建时间（逐卷调用在 600 卷时要跑上千次 API，太慢）
declare -A created_of=()
while IFS=$'\t' read -r name ts; do
  [ -n "$name" ] && created_of["$name"]="$ts"
done < <(docker inspect -f '{{.Name}}{{"\t"}}{{.CreatedAt}}' "${vols[@]}" 2>/dev/null)

# 一次 inspect 取全部容器引用的卷名（容器 id 走数组，避免未加引号的命令替换）
mapfile -t ctrs < <(docker ps -aq 2>/dev/null)
refs=""
if [ ${#ctrs[@]} -gt 0 ]; then
  refs=$(docker inspect -f '{{range .Mounts}}{{if eq .Type "volume"}}{{.Name}}{{"\n"}}{{end}}{{end}}' \
           "${ctrs[@]}" 2>/dev/null | sort -u)
fi

now=$(date +%s)
keep_ref=0; keep_young=0; unknown=0
to_rm=()
for v in "${vols[@]}"; do
  if printf '%s\n' "$refs" | grep -qx "$v"; then keep_ref=$((keep_ref+1)); continue; fi
  created="${created_of[$v]:-}"
  if [ -z "$created" ]; then unknown=$((unknown+1)); continue; fi
  ts=$(date -d "$created" +%s 2>/dev/null) || { unknown=$((unknown+1)); continue; }
  if [ $(( (now - ts) / 60 )) -lt "$AGE_MIN" ]; then keep_young=$((keep_young+1)); continue; fi
  to_rm+=("$v")
done

[ ${#to_rm[@]} -gt 0 ] && docker volume rm "${to_rm[@]}" >/dev/null 2>&1
after=$(docker volume ls -q 2>/dev/null | wc -l)
used=$(df -h / 2>/dev/null | tail -1 | awk '{print $3}')
note "total=$total after=$after removed=$((total-after)) keep_ref=$keep_ref keep_young=$keep_young unknown=$unknown age_min=$AGE_MIN root_used=$used"

if [ -f "$LOG" ]; then
  c=$(wc -l < "$LOG"); [ "$c" -gt 2000 ] && { tail -500 "$LOG" > "$LOG.tmp"; mv "$LOG.tmp" "$LOG"; }
fi
exit 0
