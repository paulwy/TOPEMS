# 局域网只读镜像（CI checkout 的内网通路）

外网到 GitHub 实测只有 **12–20 KB/s**（`github.com` 30s、git refs 13.3s、`api.github.com` 反而 0.58s）。
在这个带宽下，任何百 MB 级的 `git fetch` 都必然超时，回退代理同样是死路。
所以 CI 的代码来源只有一条：**内网镜像**。

2026-12-20 起，**action 包与 git 历史两条通路都已在每台宿主本地闭环**：
`codeload.github.com → 127.0.0.1`（nginx 磁盘缓存）、`git → git://127.0.0.1:9418`（本地全量裸镜像）。
下文先说现行做法，`192.168.110.61` 那条旧通路保留为兜底说明。

## 旧通路拓扑（`192.168.110.61`，现为兜底）

> 2026-12-20 起 checkout 默认走**本机** `git://127.0.0.1:9418`（见下一节），不再依赖 `.61`。
> 这一节保留，用于理解 shim 的改写/回退语义，以及 `.61` 仍然存在时的分工。

```
开发机 / 宿主 runner ──git://192.168.110.61/TOPEMS.git──▶ prod 上的裸镜像
prod: /Users/xingzhai/mirror/TOPEMS.git  (git daemon :9418, --export-all)
      每 60s refresh.sh 增量抓 GitHub（含 refs/pull/*）
```

- 宿主 `/usr/bin/git` 是 shim（真 git 在 `/usr/bin/git.real`）：剥掉 workflow 注入的 `url.*.insteadOf`，
  把本仓地址改写为镜像，镜像未命中则回退 GitHub 直连重试。
  shim 必须**跳过 `-c` / `--config-env` 的值**去取真实子命令——`actions/checkout` 调用形如
  `git -c protocol.version=2 fetch …`，只看 `$1` 会把回退分支永久跳过（K43，v6 已修）。
- 回退配置：`TOPEMS_GIT_PROXY`（默认 `http://192.168.110.61:8898`）、`TOPEMS_GIT_MIRROR`（置空可关改写）。

## 每台宿主本地全量 git 镜像（2026-12-20 起，checkout 的主通路）

`/etc/hosts` 只把 **action 包**关进本机；**git 取历史**照样打到 `github.com`——实测 `git ls-remote`
30s 超时（走 `.61:8898` 代理同样超时），而同一个包走本地 codeload 只要 6.3s／50MB。
所以 2026-12-20 起每台宿主本地跑一份**全量裸镜像 + `git daemon`**，`checkout` / `fetch --unshallow` 全程不出机器。

| 组件 | 位置与要点 |
|---|---|
| 全量裸镜像 | `/home/tykj/gh-mirror/TOPEMS.git`（bare，412M；`refs/heads/main` 侧 12157 提交、217 tags、含 `refs/pull/*` 1505 条、**非浅**）；`/home/tykj/gh-mirror/TOPEMS` 是指向它的软链 |
| 增量同步 | `/home/tykj/bin/gh-mirror-sync.sh`：`flock -n 9` 互斥、`timeout 240`、三镜像轮换 `ghfast.top → ghproxy.net → gh-proxy.com`、用 `/usr/bin/git.real`（**必须绕开 shim**，否则自己改写自己）；日志 `/home/tykj/gh-mirror/sync.log` |
| cron | `/etc/cron.d/topems-gh-mirror`：ws04 `*/2`，其余 7 台 `*/3` |
| daemon | `topems-git-daemon.service`：`User=tykj`、`Restart=always`、`git daemon --reuseaddr --base-path=/home/tykj/gh-mirror --export-all --listen=127.0.0.1 --port=9418 --informative-errors` |
| shim 默认改写 | `/usr/bin/git`（topems-git-shim **v12**，源文件 `ops/runner/git-shim.sh`，`install -m 0755` 部署）默认 `MIRROR=git://127.0.0.1/TOPEMS.git`；可用 `TOPEMS_GIT_MIRROR` / `TOPEMS_GIT_PROXY` / `TOPEMS_GIT_FALLBACKS` / `TOPEMS_GITHUB_TOKEN` / `TOPEMS_GIT_SHIM_SUBST` 覆盖，`TOPEMS_GIT_MIRROR=""` 关闭改写；部署前 `ops/runner/git-shim.sh --selftest` |

