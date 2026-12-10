# WS04 / WS09 / WS10 三机互联方案

> 版本 2026-12-11 · 依据：现场实测（SSH 探测 + 全网段扫描）+ TOPEMS CI 现状
> 结论先行：**当前最大的性能瓶颈不是算力，是 WS04 的网口只跑在 100 Mbps。** 先把这个修掉，再谈组网和扩展。

---

## 一、现状实测（不是推测）

### 1.1 已确认的硬件

| 主机 | IP | 硬件 | 系统 | 备注 |
|---|---|---|---|---|
| **WS04** | 192.168.110.127 | i9-7920X 12C/24T（Skylake-X，44 lane）、**128 GB DDR4-2133（8×16G）**、RTX 2080 Ti **11 GB**（驱动 610.88，CUDA cc 7.5）、Intel 750 745 GB NVMe（C 194G/D 550G）、ST2000DM008 2 TB HDD（E 1863G，剩 657G）、TUF X299 MARK 2 | Win10 Pro 19045 + WSL2 Ubuntu | 跑 5 个 GitHub runner（win-01~05）；C 盘只剩 66 GB |
| **WS09** | 192.168.110.153 | **待核**（MAC `88:88:88:88:87:88` 是典型虚拟/重装镜像网卡地址，需现场确认是不是物理机） | Windows（SMB+SSH 开着，无 RDP） | 目前 SSH 密钥未授权，进不去 |
| **WS10** | 192.168.110.38 | **待核** | Windows（SMB+SSH+**RDP 3389** 都开着） | 三台里唯一开 RDP 的，最适合当"应用宿主" |
| xingzhai | 192.168.110.61 | Mac mini M4 10 核、24 GB 统一内存、**1 GbE**、228 GB SSD（剩 45 GB） | macOS 27.2.1 | 控制面 |
| air | 待固定 | MacBook Air | macOS | 移动端 |
| hbtykj | 192.168.110.41 | Linux（SSH 在，无权限） | — | 可做镜像/Redis 备机 |
| 文件服务 | 192.168.110.200 | SMB1，共享 `TC` / `ACASIS` | — | 只配做冷归档，不能做在线存储 |

### 1.2 三个先决问题（按严重度）

1. **WS04 网口协商在 100 Mbps**（`Intel I219-V | 100 Mbps`）。这台机器是 CI 主力和未来的模型机，链路天花板 11.5 MB/s。九成是网线只接了 4 芯（劣质成品线/墙插面板只打了一半）或交换机口问题。**换一根 Cat5e 以上成品线直连交换机，大概率立刻恢复 1 Gbps。**
2. **WS04 的 128 GB 内存跑在 2133**（7920X 官方支持 DDR4-2666 四通道）。说明 XMP 没开，内存带宽少 15~20%，编译类负载直接受益。BIOS 里开 XMP 试 2666，不稳再退回。
3. **Win10 19045 已于 2025-10-14 结束支持**，消费级 ESU 也在 2026-10-13 到期。现在这台机器是"零补丁"状态，而它同时挂着 GitHub runner 和局域网共享。这是安全面最大的洞，方案里必须给处置路径（见 §9.1）。

---

## 二、总体设计：一个控制面 + 三类角色

不做 Kubernetes。三台 Windows + WSL 组 K8s，运维成本远大于收益，而且 WSL2 的网络模型会让你在每个服务前面补一层端口转发。真正该做的是"**职责分离 + 统一入口**"：

```
                    ┌──────────── 出口 .1 (路由器) ────────────┐
                    │                                          │
              ┌─────┴─────┐  2.5G/1G 交换机（新增，核心）
              │           │              │              │
          WS04 .127    WS10 .38       WS09 .153      Mac mini .61
        算力 / CI     应用宿主       测试 / 备份      控制面 / 展示
        GPU / 大内存   数据库/制品      (待定)         DNS/监控/入口
              │
        ┌─────┴─────┐
      NVMe 745G    HDD 2T（共享盘 / 冷数据）
```

### 2.1 角色分工（拍板）

