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

## 排障顺序（避免把仓库真问题误判成网络）

1. 日志有没有 `Failed to download action` / `not our ref` / `Proxy CONNECT`？
2. 有 → 网络层，查镜像 refspec / action 缓存 / shim 版本；
3. 没有，但有 `[BASELINE_STALE]`、`Exit code 1` 之类的判定输出 → **仓库真红**，按 code 修，不许重跑碰运气。