**为什么是每台各自起 daemon，而不是共用一台**：8 台宿主都是 WSL NAT（`172.x`），彼此不可达；
`git daemon` 只监听 `127.0.0.1`，不占 LAN 端口、不需要 Windows `portproxy`、不用提权。

**种子分发**：ws04 上本就有全量裸库，`tar -C /home/tykj/gh-mirror -cf /tmp/topems-mirror.tgz TOPEMS.git`（400M），
逐台 `ssh … 'bash -c "mkdir -p /home/tykj/gh-mirror && rm -rf …/TOPEMS.git && tar -xf - -C /home/tykj/gh-mirror"' < /tmp/topems-mirror.tgz`
（LAN 3–37s/台）。新增机器直接复用这个种子包，**不要**从公网重新 `clone`。

**端到端实测**（探针 run `50549902484`，job 两项：`fetch-depth: 0` + `git fetch --unshallow`、`fetch-depth: 50`）：

| attempt | job | 机器 | 耗时 | 结果 |
|---|---|---|---|---|
| 1 | full-history | `topems-ws10-09` | 43s（`--unshallow` 26s） | 12158 commits / 217 tags / `shallow=no` |
| 1 | shallow-50 | `topems-ws03-03` | **3m53s** | 新分支未同步到 → 回退直连（日志有 `mirror 未命中`） |
| 2 | full-history | `topems-ws10-14` | **55s** | 同上，全程无回退 |
| 2 | shallow-50 | `topems-ws10-08` | **25s** | 50 commits / `shallow=yes`，无回退 |

attempt 1 的慢，是 cron 当时还是 `*/10`、探针分支没同步上；缩到 `*/3` 并立即同步一轮后，**3m53s → 25s**。

**判据与排障**：

- `git ls-remote git://127.0.0.1/TOPEMS.git refs/heads/main` 应与 `origin/main` 同 sha；
- `systemctl is-active topems-git-daemon` + `ss -lnt | grep 9418`（应只有 `127.0.0.1:9418`）；
- 同步是否在跑：`tail -3 /home/tykj/gh-mirror/sync.log`，正常每 2–3 分钟一行 `ok via …`；
- 出现 `mirror 未命中（fetch），回退代理 https://ghfast.top/ 重试` 表示**该分支/单 sha 还没同步到**（窗口 ≤3 分钟），
  v9 会先走 `ghfast.top` / `gh-proxy.com` 代理（实测单 sha 29–30s，v8 直连要 2–3 分钟），代理全挂才落直连
  （日志变成 `代理也不可用（fetch），回退 github 直连重试`）；**持续**出现才去看 `sync.log` 是不是三个镜像源全挂；
- 镜像损坏：`rm -rf /home/tykj/gh-mirror/TOPEMS.git` 后从 ws04 的 `/tmp/topems-mirror.tgz` 重铺。

## 必须提供 `refs/pull/*`

PR 事件下 `actions/checkout` 默认检出 `refs/pull/<n>/merge`（GitHub 现场合成），并**按 sha** 取
（depth-1 与 depth-0 都一样）。镜像缺这个 ref 时宿主只会拿到 `upload-pack: not our ref`，回退外网必挂。

但抓它很便宜：merge 的两个 parent（head 与 base）本就在镜像里，增量为 KB 级。
实测 15 个 PR 一次抓完 **1 秒**。所以 `refresh.sh` 的 refspec 必须包含：

```
+refs/heads/*:refs/heads/*
+refs/pull/*/merge:refs/pull/*/merge
+refs/pull/*/head:refs/pull/*/head
```

**禁止给刷新脚本加 `--depth`**：在完整仓上浅取会把 shallow 边界写回 `.git/shallow`，
`fetch-depth: 0` 的门禁随即失效——这个能力是被自己的兜底脚本吃掉的（K45）。

