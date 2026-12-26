# Runner noble（24.04）重建 Provision Runbook

> 状态：**人工停机窗口操作手册**。发行版重建、`_work` 迁移、runner 单元重注册须由人工/provision 流程在低峰窗口完成；自动化代理（agent）不远程重建发行版、不停机、不改注册表/计划任务/服务。
> 适用：resolute 四台 **ws03 / ws04 / ws07 / ws09** 重建到 noble 基线；ws01/06/08/10 已是 noble，只做 `--check` 复核。
> 基线口径（2026-12-26 拍板）：Ubuntu 24.04 noble、内网镜像 aliyun、PG 沿用 PGDG。

## 1. 基线锚点

| 项 | 目标 | 仓库/实况依据 |
|---|---|---|
| OS | Ubuntu 24.04 noble | 已在位 noble 四台 ws01/06/08/10 |
| apt 镜像 | `https://mirrors.aliyun.com/ubuntu/` | ws06 实况 `ubuntu.sources` |
| PG 源 | PGDG `noble-pgdg`（apt.postgresql.org） | ws06 实况 `pgdg.list` |
| PG 包 | `postgresql-18` + `-18-jit` + `-18-pgvector` + `postgresql-client-18` | 不装 meta `postgresql-client`，不留 client-16/19 |
| Rust | `nightly-2026-07-01` | `rust-toolchain.toml` |
| Node | 22.23.5（engines `^22.0.0`） | 根 `package.json` |
| pnpm | 9.15.9（packageManager） | 根 `package.json` |
| runner 用户 | `tykj`，`$HOME=/home/tykj` | `docs/ci/runner-policy.md` |

## 2. 红线

- ❌ agent 远程 `wsl --shutdown`、`wsl --unregister`、删除旧发行版或 vhdx；
- ❌ agent 远程改注册表/计划任务/systemd 服务、远程迁移 `_work`、远程重注册 runner；
- ❌ 为对齐而回退/摘除生产库、改基线或 allowlist；不连生产库。
- ✅ 发行版新建、`_work` 迁移、runner 重注册由人工在停机窗口完成；本 runbook 的脚本只负责**新发行版内的系统/源/工具链/PG 对齐**。

## 3. 流程（人工窗口，逐台）

1. **停机窗口**：确认 GitHub 仓库无 `in_progress` / `queued` run；WSL 内 `Runner.Worker=0`、各 Listener 已停；无并行会话持有 WSL。
2. **新建 noble 发行版**（人工在宿主侧完成，不在本脚本范围）：导入/安装 Ubuntu 24.04，确认 `. /etc/os-release` 的 `VERSION_CODENAME=noble`。
3. **运行 provision 脚本**（在新 noble 发行版内，root）：
   ```bash
   # 先只读复核（不落变更），确认缺口清单
   bash ops/runner/provision-noble-runner.sh --check
   # 对齐安装/配置
   bash ops/runner/provision-noble-runner.sh --apply
   # 收尾再复核一次
   bash ops/runner/provision-noble-runner.sh --check
   ```
4. **迁移 `_work` 与重注册 runner**（人工/既有 provision 流程，不在本脚本范围）：参照 `ops/runner/lane-reconcile.sh` 的单元名、labels、目录与 `config.sh --unattended` 参数口径。
5. **事后复核**：`psql --version` 为 18.x、`node --version` 为 v22、`pnpm --version` 为 9.15.9、`tykj` 视角 `rustc --version` 为 nightly-2026-07-01；9 个 Listener 上线后跑一轮 CI 冒烟。

## 4. 脚本口径说明

`ops/runner/provision-noble-runner.sh`：

- `--check`（默认）：只读复核 OS codename、apt 镜像/suite、PGDG 源、PG 包与残留 meta/旧 client、Node/pnpm/Rust 版本；退出码 0 通过，1 有缺口。
- `--apply`：写 aliyun noble 源、PGDG noble-pgdg 源、安装 PG18/pgvector/client-18、装 Node 22.23.5 + pnpm 9.15.9、在 `tykj` 视角装 Rust nightly-2026-07-01。
- 不做：发行版重建、`_work` 迁移、runner 重注册、systemd 单元安装、Docker CE 源（若 CI 仍依赖 docker，单独评估 noble 对应源）。

## 5. 已知边界

- Docker CE：ws04/ws09 现有 aliyun docker-ce resolute；重建到 noble 后若 CI 仍用 docker，先确认依赖再单独配 noble 源，本脚本不默认安装。
- Rust 安装走 `tykj` 用户；root 裸调 `rustup` 取不到 default（历史踩坑），复核必须在 `tykj` login 视角做。
- PSQL 小版本以仓库 PGDG 打包为准（实况 18.7），脚本只拦大版本越界，不钉小版本号。