| 角色 | 落点 | 理由 |
|---|---|---|
| **算力节点（CI + 推理 + 编译）** | WS04 | 24 线程 + 128 GB + 2080 Ti，局域网内唯一有可用 GPU 的机器 |
| **应用宿主（常态服务）** | WS10 | 唯一开 RDP 的机器，说明本来就是按"可远程管理"配的；且不与 CI 抢 CPU |
| **测试/备份节点** | WS09 | MAC 地址可疑，先核实；是物理机就做 E2E 并行 + 备份落点，是虚机就降级为测试 |
| **控制面（DNS/监控/入口/编排）** | Mac mini | 常开、低功耗、macOS 上 brew 装 dnsmasq/Grafana 最省事；磁盘小，只跑控制面不存数据 |
| **冷归档** | .200 ACASIS | SMB1，只做离线备份，绝不放在线业务 |

### 2.2 三条原则

1. **面向局域网的服务跑在 Windows 宿主或 Docker Desktop 的 publish 端口上，不裸跑在 WSL 里。** 原因见 §5.1，这是本次方案里最容易踩的坑。
2. **共享存储统一用 SMB3（Windows 原生），不用 NFS 跨 Windows。** 只在 Linux↔Linux 之间用 NFSv4。
3. **跨机任务用 SSH 扇出 + Compose，不上编排器。** 真要弹性再上 Nomad（见 §5.3 决策表）。

---

## 三、网络层（决定性能上限，最先做）

### 3.1 P0：把 WS04 拉回千兆（今天就能做，零成本）

```powershell
# 先看协商状态和错误计数
Get-NetAdapter | Select Name,LinkSpeed,Status
Get-NetAdapterStatistics -Name "以太网"
# 强制 1.0 Gbps 全双工试一次（排除自协商失败），仍不行就是线/口的问题
Set-NetAdapterAdvancedProperty -Name "以太网" -DisplayName "Speed & Duplex" -DisplayValue "1.0 Gbps Full Duplex"
```

验收：`Get-NetAdapter` 显示 `1 Gbps`，`iperf3` 单向 ≥ 940 Mbps。

### 3.2 P1：上 2.5G 内网（约 ¥800~1500，收益最大的一笔硬件钱）

| 件 | 选型 | 价位 | 说明 |
|---|---|---|---|
| 交换机 | 5 口 2.5G 非管理型（TP-LINK SH1005 / H3C 同档） | ¥250~450 | 内网交换全在交换机内部完成，出口仍是 1G 也不影响 |
| WS04 网卡 | PCIe Intel i226-V（x1 槽即可，7920X 有 44 lane 随便插） | ¥80~150 | 别买 RTL8125 的杂牌，Windows 下掉速/断流投诉多 |
| Mac mini | USB 2.5G（RTL8156B）或 TB3→10GbE | ¥80 / ¥600 | 先用 USB 2.5G 验证，满意再换 TB 10G |
| WS09/WS10 | USB 2.5G（无 PCIe 槽时） | ¥80/台 | 只影响它们自己的吞吐上限 |
| 线材 | Cat5e 成品线（2.5G 可跑满 100 m） | ¥15/根 | 顺手把 WS04 那根嫌疑线换掉 |

验收：`iperf3 -s` / `iperf3 -c ws04 -P 4` ≥ **2.3 Gbps**；SMB 顺序读写 ≥ **270 MB/s**。

> 不建议一步上 10G：2080 Ti 那台的老 NVMe 顺序读约 2.5 GB/s，10G 只在"多机同时拉模型/大文件"时才体现，而 2.5G 已经把 CI 和共享盘的体验拉到"感觉不到网络"的程度。真要上，只给"存储机 ↔ WS04"这一对做 10G 直连（点对点，不买 10G 交换机）。

### 3.3 地址与命名规划（写进各机 hosts，别依赖 DHCP）

```
192.168.110.127  ws04     算力/CI/推理
192.168.110.38   ws10     应用宿主
192.168.110.153  ws09     测试/备份
192.168.110.61   xingzhai 控制面
192.168.110.62   air      建议申请固定（现在是 DHCP）
192.168.110.41   hbtykj   备用
192.168.110.200  filesrv  冷归档
```

- 路由器里给 MAC 做静态绑定；三台 Windows 的 `hosts` 与 Mac 的 `/etc/hosts` 保持同一份清单（脚本生成，避免手改漂移）。
- NTP：全部指向 `192.168.110.1` 或 `ntp.aliyun.com`。时间漂移会让 CI 的 token 和日志排查变玄学。
- 关门：WS04 的 5 个 runner 只应该有出网能力，不需要入站。防火墙默认拒绝入站，只放行你需要的那几个端口（见 §6 端口表）。