## action 归档下载（codeload）是另一条独立通路

runner 下 action 包走 `codeload.github.com`，**不走 git**，shim 管不到。
1.9MB 的 `setup-node` 在 22KB/s 下要 85s，超过 runner 的 100s/次 ×3 重试即硬失败
（日志特征：`Failed to download action '…/tar.gz/…' after 3 attempts`）。

处置：预置 action 树，runner 命中目录就不再下载。
- 本地一次下好 26 个 action（压缩 78MB），解到 `/opt/gh-actions-cache`；
- 硬链接合并进每个 runner 的 `_work-N/_actions`（同盘 `cp -al`，跨盘回退 `cp -a`）；
- **必须清掉 macOS 的 `._*` 资源叉**：runner 清理 `_actions` 时会因 `Access denied` 直接崩；
- 目录 owner 必须等于该 runner 的运行用户，否则同样 `Access denied`。

## 本机 codeload 缓存镜像（8 台自服务，2026-12-20 全量落地）

预置 action 归档只覆盖清单里那 24 个 action；**清单外的 action（以及清单更新前的窗口期）仍然直连 codeload**。
2026-12-19 的 `Frontend Gate`（job `155812710430`）就是被 `pnpm/action-setup` 拖死：
`codeload` 三次 100s 超时，6m24s 全烧在下载上。

根治做法：**每台宿主自己跑一个 codeload 缓存镜像**，`/etc/hosts` 把 `codeload.github.com` 指到 `127.0.0.1`，
runner 的 action 下载不出机器。与 git 镜像（`.61` 那条）完全独立，互不依赖。

### 组成

| 文件 | 内容 |
|---|---|
| `/etc/nginx/conf.d/codeload-mirror.conf` | 反代 + `proxy_cache`（`max_size=20g`、`proxy_cache_valid 200 180d`、`proxy_cache_use_stale error timeout updating http_5xx`、`proxy_cache_key "$request_uri"`、`proxy_cache_lock on`） |
| `/etc/nginx/codeload-mirror/{server.crt,server.key}` | 自签服务端证书，`CN=codeload.github.com`，SAN 含 `codeload.github.com` / `github.com` / `api.github.com`，有效期到 2036-12-13 |
| `/etc/nginx/codeload-mirror/ca.crt` → `/usr/local/share/ca-certificates/topems-codeload-mirror.crt` | 内部 CA「TOPEMS Local Mirror CA」，`update-ca-certificates` 进系统信任库（curl / .NET runner / git 共用同一个 store） |
| `/etc/hosts` | `127.0.0.1 codeload.github.com  # TOPEMS 本地 action 镜像` |

上游必须写成**固定 IP + 显式 SNI**（`proxy_pass https://<codeload 解析 IP>:443`、`proxy_ssl_name codeload.github.com`）。
写域名会自环：`/etc/hosts` 已经把 `codeload.github.com` 指向本机。

**不要试图用 nginx `resolver` + 变量 `proxy_pass` 让 nginx 自己解析**：本机 `resolver 127.0.0.53` 拿到的
`codeload.github.com` 就是 `127.0.0.1`（`/etc/hosts` 生效），结果 nginx 反向代理到自己，请求挂死到超时。
2026-12-20 已实测触发并回滚，别再试。

### 上游 IP 自动校正（每 15 分钟）

静态 IP 由 `topems-codeload-upstream-refresh.timer` 维护，不靠人记：

- 脚本 `/usr/local/sbin/topems-codeload-upstream-refresh.sh`（`root:root 0755`，8 台同版）：
  用 DoH（`https://dns.alidns.com/resolve?name=codeload.github.com&type=A`）取当前 A 记录 →
  与配置里的静态 IP 比对 → 不同则 `curl --resolve` 探活 `robots.txt`（8s，`000` 视为不通）→
  通过才改 `proxy_pass` 并 `nginx -t` + `systemctl reload nginx`，校验失败自动回滚原文件；
- 定时：`OnBootSec=3min`、`OnUnitActiveSec=15min`；
- 日志 `/var/log/topems-codeload-upstream.log`，**只在真的换 IP 时写一行**，平时静默。

