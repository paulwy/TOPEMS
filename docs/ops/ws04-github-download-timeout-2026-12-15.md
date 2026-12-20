# WS04 GitHub 下载超时处置单（Gitleaks / Trivy 环境红）

> 版本 2026-12-15 · 依据：GitHub Actions 失败日志 + WS04 现场只读实测（SSH/WSL）
> 关联：代码缓解 PR #1792（secret-scan 下载加固）、#1788（台账 md 不触发 OpenAPI）、#1771（ws07 sccache，另一台机器）
> 分工：**机器侧（代理/出口/预置/磁盘）由 WS04 负责人执行；workflow 下载逻辑由 CI 代码侧维护，合并前同步负责人。**

---

## 一、结论先行

WS04 上 Gitleaks / Trivy 扫描 job 反复失败，**不是代码泄密、不是漏洞告警、也不是 runner 进程故障**，而是 **WS04 到 GitHub 国际链路带宽极低且断流，扫描器二进制 / action 在下载阶段超时**。

- 实测 WSL 内直连 GitHub release 约 **32 KB/s**、`ghproxy.net` 约 **10 KB/s**；国内 `registry.npmmirror.com` 0.15s 正常。
- runner 服务环境、WSL shell、git global/system 均**未发现代理或 `url.insteadOf`**；Windows IE 代理关闭、常见代理端口无监听。
- 旧下载脚本 `curl --retry` 每次超时后从头重下，8.3MB 的 gitleaks 二进制在 15min job 超时内无法完成。
- 影响：main push（#1689）与多个 PR 的安全门禁在 self-hosted 上失败；每次重试空耗 win-10/win-11 专职扫描槽位约 8–12 分钟。若这些检查为 required，会阻塞合并。

> 注意：`.github/workflows/ci.yml` 注释（2026-12-11）曾记录“各宿主已配 CONNECT 代理、git ls-remote 1s 通过”。本次在 WS04 当前状态下未复现该配置，需负责人核实代理是否已失效、仅对特定进程生效，或位于网关/透明代理层。

---

## 二、证据（可复核）

### 2.1 失败样本

| 时间(UTC) | run | job | runner | 现象 |
|---|---|---|---|---|
| 12-14 15:47 | 49320756152（main #1689） | 151782748441 Gitleaks | win-10 | curl 120s 仅 2.87MB/8.31MB，gzip/tar EOF，exit 2 |
| 12-14 15:47 | 49320756152 | 151782749046 Trivy | win-11 | `actions/cache` 从 codeload 下载 100s 超时 ×3，未进入扫描 |
| 12-14 14:45 | 49298274944 | 151734775593 Gitleaks | win-11 | 4 次 curl 超时（1.0–1.6MB/8.31MB）+ SSL unexpected eof |
| 12-14 15:16 | 49314022433 | 151758539486 Trivy | win-11 | codeload 下载超时 ×3 |
| 12-14 07:05 | 49230660314 | 151458750383 Gitleaks | win-10 | 同样的超时/截断 |

Gitleaks 日志中**没有任何 `Finding:` / 密钥命中**；Trivy 日志停在 action 下载阶段，没有漏洞扫描结果。

### 2.2 WS04 现场实测（2026-12-15 00:1x，北京）

- 9 个 runner（win-01..07、win-10、win-11）均为 systemd `active running`；WSL 已运行约 2:54，load 12–15 / 20 核。
- WSL 根盘 `/dev/sdd` 1007G 用 126G（剩 830G）；内存 94G 用 13G（available 81G）；sccache 33G、属主 `tykj:tykj` 正常。
- Windows 盘：C: 剩约 57G（71% 已用）、D: 剩约 46G（92% 已用）。
- 网络：
  - `registry.npmmirror.com` → 200，0.15s；
  - `github.com` 首页连接 0.28s，但 15s 仅收到 262KB；
  - release 1MB range：直连约 32KB/s（25s 收 824KB），ghproxy.net 约 10KB/s（25s 收 268KB）；
  - WSL 默认网关/DNS 为 `172.31.144.1`（WSL2 NAT）。
- 代理：`env`、`/home/tykj/actions-runner-1/.env`、`systemctl show ... -p Environment`、`git config --global/system` 均无 proxy / `url.insteadOf`；Windows `ProxyEnable=0`，7890/7897/1080/10808/10809 等常见端口无监听。

---

## 三、机器侧处置（WS04 负责人，按优先级）

### P0 — 恢复出口 / 注入代理（根治）

1. **先定位是单机还是出口**：对比 WS10 等同段机器访问同一 release URL 的速度；检查路由器/防火墙/运营商国际出口、WS04 物理网口协商速率（参考 `ws04-ws09-ws10-cluster-plan-2026-12-11.md` §3.1，曾记录网口仅 100Mbps）。
2. **若有可用 CONNECT 代理**，让 runner 服务继承（systemd 服务不读 shell 的 `env`，也不读 `/etc/environment`）。推荐全局 drop-in，对所有 runner 生效：

   ```bash
   sudo mkdir -p /etc/systemd/system.conf.d
   sudo tee /etc/systemd/system.conf.d/proxy.conf <<'EOF'
   [Manager]
   DefaultEnvironment="HTTPS_PROXY=http://<proxy-host>:<port>" "HTTP_PROXY=http://<proxy-host>:<port>" "NO_PROXY=localhost,127.0.0.1,172.31.0.0/16,registry.npmmirror.com"
   EOF
   sudo systemctl daemon-reload
   # 建议先 drain（等在跑 job 结束）再滚动重启，避免 rustc 残留叠加（见 P2）
   sudo systemctl restart 'actions.runner.paulwy-TOPEMS.topems-win-*.service'
   ```

   也可逐 runner 写入 `/home/tykj/actions-runner-<n>/.env`（`https_proxy=...`）后重启对应服务。