### 3.4 异地接入

装 **Tailscale**（三台 Windows + 两台 Mac），组成第二张网。收益：
- 出门用 air 直接 `ssh ws04`，不用管家里公网 IP / 端口映射；
- 可以把 WS04 设为 exit node，在外面也能走家里出口；
- 比 frp/DDNS 少一半配置，且默认加密。

---

## 四、接入与管理层（"连在一起"的实际含义）

### 4.1 统一 SSH 密钥（第一步，10 分钟）

现有私钥 `/Users/xingzhai/Documents/id_ed25519_topems` 只能登 WS04。把公钥装到 WS09/WS10：

```powershell
# 在 WS09 / WS10 上以管理员身份执行（把 pubkey 换成你的 .pub 内容）
$k = "ssh-ed25519 AAAAC3... topems"
New-Item -Force -ItemType Directory "$env:ProgramData\ssh" | Out-Null
Add-Content "$env:ProgramData\ssh\administrators_authorized_keys" $k
icacls "$env:ProgramData\ssh\administrators_authorized_keys" /inheritance:r /grant "Administrators:F" /grant "SYSTEM:F"
Restart-Service sshd
Set-Service sshd -StartupType Automatic
```

> 注意：Windows OpenSSH 对**管理员账户**读的是 `administrators_authorized_keys`，不是用户目录下的 `authorized_keys`——这是最常见的"密钥明明拷对了却登不上"。

### 4.2 Mac 侧统一入口

`~/.ssh/config`：

```
Host ws04
    HostName ws04.lan
    User admin
    IdentityFile ~/.ssh/id_ed25519_topems
    ServerAliveInterval 30
Host ws10
    HostName ws10.lan
    User admin
    IdentityFile ~/.ssh/id_ed25519_topems
Host ws09
    HostName ws09.lan
    User admin
    IdentityFile ~/.ssh/id_ed25519_topems
```

之后所有脚本、Ansible、VS Code Remote 都用 `ws04` / `ws10` 这种名字，不再出现裸 IP。

### 4.3 内网 DNS（Mac mini 上，dnsmasq）

路由器大多不能加自定义记录。在 Mac mini 装 dnsmasq，把上述名字解析固定，然后把路由器的 DHCP 下发的 DNS 指向 `192.168.110.61`。这样手机、平板、新机器都能直接用 `ws04.lan`。

### 4.4 监控（先有数，再谈优化）

- WS04/WS09/WS10 装 `windows_exporter`（9182）；WSL 内装 `node_exporter`（9100）。
- Mac mini 上 `brew install grafana prometheus`，或干脆在 WS10 用 Docker Compose 起一套。
- 必备面板：CPU/内存/磁盘 IO/网络吞吐、GPU 利用率与显存（`nvidia_gpu_exporter` 或 DCGM exporter）、CI runner 在线数、SMB 会话数。
- 加一个 Uptime Kuma 盯"三台机器 + 5 个 runner + 共享盘"存活，挂了微信/飞书告警。

没有这套东西，后面所有的"性能调优"都是拍脑袋。

---

## 五、存储层

### 5.1 一个必须先讲清的约束：WSL2 的 NAT

WS04 是 **Win10 19045**，而 WSL2 的 `mirrored` 网络模式要求 Win11 22H2+。也就是说：

- WSL 里的服务（NFS、Ollama、registry）**局域网默认访问不到**，只能通过 `netsh interface portproxy` 从宿主转发；
- 或者把服务跑在 Windows 宿主侧 / Docker Desktop（publish 的端口由 Windows 监听，局域网可直接访问）。

**决策：存储与常驻服务一律走 Windows 宿主侧或 Docker Desktop，不进 WSL 内部裸跑。** 这样共享盘、模型 API、制品仓都不需要维护一堆 portproxy 规则。

### 5.2 共享盘方案（推荐 A）

| 方案 | 做法 | 适用 |
|---|---|---|
| **A（推荐）** | WS04 Windows 原生 SMB3 共享 `E:\share`（657 G 可用），后续加一块 2 T NVMe 迁到 `D:\share` | Windows↔Windows、Mac、WSL 全部能挂，零额外服务 |
| B | WSL Ubuntu 里跑 NFSv4 + portproxy 2049 | 只在"多台 Linux 要 POSIX 语义"时才值得 |
| C | .200 的 ACASIS 做 SMB 主存 | **不要**：SMB1 + 单盘，做在线存储会天天出事 |