判据：`systemctl list-timers topems-codeload-upstream-refresh.timer`、`sudo tail -1 /var/log/topems-codeload-upstream.log`。
DoH 不可达时脚本只记一行「解析失败，保持 <IP>」并退出，不影响出包。

### 部署顺序（顺序错了会把 CI 弄挂）

1. 装 nginx、落证书、起站点，`nginx -t` 通过、`systemctl is-active nginx` = `active`；
2. **先在本机自测**：`curl --resolve codeload.github.com:443:127.0.0.1 https://codeload.github.com/<owner>/<repo>/tar.gz/<sha>` 拿到 `200`；
3. 最后才把 `codeload.github.com` 写进 `/etc/hosts`。

反过来做，任何一次 nginx 起不来都会让该机的 action 下载全挂。

幂等部署脚本在各宿主的 `/usr/local/sbin/topems-codeload-mirror-deploy.sh`（8 台同版本 8949B，`root:root 0755`）：
重复执行会覆盖站点配置、重建证书、重写 `/etc/hosts`，不会叠加。脚本内嵌了自签私钥，**因此只随机器分发、不入库**；
换证书时在 ws04 生成后重新分发一次即可。

### 版本差异

`http2 on;` 需要 nginx ≥ 1.25.1；Ubuntu 24.04 自带的 1.24.0 只能用 `listen 443 ssl http2;`。
部署时按 `nginx -v` 自动选，两种写法在 8 台上都验过。

### 实测（2026-12-20）

8 台全部 `codeload.github.com → 127.0.0.1`。拉同一个包（`pnpm/action-setup`，2.28MB）：

| 宿主 | nginx | 首包（回源） | 二次（`HIT`） |
|---|---|---|---|
| ws01 | 1.28.3 | — | 0.095s |
| ws03 | 1.28.3 | 1.60s | 0.013s |
| ws04 | — | — | 0.012s |
| ws06 | 1.24.0 | — | 0.033s |
| ws07 | 1.28.3 | 1.43s | 0.012s |
| ws08 | 1.24.0 | — | 0.044s |
| ws09 | 1.28.3 | 1.07s | 0.012s |
| ws10 | 1.24.0 | 1.50s | 0.032s |

端到端探针（run `50546523501`，job 落在 `topems-ws08-01`）：

- `getent hosts codeload.github.com` → `127.0.0.1`；
- 清单外 action `actions/setup-go@v5`（SHA `40f1582b`）下载成功，`Download action repository` 到下一步只隔 **3s**；
- `x-codeload-cache: HIT`。

### 与 `192.168.110.61` 的分工

`.61` 是 **prod 门户机**（nginx 反代 80/443/8080、git daemon 9418、HTTP 代理 8898、私有 registry 5000），
**不是 runner 宿主**，也没有我们的登录权限（池里所有私钥全部 `Permission denied`）。
2026-12-20 之前它只负责 git 镜像这一条路；现在 **git 也改由各宿主本地全量镜像**，`.61` 已不在 CI 关键路径上
（它的镜像只有 12 个提交的浅库，且我们没有登录权限，`--unshallow` 那类需求本来就替代不了）。
action 下载从未经过它。结论：**不需要改 `.61`，也不需要给它权限**。

### 判据与排障

- 单机自检：`curl -sI --resolve codeload.github.com:443:127.0.0.1 https://codeload.github.com/` 应 `200`；
  `curl -sD - -o /dev/null https://codeload.github.com/<任意>/<repo>/tar.gz/<sha> | grep -i x-codeload-cache` 应 `HIT`。
- 站点异常先看 `/var/log/nginx/codeload-mirror.error.log`；`443` 没监听就 `systemctl status nginx`。
- 上游 IP 会变：由 `topems-codeload-upstream-refresh.timer` 每 15 分钟自动校正（见上）。
  若缓存未命中且持续 5xx/超时，先看该 timer 是否 `active`、日志里最近一次切换的探测码；
  已有缓存由 `proxy_cache_use_stale` 兜底，不受上游抖动影响。
