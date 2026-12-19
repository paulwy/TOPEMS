# 局域网只读镜像（CI checkout 的内网通路）

外网到 GitHub 实测只有 **12–20 KB/s**（`github.com` 30s、git refs 13.3s、`api.github.com` 反而 0.58s）。
在这个带宽下，任何百 MB 级的 `git fetch` 都必然超时，回退代理同样是死路。
所以 CI 的代码来源只有一条：**内网镜像**。

## 拓扑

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
它只负责 git 镜像这一条路；action 下载已经不经过它，也不需要改它。

### 判据与排障

- 单机自检：`curl -sI --resolve codeload.github.com:443:127.0.0.1 https://codeload.github.com/` 应 `200`；
  `curl -sD - -o /dev/null https://codeload.github.com/<任意>/<repo>/tar.gz/<sha> | grep -i x-codeload-cache` 应 `HIT`。
- 站点异常先看 `/var/log/nginx/codeload-mirror.error.log`；`443` 没监听就 `systemctl status nginx`。
- 上游 IP 会变：`proxy_pass` 写的是部署当时的解析结果。缓存未命中且持续 5xx/超时时，
  重新取 `curl -s -o /dev/null -w '%{remote_ip}' https://codeload.github.com/` 改这一行即可；
  已有缓存由 `proxy_cache_use_stale` 兜底，不受上游抖动影响。

## merge 提交被 GitHub 重算（shim v7 的替换兜底）

PR 事件下 `GITHUB_SHA` 指向 GitHub 现场合成的 merge 提交。**队列一长，GitHub 会重算该 PR 的
merge 提交**（base 一动就换 sha），先前那个 sha 变成不可达：镜像抓不到，外网也拉不动。

实测证据：`#1468` 的一条 job 报 `not our ref 9c743e45`，而 GitHub 当前
`merge_commit_sha` 已是 `3274003630`；两个提交的 parents 完全相同（`3356ae0` + `1a92b0b`），
只是提交对象不同 —— 说明它是被重算掉的旧合成提交。

shim v7 的处置：镜像报 `not our ref <sha>` 时，向内网端点取该 sha 的 parents，
挑一个「镜像里存在的分支头或 PR head」替换后重试，并打一行 WARN：

```
topems-git-shim: WARN merge sha 9c743e45 镜像不可达，替换为 parent 1a92b0b4 重试（本 job 测 head 而非 merge）
```

- parents 查询走 prod 的内网端点 `http://192.168.110.61:8891/parents/<sha>`（`ci-proxy/commitinfo.py`）：
  GitHub 未认证 API 是 60/hr，会被 runner 共享出口 IP 打满，所以 **token 只留在 prod**，宿主侧不落凭据。
- 替换只对 40 位完整 sha 生效；优先 PR head，退而取非 `main` 的分支头；找不到就回退直连。
- 语义代价写进 WARN：**本 job 测的是 head，不是 merge 结果**。这是可接受的取舍——合成状态在队列正常时由
  GitHub 自己的 merge 提交覆盖，队列异常时宁可少测一次，也不要整条 PR 红。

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
- 镜像的 ref 只是「停在旧值」，读服务（`git daemon :9418`）仍然正常，宿主 fetch 命中旧 ref 时会走 shim 的 parent 替换或直连回退。

### 处置：镜像同步改由开发机 `push` 维持

开发机到 `github.com` 的 smart HTTP 可用（refs 10–15s），因此**用开发机当搬运工**，不要让 prod 直连：

```bash
# 开发机 → 镜像（SSH 写，实测可用；文件系统直连、不经 GitHub）
git push --no-verify ssh://topems-prod/Users/xingzhai/mirror/TOPEMS.git origin/main:refs/heads/main
```

- `refs/pull/*` **必须搬**，不能指望 shim 的 parent 替换兜底（2026-12-12 实测推翻旧结论）：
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
  注意 merge sha 会被 GitHub 重算，脚本用 `+` 强制覆盖镜像上的旧值；`lefthook` 的 pre-push 在推镜像时
  不必跑，脚本里已带 `--no-verify`。
- 大改动用 `git bundle` 兜底（比 ssh pack 更抗断）：`git bundle create /tmp/b.bundle <已存在基>..<目标>` → `scp` 到 prod → `git --git-dir=<镜像> fetch /tmp/b.bundle "+refs/remotes/origin/<ref>:refs/heads/<ref>"`。注意 bundle 里的 ref 名是 `refs/remotes/origin/<ref>`（用 `git bundle list-heads` 确认），直接写 `refs/heads/<ref>` 会报 `couldn't find remote ref`。
- 判据：`ssh topems-prod 'git --git-dir=…/TOPEMS.git rev-parse --short refs/heads/main'` 与 `git rev-parse --short origin/main` 一致即同步完成。

### 不要做的两件事

- **不要**在 prod 上反复重试 `refresh.sh` 想「重连成功」：同一时刻 codeload 通、github.com 超时，重试只会继续堆 `tmp_pack_*`。
- **不要**为了绕开超时给 `refresh.sh` 加 `--depth`：镜像是在完整历史上做的，浅取会把 shallow 边界写回，等于自毁 `fetch-depth: 0`（见 K45）。