SMB3 服务端调优（WS04）：

```powershell
Set-SmbServerConfiguration -EnableSMB2Protocol $true -EnableMultiChannel $true -EncryptData $false
# 内网可关签名/加密换吞吐；若 WS09/WS10 不可信则保持默认开启
Set-SmbServerConfiguration -RequireSecuritySignature $false
```

客户端挂载（Mac）：

```bash
mkdir -p /Volumes/share
mount_smbfs -o soft,noatime //admin@ws04.lan/share /Volumes/share
```

验收：1 G 链路 ≥ 105 MB/s，2.5 G 链路 ≥ 270 MB/s（受限于 HDD 时以 150~180 MB/s 为准）。

### 5.3 分层与容量

```
热 (NVMe 745G, C+D)  → CI 工作区、Docker 镜像、模型文件、数据库
温 (新增 2T NVMe)     → 共享盘 / 项目数据 / 备份暂存      ← 建议补一块，¥700 左右
冷 (HDD 2T, E)       → 归档、构建产物、旧镜像
离线 (.200 ACASIS)    → restic 全量快照，月度
```

**当前 C 盘只剩 66 GB，Docker 镜像和 CI 缓存再涨就会炸。** 这比换网卡更紧急——先做一次清理或直接加盘。

### 5.4 备份（3-2-1 落地）

- **restic**（Mac + Windows 都用）→ 目标 1：WS04 的 `E:\backup`；目标 2：`.200` 的 ACASIS。
- 加密口令单独存（1Password / 纸条锁抽屉），不要和仓库放一起。
- 每周 `restic check --read-data-subset=5%`，每月全量校验一次。
- TOPEMS 生产库已有 `/Users/xingzhai/backups/` 的机制，把它的落点也指向共享盘 + ACASIS，别只留在 Mac 那 45 GB 上。

---

## 六、计算与调度层

### 6.1 先算清楚"要不要编排器"

| 你的实际负载 | 该用什么 |
|---|---|
| CI（GitHub runner）、编译、批处理 | **ssh 扇出 + 脚本**，不要编排器 |
| 常驻服务（DB、制品仓、监控、模型 API） | **Docker Compose，集中在 1~2 台** |
| 需要"多副本、自动重调度、资源声明" | 才考虑 Nomad + Consul |

**拍板：当前阶段不用 K8s，不用 Nomad。** 理由很实在——三台机器的规模下，编排器带来的排障成本（WSL 网络、Windows 容器、GPU 插件）远超收益。等真出现"一条命令要在三台之间抢资源"的需求，再上 Nomad（单二进制，Windows/Linux 混部支持最好，比 Swarm 的 GPU 支持清楚）。

### 6.2 CI 扩容的正确顺序（这条最重要）

从记忆里的现场看，CI 的问题从来不是"机器不够"：

- 一条 PR run 会建 30 个 job，而并发槽只有 2 个 → 排队是结构性的；
- 跨境长连接抖动会让 runner 反复掉线（BrokerMessageListener 反复取消）；
- 取消后残留 job 白占槽。

所以顺序是：

1. **先修并发模型**：把 30 条 job 合到 6~8 条（AGENTS.md 里已列的 P0），单机就能解掉大半排队；
2. **再谈横向扩**：WS04 保持 5~6 lane（24 线程，再多就是互相抢 IO），WS10 加 3~4 lane，合计 9~10 lane；
3. **绝对不要**在三台机器上继续无脑复制 5 lane —— lane 数超过物理核数，单 job 时长翻倍，总吞吐反而下降。

### 6.3 端口表（防火墙只开这些）

| 端口 | 服务 | 主机 | 谁访问 |
|---|---|---|---|
| 22 | OpenSSH | 三台 + Mac | 内网 + Tailscale |
| 445 | SMB3 | WS04 | 内网 |
| 3389 | RDP | WS10 | 内网 + Tailscale |
| 5432 | PostgreSQL（dev/test） | WS10 | 内网 |
| 6379 | Redis | WS10 | 内网 |
| 11434 | Ollama | WS04 | 内网 |
| 4000 | LiteLLM 网关 | WS10 | 内网 |
| 3000 | Grafana | Mac mini / WS10 | 内网 |
| 9182/9100 | exporter | 全部 | 仅监控机 |

---

## 七、大模型：这台 2080 Ti 能干什么、不能干什么