3. **在 runner 服务环境内验证**（不是交互 shell）：

   ```bash
   sudo systemctl show actions.runner.paulwy-TOPEMS.topems-win-10.service -p Environment
   # 以 runner 身份实测下载速度，例如：
   sudo -u tykj curl -fL -r 0-1048575 -o /dev/null -m 30 \
     https://github.com/gitleaks/gitleaks/releases/download/v8.30.0/gitleaks_8.30.0_linux_x64.tar.gz
   ```

4. 若代理不可用，排查 WSL2 NAT/MTU：`ip link show eth0`、`ping -M do -s 1472 172.31.144.1`，必要时下调 MTU；并确认 Windows 侧是否有透明代理/网关策略。

### P1 — 本地预置，绕过慢下载（最快缓解，不依赖出口恢复）

1. 在网络正常的机器下载并校验 gitleaks v8.30.0：

   ```bash
   VER=8.30.0
   curl -fL -o gitleaks.tgz \
     "https://github.com/gitleaks/gitleaks/releases/download/v${VER}/gitleaks_${VER}_linux_x64.tar.gz"
   curl -fL -o checksums.txt \
     "https://github.com/gitleaks/gitleaks/releases/download/v${VER}/gitleaks_${VER}_checksums.txt"
   grep "gitleaks_${VER}_linux_x64.tar.gz" checksums.txt | sha256sum -c -
   tar -xzf gitleaks.tgz gitleaks
   sudo install -m 0755 gitleaks /opt/gh/bin/gitleaks
   /opt/gh/bin/gitleaks version   # 期望 8.30.0
   ```

   workflow（PR #1792）会自动探测 `/opt/gh/bin/gitleaks`；也可在 runner 服务环境显式设置 `GITLEAKS_BIN=/opt/gh/bin/gitleaks`。版本不匹配时 workflow 会告警并回退在线下载。
2. **Trivy / actions 缓存**：`actions/cache`、`actions/checkout`、`aquasecurity/trivy-action` 等由 runner 内置下载器拉取，workflow 无法加断点续传。请在代理恢复后让其自动缓存，或从网络正常机器把对应 SHA 的 action 目录拷贝到各 runner 的 `_work/_actions/`；Trivy 漏洞库（ghcr.io）同样受出口影响，建议配置内网镜像/离线 DB（`TRIVY_DB_REPOSITORY` 等）。
3. 预置/代理就绪后，再对受影响 run 批量重跑失败 job（**不要在网络未恢复时提前 rerun**，只会继续占槽）：

   ```bash
   gh run rerun 49320756152 --failed
   ```

### P2 — 顺带处理的稳定性项

1. **runner 重启时 rustc 残留**：win-01/win-02 日志出现 `rustc remains running after unit stopped`。重启前先 drain 在跑 job；核查 `systemctl show <unit> -p KillMode,TimeoutStopSec`，必要时调大停止超时或确保子进程随 cgroup 回收，避免旧编译进程与新 runner 叠加占 CPU。
2. **Windows 磁盘偏紧**：D: 剩 46G（92%）、C: 剩 57G（71%）；WSL 的 `ext4.vhdx` 在 C 盘，关注 vhdx 增长与 ENOSPC（与 #1726 同类风险）。可清理旧 `_work` 目录、Windows 临时文件，并按需 compact WSL 虚拟磁盘；sccache 当前 33G 且属主正常，**不要**按 ws07 的 root 属主问题误删。

---

## 四、workflow 侧改动（PR #1792）

`.github/workflows/secret-scan.yml` 的 Install gitleaks 步骤：

- 本地预置优先（`GITLEAKS_BIN` / `/opt/gh/bin/gitleaks` / `/usr/local/bin/gitleaks`，版本匹配才使用）；
- `curl -C -` 断点续传，跨镜像复用已下字节；服务器不支持 Range（curl 33）时整下；
- `gzip -t` 完整性校验；官方 checksums 可下载时强制 sha256，缺失/下载失败降级为 gzip 校验并告警；
- `GITLEAKS_MIRRORS`（空格分隔，空串表示直连）可由 runner 服务环境注入内部镜像。

该 PR **不解决 Trivy action 下载**（见 P1.2），也不注入任何 git 镜像/代理（遵守 K45）。

---

## 五、验收与回滚

- **验收**：代理或预置生效后，main 新 push 的 Gitleaks/Trivy job 成功；日志无 `curl (28)`、`502`、`Unexpected EOF`；`gh run view <id> --log` 可见正常扫描结果（或明确的密钥/漏洞结论）。
- **回滚**：
  - workflow：回滚 PR #1792 即恢复旧下载逻辑；
  - 机器侧：删除 `/etc/systemd/system.conf.d/proxy.conf`（或 runner `.env` 中的代理行）、移除预置二进制/action 缓存后 `daemon-reload` 并重启对应服务。

---

## 六、分工与合并口径

- **WS04 负责人**：出口/代理、预置二进制与 action、rustc 残留、磁盘清理。
- **CI 代码侧（paulwy）**：PR #1792 下载加固；机器侧代理/并发/缓存变更按 `Runner优化方案-2026-12-11.md` §10.2 合并前同步负责人。
- **评审/合并**：需非作者、非最后推送者的第三方评审；paulwy 不自行 approve/merge，合并以用户明确指令为准。
- 关联：WS09 六台送修中（容量缺失）；ws07 sccache 写失败见 #1771 处置；#1788 收窄台账 md 的 OpenAPI 触发。