- 缓存验证：同一个包第二次请求应 `x-codeload-cache: HIT`；给 URL 加一个没见过的 query（如 `?probe=1`）
  应 `MISS` 且 `200`，说明回源通路也通。

## merge 提交被 GitHub 重算（shim v12：只认 head 侧，按事件判 parents 顺序）

PR 事件下 `GITHUB_SHA` 指向 GitHub 现场合成的 merge 提交。**队列一长，GitHub 会重算该 PR 的
merge 提交**（base 一动就换 sha），先前那个 sha 变成不可达：镜像抓不到，外网也拉不动。

实测证据：`#1468` 的一条 job 报 `not our ref 9c743e45`，而 GitHub 当前
`merge_commit_sha` 已是 `3274003630`；两个提交的 parents 完全相同（`3356ae0` + `1a92b0b`），
只是提交对象不同 —— 说明它是被重算掉的旧合成提交。

v7–v10 的处置是「挑一个镜像里存在的、非 main 的分支头替换」。**这条兜底本身就是假绿来源**：实测它会挑到
base 侧的头（main 前移后的旧 tip），于是整条 job 跑在 main 树上、却挂在 PR 的 SHA 上记 success
（2026-12-29 #2309 的 Gate ST：日志 `替换为 parent 472d58f3`，而该 sha 既不是 head 也不是 event base）。

v11 起：

- 只在 parent 里挑 **head 侧**替换（v12 按事件判 parents 顺序，见下条），同时打 WARN 与一条 `::warning` 注解：
  ```
  topems-git-shim: WARN merge sha 9c743e45 镜像不可达，替换为 PR head 1a92b0b4 重试（本 job 测 head 树，不是 merge 结果）
  ```
- 挑不到（只剩 base 侧 parent、或镜像还没同步到该 PR head）就**不替换**，继续回退代理 → 直连；
  整条链仍拿不到目标提交时打
  `::error title=infra-red::[infra-red] topems-git-shim: merge sha … 不可达且拒绝用 parent 冒充`
  并以非零退出 —— `scripts/pr-infra-report.sh` 的 `INFRA_PATTERN` 已含 `[infra-red]`，这一类红归 infra，
  不会被当成代码结论，也不再有任何影子树顶绿。
- 逃生开关 `TOPEMS_GIT_SHIM_SUBST`：
  `head`（默认）/ `parents`（v10 旧行为，仅供定位，会把 job 跑在非 head 树上）/
  `off`（一律不替换，直接走代理 → 直连）。

- **v12 修正（2026-12-30，实机推翻 v11 的假设）**：v11 认定「merge 提交 parents 恒为 `[base, head]`，
  取最后一个即 head」。这只在 `pull_request` 事件成立。分支上本地 `git merge origin/main` 造出的
  merge 提交是 **`[分支侧, main]`**：实测 `575d10f22`（`Merge remote-tracking branch
  'refs/remotes/origin/main' into p2488`）parents = `bbd2da8b`、`d5a4f1d2`（后者正是当时的 main tip），
  v11 取最后一个拿到 **main**，于是 Detect Changes 又在 main 的树上跑、挂着分支的 SHA
  （方向与 #2309 相反，同样是影子树）。v12 规则：
  - `pull_request*` 取最后一个 parent，其余事件（push / merge_group 等）取第一个；
  - 两种顺序下若选中的正好是镜像 `refs/heads/main` 的 tip，一律当「挑不到」处理（拒绝替换 →
    代理 → 直连 → `infra-red`）；
  - WARN 文案区分 `替换为 PR head …` 与 `替换为 分支侧父提交 …`，日志里一眼能看出测的是哪一侧。
  `--selftest` 覆盖：pull_request 取 head、push 的 merge 提交取分支侧、选中 main tip 拒绝、单 parent 拒绝。