### 7.1 硬约束（先认清）

- 11 GB 显存、Turing 架构、**不支持 bf16/FP8**、无 FP8 加速、NVENC 是 7 代（无 AV1 编码）。
- 单卡 11 GB 能舒适的模型上限：**8B Q4（~5 GB）** 流畅、**14B Q4（~9 GB）** 可跑但 context 要压到 8k、**32B 不要想**。
- 它的真实价值不在"顶着跑最大模型"，而在：**7B 级别的高速推理（代码补全）、embedding、语音转写、OCR、图像生成（SDXL）、视频硬转码**——这些它都很能打。

### 7.2 落地清单

| 用途 | 模型/工具 | 显存 | 预期 |
|---|---|---|---|
| 代码补全/重构 | Qwen2.5-Coder-7B-Instruct Q4 | ~5 G | 40~60 tok/s，够用 |
| 通用问答 | Qwen2.5-14B-Instruct Q4 | ~9 G | 25~35 tok/s（8k ctx） |
| 向量化 | bge-m3 / bge-large-zh | ~2 G | 毫秒级，可常驻 |
| 语音转写 | faster-whisper large-v3 | ~3 G | 实时率 10x+，会议录音很实用 |
| OCR | PaddleOCR / GOT-OCR | ~2 G | 合同/发票扫描件 |
| 出图 | ComfyUI + SDXL | ~7 G | 单张 8~12 s |
| 视频转码 | NVENC（Jellyfin/HandBrake） | — | 2~4 路 1080p 实时 |

运行方式：**Windows 原生 Ollama（CUDA 直用，少一层 WSL 变量）**，模型目录指向 `D:\ollama\models`；局域网暴露靠防火墙放行 + `OLLAMA_HOST=0.0.0.0:11434`。若一定要在 WSL 里跑，需要装 NVIDIA 的 WSL 驱动并确认 `nvidia-smi` 在 WSL 内可见（当前 WSL 侧未验证）。

统一入口：**LiteLLM Proxy**（OpenAI 兼容）跑在 WS10 的 Compose 里，把 WS04 的 Ollama、Mac 上的 MLX 小模型、以及外部 API 收成一个 endpoint，Mac/手机/IDE 插件只对接这一个地址，换模型不动客户端。

### 7.3 与 Mac 的分工

M4 的统一内存带宽 120 GB/s，单看跑 7B 不如 2080 Ti（616 GB/s），但**能效高一个数量级**。所以：

- **常驻轻活**（embedding、rerank、小模型草稿）放 Mac mini，24 小时开着也不吵不热；
- **重活**（14B、SDXL、Whisper 大模型、批量）扔 WS04，用完就关；
- **air** 只跑 3B 级别和语音，电池友好。

---

## 八、开发能力扩展

### 8.1 编译加速（对 TOPEMS 直接有用）

- WS04 的 24 线程 + 128 GB 是跑 `cargo check/test` 最舒服的机器，比 Mac mini 的 10 核快一倍以上。用 **VS Code Remote-SSH 到 ws04** 做 Rust 侧开发，Mac 只留前端。
- `sccache` 保持**每机本地**，不要做分布式缓存——跨网络的 sccache 命中收益抵不过 RTT，尤其是 WSL NAT 之后。
- 前端 `pnpm store` 放共享盘意义不大（node_modules 是海量小文件，SMB 反而更慢）。**别把 node_modules 放网络盘**，这是经典性能陷阱。
- 真正的加速点：Windows Defender 排除构建目录（见 §9.2），这一项通常能给 `pnpm install` 和 `cargo` 带来 20~40% 提升。

### 8.2 可加的开发设施（按性价比排）

| 设施 | 价值 | 成本 |
|---|---|---|
| **私有 Docker Registry**（registry:2） | CI 镜像不用每次拉公网，跨境拉取是当前最痛的环节 | 低，30 分钟 |
| **Nexus / verdaccio** | npm / cargo 依赖离线缓存，断网也能构建 | 低 |
| **Gitea 只读镜像** | GitHub 抽风时本地仍能查代码/跑 CI | 中 |
| **Playwright E2E 三机并行** | 现有 E2E 是 CI 里最慢的一环，三台各 4 worker 能把 40 分钟压到 15 分钟 | 中 |
| **code-server** | 手机/平板也能改代码 | 低 |
| **SonarQube** | 代码质量门 | 高（吃内存 4 G+），不建议现在上 |

