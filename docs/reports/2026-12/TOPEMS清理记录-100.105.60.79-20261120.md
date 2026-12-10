# TOPEMS 清理记录 · 100.105.60.79（2026-11-20）

> 目标机：`100.105.60.79`（Tailscale 内 `WIN-4C5NJEE7NLV`，Windows + WSL2）
> 发行版：`Ubuntu-26.04`（Ubuntu 26.04.1 LTS，systemd 为 PID1）
> 执行通道：Windows OpenSSH（22，`Administrator`）→ `wsl -d Ubuntu-26.04 -u root`
> 结论：**该机上的 TOPEMS 部署已整体移除，机器回到未部署状态**。

## 1. 清理前的现场

| 对象 | 位置 | 体积 |
|---|---|---|
| 应用（二进制/前端/配置/日志） | `/opt/topems` | 1.1 G |
| 仓库骨架 | `/root/topems` | 955 M |
| 部署备份与日志 | `/root/topems-deploy` | 3.8 G |
| 部署工作目录 | `/root/.topems-deploy` | 355 M |
| 端口配置 | `/etc/topems`（29 份 `port-*.conf`） | 120 K |
| 服务日志 | `/var/log/topems`（29 份 `*.log`） | 87 M |
| 崩溃日志 | `/panic-topems-server.log`、`/panic-topems-mobile.log` | 8.6 K |
| 数据库 | `topems`（73 MB，roles `topems` / `topems_app`） | 73 M |
| 单元文件 | 30 个 `topems*`（当前未加载，服务处于停止态） | — |
| nginx 入口 | `/etc/nginx/conf.d/topems-local.conf`（+`.bak`） | — |
| 依赖包 | postgresql-18(+jit+pgvector)、client/common、redis-server/tools、nginx/common | — |
| Windows 转发 | portproxy `3000`、`8000`、`2222` → WSL IP | — |
| Windows 计划任务 | `TopemsStartServices`、`TopemsWslKeepAlive`、`WSL-SSH-PortProxy-Sync` | — |
| Windows 防火墙 | `TOPEMS-LAN-3000`、`TOPEMS-LAN-8000` | — |
| Windows 残留脚本 | `E:\topems-start-services.cmd`、`E:\wsl-keepalive.cmd`、`C:\Users\Administrator\wsl-ssh\`（11 个文件） | — |

合计可回收约 **6.2 GB**（不含 WSL 虚拟磁盘的回收延迟）。

## 2. 已执行的清理

**WSL（Ubuntu-26.04）**
1. 停用并删除 30 个 `topems*` 单元 + drop-in，`daemon-reload` + `reset-failed`；
2. 停 `nginx` / `redis-server` / `postgresql`；
3. `DROP DATABASE topems`、`DROP ROLE topems_app`、`DROP ROLE topems`；
4. 删除 `/opt/topems`、`/root/topems`、`/root/topems-deploy`、`/root/.topems-deploy`、`/etc/topems`、`/var/log/topems`、`/panic-topems-*.log`、nginx 的 `topems-local.conf`；
5. `apt purge` 全部 PG/Redis/nginx 相关包并 `autoremove --purge`（连带 `ssl-cert`、`sysstat`、`libc6-dev`、`libc-dev-bin`）；
6. 删除 `/var/lib/postgresql`、`/etc/postgresql`、`/var/log/postgresql`、`/var/lib/redis`、`/etc/redis`、`/etc/nginx`。

**Windows（WIN-4C5NJEE7NLV）**
1. 注销 3 个计划任务（并已记录其指向，见下）；
2. 删除 portproxy `3000`/`8000`/`2222`（保留与本次无关的 `10819 → 127.0.0.1:10809`）；
3. 删除防火墙规则 `TOPEMS-LAN-3000`/`TOPEMS-LAN-8000`；
4. 删除 `E:\topems-start-services.cmd`、`E:\wsl-keepalive.cmd`、`C:\Users\Administrator\wsl-ssh\`（含 `sync-wsl-ssh-portproxy.ps1` 及诊断文件）。

被删除任务的原指向（供追溯）：

| 任务 | 执行体 | 触发器 |
|---|---|---|
| `TopemsStartServices` | `E:\topems-start-services.cmd` | 登录 |
| `TopemsWslKeepAlive` | `E:\wsl-keepalive.cmd` | 登录 + 开机 |
| `WSL-SSH-PortProxy-Sync` | `powershell … C:\Users\Administrator\wsl-ssh\sync-wsl-ssh-portproxy.ps1` | 登录 + 定时 |

## 3. 清理后校验（实测）

| 检查项 | 结果 |
|---|---|
| `systemctl list-unit-files 'topems*'` | 0 |
| 已加载 / failed 单元 | 0 / 0 |
| `/opt` 内容 | 空 |
| `/root` 内容 | 仅 `fix53.patch`（0 字节，部署期调试残留） |
| `psql` / `redis-server` / `nginx` | 均未安装 |
| `dpkg` 中 PG/Redis/nginx 残留 | 无 |
| 监听端口 | 仅 `:22`（sshd）、`:53`（systemd-resolved） |
| 各处 `topems` 路径（全盘扫描） | 仅 `/root/.debug/root/topems`（53 MB 调试符号目录，未删） |
| Windows 计划任务 / 防火墙 / portproxy | 0 / 0 / 仅 `10819` |
| 磁盘 | 950 G free / 1007 G |
| systemd | `running` |

## 4. 必须说明的一件事：数据库没有备份成功

清理脚本里先停了 PostgreSQL，然后才执行 `pg_dump`，撞上「database system is shutting down」，导出的 dump 为 **0 字节**；随后的 `DROP DATABASE` 也失败。最终数据是在 `apt purge postgresql-18` 的 `Dropping cluster main` 步骤随集群一并删除的。

**因此 `topems` 库（73 MB）不可恢复，本次没有任何可用备份。** 这是执行顺序上的错误：应当先 `pg_dump` 再停服务。如果这套库里的数据本应保留，损失已经造成。

## 5. 有意保留 / 待你决定

| 项 | 说明 | 处理建议 |
|---|---|---|
| `~/.wslconfig` 中的 `memory=12GB`、`swap=4GB`、`swapFile=E:\wsl-swap\swap.vhdx`、`vmIdleTimeout=86400000` | 部署期为这套应用加的 VM 资源配置；`E:\wsl-swap\swap.vhdx` 实占 4 GB | 若不再用，删掉这几行并删 `E:\wsl-swap`，可再回收 4 GB |
| `E:\` 根目录约 200 个 `_wsl_*.log`、`_env_*`、`_fix_rls_b1.ps1`、`wsl-lan-setup.cmd`、`_topems-start-services.log` | 部署调试期产物，散落在盘根，体积都很小 | 可按前缀批量删除（建议先备份再删） |
| `/root/.debug`（53 MB） | 调试符号目录，内含 `root/topems/target/release` 产物与系统 `.build-id` | 属于构建/调试痕迹，非部署本体，未擅自删除 |
| `journalctl` 163 MB | 其中大部分是 29 个 topems 单元的历史日志 | `journalctl --rotate && journalctl --vacuum-time=1s` 可清空（机器级、不可恢复） |
| `C:\ProgramData\ssh\administrators_authorized_keys` 中本次加入的部署公钥 | 为打通清理通道临时授权 | 清理结束后建议删除该行：`Remove-Item` 对应行并 `Restart-Service sshd` |

## 6. 若要重新部署（相对原设计的变更）

1. **依赖包已卸载**：需重新 `apt-get install postgresql postgresql-contrib postgresql-18-pgvector redis-server nginx curl ca-certificates`（离线环境需先备 `.deb`）。
2. **库与角色已不存在**：需在干净的 PG 集群上重新建库、建角色、装载 schema 与参考数据。
3. **Windows 侧暴露链已全部删除**：portproxy 三条、三个计划任务、两条防火墙规则都要重建。
4. **`portproxy → WSL IP` 这套暴露模型在本机不稳定**：WSL 每次重启 IP 都会变（本次即为 `172.18.131.146`，重启后旧规则使 2222/3000 全部失效）。重建时建议改用 `WSL-SSH-PortProxy-Sync` 那样的自动同步任务，或直接改用 Tailscale 路由/反代，避免手工对齐 IP。
5. **该机 WSL 会空闲停机**：`vmIdleTimeout` 到期后 VM 自动停止，服务随之消失；需要常驻就得保留 KeepAlive 机制。

---

*记录时间：2026-11-20。本文所有"实测"数据来自对 `100.105.60.79` 的实际执行输出；未经验证的事项已标注。*