- parents 查询（v10 起）：直接 `GET https://api.github.com/repos/paulwy/TOPEMS/commits/<sha>`。
  仓库是 **public**，不经认证也能读，**宿主上不需要落任何凭据**；`.61:8891`（`ci-proxy/commitinfo.py`）不再被调用。
  未认证限流 60/h/IP，只有「merge sha 被重算」这一条冷路径会打它（一次事故 1 个请求）；
  真被打满（403）时 shim 取不到 parents，按「挑不到 head」处理（回退代理/直连，全链失败即 infra-red）。
  需要更高额度时隔环境变量给 `TOPEMS_GITHUB_TOKEN`（设了就走 Bearer）。
  实测：`0d38e0f78` 的 parents 取到 `3c27ce69281e…`，与 `git rev-parse ^@` 一致；不存在的 sha 返回空。
- 替换只对 40 位完整 sha 生效。
- 语义代价写进 WARN：即便替换成功，**本 job 测的是 head 树，不是 merge 结果**。这是可接受的取舍——
  合成状态在队列正常时由 GitHub 自己的 merge 提交覆盖；但**绝不允许替换成 base/main 侧的树**，
  那等于 PR 的改动根本没被跑过。

## 排障顺序（避免把仓库真问题误判成网络）

1. 日志有没有 `Failed to download action` / `not our ref` / `Proxy CONNECT`？
2. 有 → 网络层，查镜像 refspec / action 缓存 / shim 版本；
3. 没有，但有 `[BASELINE_STALE]`、`Exit code 1` 之类的判定输出 → **仓库真红**，按 code 修，不许重跑碰运气。

## 镜像自身的刷新链路会退化：prod 上的 `github.com` 可能整体不可达

`refresh.sh` 在 prod 上从 GitHub 拉增量，但 prod 的出口与开发机不是同一条链路，实测会单独坏掉：

```
# prod 上实测（2026-12-12）
curl -m 25 "https://github.com/paulwy/TOPEMS.git/info/refs?service=git-upload-pack"
  → http=000  超时 25s
curl -m 25 "https://codeload.github.com/actions/checkout/tar.gz/v5"
  → http=200  ≈20KB/s（同机、同一时刻，codeload 仍然通）
```

`refresh.log` 的典型表现是连续 3 次 attempt 全部：

```
fetch-pack: unexpected disconnect while reading sideband packet
fatal: early EOF
fatal: index-pack failed    → rc=128
```

同时 `objects/pack/` 会堆出一批 `tmp_pack_*`（失败的半成品，实测 37 个 / 420MB）。**注意这不是镜像被写坏**：

- `git count-objects -vH` 显示 `garbage: 37 / size-garbage: 420MiB`，把这些 `tmp_pack_*` 删掉即可，不需要 `gc --prune=now`；
- 镜像的 ref 只是「停在旧值」，读服务（`git daemon :9418`）仍然正常，宿主 fetch 命中旧 ref 时会走 shim 的 head 替换或直连回退。

### 处置：镜像同步改由开发机 `push` 维持

开发机到 `github.com` 的 smart HTTP 可用（refs 10–15s），因此**用开发机当搬运工**，不要让 prod 直连：

```bash
# 开发机 → 镜像（SSH 写，实测可用；文件系统直连、不经 GitHub）
git push --no-verify ssh://topems-prod/Users/xingzhai/mirror/TOPEMS.git origin/main:refs/heads/main
```

- `refs/pull/*` **必须搬**，不能指望 shim 的替换兜底（2026-12-12 实测推翻旧结论）：
  shim 只在 `fetch` 那一步把不可达的 merge sha 换成 parent，紧接着 `actions/checkout` 仍然按
  **原 merge sha** 执行 `git checkout --force`，对象不存在 → `exit code 128`，25–40 秒整条 job 死。
  日志特征就是这两行连在一起：

  ```
  topems-git-shim: WARN merge sha 535936ba 镜像不可达，替换为 parent 9b8fc757 重试（本 job 测 head 而非 merge）
  [command]/usr/bin/git checkout --progress --force 535936ba7d04f03b790c6c9371dc8fc31cc846da
  ##[error]The process '/usr/bin/git' failed with exit code 128
  ```

  批量搬运用脚本，别手工逐个推：

  ```bash
  bash scripts/ci/sync-mirror-pr-refs.sh        # 同步所有 open PR 的 refs/pull/*/merge
  bash scripts/ci/sync-mirror-pr-refs.sh -n     # 先看会做什么
  ```

  实测效果：同一条纯文档 PR（#1569）在补齐 `refs/pull/1569/merge` 后重跑，失败数 **13 → 1**。