---

## 九、风险与必须处置的三件事

### 9.1 Win10 已 EOL（最高优先）

19045 在 2026 年 12 月已是零补丁状态，而这台机器挂着 runner（能执行任意仓库代码）和局域网共享。三条路：

1. **升 Win11**：X299 + 7920X 不在官方支持列表，需要绕过 TPM/CPU 检查（`Rufus` 做盘或注册表 `LabConfig`）。可行，但每次大版本更新都要重新绕，长期维护成本高。
2. **维持 Win10 + 网络隔离**：WS04 只允许出站到 GitHub/镜像站，入站全关，共享盘只对三个固定 IP 开放。配合 Tailscale 做管理面。这是"低成本、可接受"的现状解。
3. **迁 Linux 裸机**：CI 本来就在 WSL 里跑，整机换 Ubuntu Server 后 runner 更稳（省掉 WSL 那层网络和 systemd 的坑），GPU 侧 CUDA 也更直接。代价是要重装、迁移 5 个 runner 和现有数据。

**建议：短期走 2（本周就能做完，零风险），中期评估 3。** 3 的收益被低估了——你现在 CI 的主要故障源（长连接反复取消、runner 掉线）有相当部分是 WSL2 网络栈贡献的，裸机 Ubuntu 能一次性消掉这一类问题。

### 9.2 其它必做项

- **WS09 的 MAC 地址是 `88:88:88:88:87:88`**：这是典型的虚拟网卡/重装镜像残留地址。先确认它是物理机还是虚拟机——如果是虚机，方案里"WS09 做备份节点"要作废（虚机做备份落点等于没有备份）。
- **机器归属**：WS09/WS10 如果是同事的办公机，装任何常驻服务前必须先打招呼。方案里所有"装 xxx"都以你确认可以支配这三台为前提。
- **电费与噪声**：WS04 满载 300 W 左右，24×7 约 ¥120/月（0.55 元/度）；机房级噪声，别放卧室。
- **单点**：WS04 同时是 CI、GPU、存储，它一挂三件事全停。这也是为什么 §5 的共享盘要能随时切到 WS10。

---

## 十、实施顺序（按投入产出比）

### P0 · 今天（0 元，1 小时）