- **分支头同样要搬**（`refs/heads/<PR 分支>`）。只搬 merge ref 还差一半：`#1481` 在 merge ref 就位后仍报
  `fatal: git upload-pack: not our ref 7dd3f144…`——门禁里按分支名取（`git fetch origin <branch>`、
  `origin/<branch>`）命中的是 `refs/heads/*`，镜像缺它就同样失败。脚本已在搬完 merge ref 后补这一步；
  另外「PR 在同步过程中被合并」属正常时序，收尾校验会重新问一次状态，不再把这种情况记成失败。
  注意 merge sha 会被 GitHub 重算，脚本用 `+` 强制覆盖镜像上的旧值；`lefthook` 的 pre-push 在推镜像时
  不必跑，脚本里已带 `--no-verify`。
- 大改动用 `git bundle` 兜底（比 ssh pack 更抗断）：`git bundle create /tmp/b.bundle <已存在基>..<目标>` → `scp` 到 prod → `git --git-dir=<镜像> fetch /tmp/b.bundle "+refs/remotes/origin/<ref>:refs/heads/<ref>"`。注意 bundle 里的 ref 名是 `refs/remotes/origin/<ref>`（用 `git bundle list-heads` 确认），直接写 `refs/heads/<ref>` 会报 `couldn't find remote ref`。
- 判据：`ssh topems-prod 'git --git-dir=…/TOPEMS.git rev-parse --short refs/heads/main'` 与 `git rev-parse --short origin/main` 一致即同步完成。

### 镜像裸库对象有缺口时（不是 ref 没推，是基对象缺了）

典型报错三连，push 端只看到最后一句：

```
remote: fatal: unresolved deltas left after unpacking
error: Could not read <sha>
fatal: unable to parse commit <sha>
send-pack: unexpected disconnect while reading sideband packet
```

含义：thin 包里的 delta 要在远端找基对象，基对象缺了就整包 unpack 失败。缺的通常是刚进 main 的 merge 提交
（本次是 `#1597` 的 `00d088ea8`），于是所有基于新 main 合成出来的 `refs/pull/*/merge` 一起推不进去。

处置两步，就地修，不从 GitHub 重建（prod 的 github 出口本来就时好时坏）：

1. `ssh topems-prod "cd /Users/xingzhai/mirror/TOPEMS.git && rm -f objects/pack/tmp_pack_*"` —— 中断过的推送会留
   一堆 `tmp_pack_*`（`git fsck` 报 `garbage found: ./objects/pack/tmp_pack_*`），不清掉后续 unpack 会继续失败。
2. 从开发机用无薄包补 main：`git push --no-verify --no-thin ssh://topems-prod/…/TOPEMS.git +origin/main:refs/heads/main`。
   `--no-thin` 让整个增量按完整对象发，不依赖远端已有基对象，一次就能过（实测 1 次成功，`rc=0`）。

修完重跑 `sync-mirror-pr-refs.sh`，之前失败的那几个 PR ref 立刻就能推上去。脚本本身已内置这条兜底：push 失败会自动
用 `--no-thin` 重推一次，仍失败且报错属于对象缺口时，直接打印上面两步。**不要在镜像坏了的时候只反复重跑脚本**——
那是拿 thin 包去撞同一个缺口。

### 不要做的两件事

- **不要**在 prod 上反复重试 `refresh.sh` 想「重连成功」：同一时刻 codeload 通、github.com 超时，重试只会继续堆 `tmp_pack_*`。
- **不要**为了绕开超时给 `refresh.sh` 加 `--depth`：镜像是在完整历史上做的，浅取会把 shallow 边界写回，等于自毁 `fetch-depth: 0`（见 K45）。