1. 换 WS04 网线 / 强制 1 Gbps，验收 `LinkSpeed = 1 Gbps`。
2. `powercfg /setactive SCHEME_MIN`（高性能），关闭睡眠/休眠/网卡节能。
3. Defender 排除：`D:\`、`%LOCALAPPDATA%\Docker`、WSL 的 `ext4.vhdx` 路径、runner 工作目录。
4. 清理 C 盘（目标 ≥ 100 GB 空闲），Docker 镜像 `prune`。
5. `.wslconfig`（`C:\Users\<你>\.wslconfig`）：
   ```ini
   [wsl2]
   memory=72GB
   processors=20
   swap=16GB
   swapFile=D:\\wsl\\swap.vhdx
   localhostForwarding=true
   ```
   > 128 GB 里给 WSL 72 GB，留 56 GB 给 Windows（Defender、RDP、SMB 缓存都要吃内存）。`processors=20` 而不是 24，避免和宿主抢满。

### P1 · 本周（¥800~1500）

6. 装 2.5G 交换机 + WS04 PCIe i226-V + Mac/另两台 USB 网卡，验收 iperf3 ≥ 2.3 Gbps。
7. WS09/WS10 授权 SSH 公钥，统一 hosts / NTP / 主机名。
8. WS04 建 SMB3 共享，三台 + Mac 挂载，验收 ≥ 270 MB/s。
9. Mac mini 上起 dnsmasq + Grafana + Uptime Kuma，三台装 exporter。

### P2 · 本月（¥700 起）

10. 加 2 T NVMe 做共享盘主存储，HDD 转归档。
11. WS04 上 Ollama + LiteLLM + Open WebUI，把代码补全接进 IDE。
12. WS10 起 Compose 栈：Postgres/Redis/registry/Nexus（按需）。
13. restic 双目标备份 + 月度校验。

### P3 · 视需要

14. CI 并发模型收敛（30 → 8 条 job），再考虑 WS10 加 lane。
15. Playwright 三机并行。
16. 评估 WS04 换 Ubuntu Server；评估 Nomad（只有真需要弹性时才做）。

---

## 十一、验收指标

| 项 | 目标 |
|---|---|
| WS04 链路 | 1 Gbps（P0）/ 2.5 Gbps（P1） |
| 内网 iperf3 单流 | ≥ 940 Mbps / ≥ 2.3 Gbps |
| SMB 顺序读 | ≥ 105 MB/s / ≥ 270 MB/s |
| CI 单 PR 排队时间 | 当前 70+ queued → ≤ 15 分钟 |
| `cargo check -p topems-server` | 建立基线，目标比 Mac mini 快 1.5 倍以上 |
| Ollama 14B Q4 | ≥ 25 tok/s |
| 共享盘可用率 | 月度 ≥ 99%（Uptime Kuma 统计） |
| 备份恢复演练 | 每季度一次，能从一个空目录恢复出可跑的仓库 |

---

## 附录 A：WS09 / WS10 资产盘点（一次跑完，贴回结果即可定稿）

在 WS09 和 WS10 上各开一个**管理员** PowerShell，整段粘贴：

```powershell
$ErrorActionPreference='SilentlyContinue'
"=== $env:COMPUTERNAME ==="
(Get-CimInstance Win32_ComputerSystem).Manufacturer + " " + (Get-CimInstance Win32_ComputerSystem).Model
$c=Get-CimInstance Win32_Processor; "CPU: " + $c.Name.Trim() + " | " + $c.NumberOfCores + "C/" + $c.NumberOfLogicalProcessors + "T"
"RAM: " + [math]::Round((Get-CimInstance Win32_ComputerSystem).TotalPhysicalMemory/1GB,1) + " GB"
"OS: " + (Get-CimInstance Win32_OperatingSystem).Caption + " " + (Get-CimInstance Win32_OperatingSystem).BuildNumber
Get-CimInstance Win32_VideoController | % { "GPU: " + $_.Name }
Get-PhysicalDisk | % { "DISK: " + $_.FriendlyName + " " + [math]::Round($_.Size/1GB,0) + "GB " + $_.MediaType + " " + $_.BusType }
Get-Volume | ? {$_.Size} | % { "VOL: " + $_.DriveLetter + " " + [math]::Round($_.Size/1GB,0) + "GB free " + [math]::Round($_.SizeRemaining/1GB,0) + "GB" }
Get-NetAdapter | ? {$_.Status -eq 'Up'} | % { "NIC: " + $_.Name + " " + $_.LinkSpeed + " " + $_.MacAddress }
"Hyper-V: " + (Get-WindowsOptionalFeature -Online -FeatureName Microsoft-Hyper-V-All).State
"WSL: " + (wsl -l -v 2>$null)
```

判定规则：
- 有 NVIDIA GPU 且显存 ≥ 8 G → 它可以分担推理，WS04 的 GPU 压力下降；
- 内存 ≥ 32 G 且 4 核以上 → 可以承载 3~4 个 CI lane；
- 是虚机（MAC 固定假地址 + `Win32_ComputerSystem.Model` 显示 VMware/Hyper-V/VirtualBox）→ **不作备份落点**。

## 附录 B：关键配置速查

**.wslconfig**：见 §10 P0 第 5 条。

**Ollama（Windows，局域网可用）**
```powershell
[Environment]::SetEnvironmentVariable('OLLAMA_HOST','0.0.0.0:11434','Machine')
[Environment]::SetEnvironmentVariable('OLLAMA_MODELS','D:\ollama\models','Machine')
New-NetFirewallRule -DisplayName "Ollama 11434" -Direction Inbound -Protocol TCP -LocalPort 11434 -Action Allow
```

**WSL 端口转发（仅当服务必须跑在 WSL 内时）**
```powershell
netsh interface portproxy add v4tov4 listenaddress=0.0.0.0 listenport=11434 connectaddress=127.0.0.1 connectport=11434
netsh interface portproxy show v4tov4
```

**SMB 共享**
```powershell
New-Item -ItemType Directory -Force D:\share
New-SmbShare -Name share -Path D:\share -FullAccess "$env:COMPUTERNAME\admin"
Set-SmbServerConfiguration -EnableMultiChannel $true -EncryptData $false
```

**Mac 挂载 + 定时备份**
```bash
mount_smbfs -o soft,noatime //admin@ws04.lan/share /Volumes/share
restic -r /Volumes/share/restic/topems backup ~/TOPEMS --exclude node_modules --exclude target
```