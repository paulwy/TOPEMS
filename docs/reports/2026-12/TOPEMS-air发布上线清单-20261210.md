# air 上发布 · 上线清单（2026-12-10）

> 目标：把「以后所有发布固定在 air 执行」这件事从方案变成可跑状态。链路只有一条：**air 出包 → xingzhai 安装**，调度是 launchd 每 5 分钟跑一次窗口闸门 `release-window.sh`，窗口内才 `exec fastlane-release.sh --run`。
>
> 既定引擎不重写：`scripts/release/fastlane-release.sh`（构建/打包/scp/触发安装）、`scripts/release/install-release.sh`（校验/备份/重签/DSN 断言/120s 探针/自动回滚/记账）、`scripts/release/release-window.sh`（窗口闸门）、`deploy/launchd/com.topems.release-window.plist`（launchd 模板）。
>
> 当前状态：air 在 `192.168.110.95`（`Mac17,3`，构建 `26B131`，MAC `3A:54:DA:01:19:B6` 私有地址），22 端口可达但**我们的公钥未装**；xingzhai（`192.168.110.61`）同样没有我们的公钥。这两把 key 是全部工作的前置。

---

## 阶段 0 · 接入（硬阻断，必须先做）

- [ ] **air 装 WS10 公钥**（在 air 上执行一次）

```bash
mkdir -p ~/.ssh && chmod 700 ~/.ssh
echo 'ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIA++BMNwtftaKhjD6KL/sG/u61bRztHS0XRPwJdGzf9W topems-deploy' >> ~/.ssh/authorized_keys
chmod 600 ~/.ssh/authorized_keys
```

- [ ] **xingzhai 装 WS10 公钥**（同一把，用于核查生产账本与排障）

```bash
# 在 xingzhai 上执行
mkdir -p ~/.ssh && chmod 700 ~/.ssh
echo 'ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIA++BMNwtftaKhjD6KL/sG/u61bRztHS0XRPwJdGzf9W topems-deploy' >> ~/.ssh/authorized_keys
chmod 600 ~/.ssh/authorized_keys
```

- [ ] **地址固定**：路由器给 air 做 DHCP 保留；同时建议关掉「Wi-Fi 私有地址」（或改有线），否则 IP 与 MAC 都会漂。固定前脚本里一律用 `airdeAir.local`，不要写死 `.95`。
- [ ] WS10 侧补两个别名，后续所有核查走别名：

```
Host topems-air
    HostName 192.168.110.95
    User air
    IdentityFile C:\Users\pc\.ssh\id_ed25519_topems
    IdentitiesOnly yes

Host topems-prod
    HostName 192.168.110.61
    User xingzhai
    IdentityFile C:\Users\pc\.ssh\id_ed25519_topems
    IdentitiesOnly yes
```

验收：`ssh topems-air 'hostname; sw_vers -productVersion; uname -m'` 回 `airdeAir.lan / 26.x / arm64`。

---

## 阶段 1 · 核对 air 是否还是「可发布状态」

`Mac17,3` + 构建 `26B131` 与 11-28 runbook 记的 `26.6.2`、MAC `c0:c7:db:d1:02:50` 全不一致，**疑似换机或重装**，所以下面每条都要实测，不能沿用旧结论。

- [ ] 仓库在不在、远端对不对

```bash
cd ~/TOPEMS && git remote -v && git status -sb
git fetch origin main && git log -1 --format='%h %ad %s' origin/main
```

GitHub SSH 必须免交互：`ssh -T git@github.com` 应回 `Hi paulwy!`。不通就说明 `~/.ssh/id_ed25519`（GitHub 那把）没迁过来。

- [ ] Rust 工具链（决定能不能出包）

```bash
cat ~/TOPEMS/rust-toolchain.toml        # 需要 nightly-2026-07-01 + rustfmt + clippy
rustup show                              # 没装 rustup 就先装
cargo --version && rustc --version
which sccache                            # .cargo/config.toml 里 rustc-wrapper=sccache，缺了直接构建失败
```

- [ ] 依赖与运维工具

```bash
node -v          # check-destructive-sql.mjs 要用，≥20 即可
python3 -V       # status.json 由 python3 写
df -g ~ | tail -1                 # 可用 ≥ 20G（快车道门限 MIN_FREE_GB）
ls -d ~/cargo-target/topems 2>/dev/null || echo '构建缓存不存在（首轮会全量重编，约 25 分钟）'
```

- [ ] 既有 launchd 任务还在不在

```bash
launchctl print gui/$(id -u)/com.topems.release-fastlane 2>/dev/null | head -20
cat ~/topems-release/status.json 2>/dev/null
tail -20 ~/topems-release/fastlane.log 2>/dev/null
```

> 判断口径：如果 `status.json` 停在 12-09 那轮、`~/cargo-target` 也还在，说明是同一台机器只是换了网络；如果两个都不存在，按「全新机器」把阶段 2 之后的步骤全做一遍。

---

## 阶段 2 · 打通 air → xingzhai（发布链真正要用的方向）

fastlane 里 `PROD` 默认是 **`topems-prod` 这个 ssh 别名**，`PROD_REPO=/Users/xingzhai/topems`，`PSQL_PROD=/opt/homebrew/bin/psql`。这三个默认值就是 air 侧必须满足的契约。

- [ ] air 的公钥进 xingzhai 的 `authorized_keys`（**方向别搞反**：不是 xingzhai 的 key 进 air）

```bash
# air 上
ssh-keygen -t ed25519 -f ~/.ssh/id_ed25519 -N '' -C air@$(hostname -s)   # 已有就跳过
cat ~/.ssh/id_ed25519.pub        # 把这行贴到 xingzhai 的 ~/.ssh/authorized_keys
```

- [ ] air 的 `~/.ssh/config` 加别名

```
Host topems-prod
    HostName 192.168.110.61
    User xingzhai
    IdentityFile ~/.ssh/id_ed25519
    IdentitiesOnly yes
    ServerAliveInterval 20
```

- [ ] 逐条验证（任何一条失败，fastlane 都会 `prod_unreachable` 直接跳过）

```bash
ssh -o BatchMode=yes topems-prod 'tail -1 ~/topems/ops/release-ledger.jsonl'      # 读账本
ssh -o BatchMode=yes topems-prod 'ls -l /opt/homebrew/bin/psql && psql --version'  # psql 路径
ssh -o BatchMode=yes topems-prod 'ls -d ~/topems/releases ~/topems/scripts/release/install-release.sh'
ssh -o BatchMode=yes topems-prod 'ls -l ~/topems/scripts/ops/deploy-record.sh ~/topems/scripts/db/migrate.sh'
```

- [ ] 迁移守卫的依赖：`node` 在 air 上、`scripts/ci/check-destructive-sql.mjs` 在构建树里（随仓库走，无需额外准备）

---

## 阶段 3 · 装窗口闸门（替代直连快车道）

- [ ] 先退掉直连任务，避免两条路径同时跑

```bash
launchctl bootout gui/$(id -u)/com.topems.release-fastlane 2>/dev/null || true
```

- [ ] 装闸门（模板已按 `/Users/air` 写好，用户名不同就改 `ProgramArguments` 与两个日志路径）

```bash
cd ~/TOPEMS
cp deploy/launchd/com.topems.release-window.plist ~/Library/LaunchAgents/
launchctl bootout   gui/$(id -u)/com.topems.release-window 2>/dev/null || true
launchctl bootstrap gui/$(id -u) ~/Library/LaunchAgents/com.topems.release-window.plist
launchctl print gui/$(id -u)/com.topems.release-window | head -20
```

- [ ] 判定逻辑自检（不构建、不碰生产）

```bash
bash scripts/release/release-window.sh --check      # 期望 RELEASE_WINDOW=open|closed
touch ~/topems-release/PAUSE && bash scripts/release/release-window.sh --check   # 期望 paused
rm ~/topems-release/PAUSE
tail -5 ~/topems-release/window.log
```

- [ ] 节奏定档（只改 plist 的 `EnvironmentVariables`，不改脚本）

| 档 | DAYS | START | END | 说明 |
|---|---|---|---|---|
| A（推荐） | `1-5` | `09:30` | `18:30` | 白天提交白天上线，夜里与周末冻结；窗口外合入的主干，窗口一开自动补发 |
| B | `3` | `21:00` | `22:30` | 每周三晚发一次 |

改完 `launchctl bootout` + `bootstrap` 重新加载才生效。

---

## 阶段 4 · 首跑验收（窗口内做）

- [ ] `bash scripts/release/fastlane-release.sh --check` → 应报「可发布：主干 xxxxxxxx」，不构建
- [ ] 窗口内跑一轮 `--run`，逐项对照

```bash
cat ~/topems-release/status.json                  # {"result":"release","reason":"ok",...}
tail -50 ~/topems-release/fastlane.log
ssh topems-prod 'tail -1 ~/topems/ops/release-ledger.jsonl'   # commit 与 origin/main 一致
ssh topems-prod 'tail -5 ~/topems/releases/RELEASES.md'
curl -s -o /dev/null -w '%{http_code}\n' https://www.topmap.net/api/server/health   # 200
```

- [ ] 反向验证：窗口外往主干推一个空提交，等 2 拍，生产版本不动、`window.log` 连续记「跳过」；进入窗口后第一拍自动补发。

---

## 阶段 5 · 长期稳定（air 是笔记本，这是最大变量）

- [ ] **睡眠**：合盖或休眠时 launchd 的 5 分钟节拍会停，醒来才补一拍。发布窗口内要求：接电源、不合盖，或 `sudo pmset -c sleep 0` 临时禁睡眠。
- [ ] **磁盘**：`MIN_FREE_GB=20`，本地只留 3 个包；`~/cargo-target/topems` 会持续长大，每两周清一次旧产物。
- [ ] **暂停/恢复**：`touch ~/topems-release/PAUSE`（停）/ `rm`（恢复）。
- [ ] **手工回滚**（生产侧，air 上执行）

```bash
ssh topems-prod 'cd ~/topems/bin && cp -p topems-server.prev topems-server && launchctl kickstart -k gui/$(id -u)/com.topems.server'
ssh topems-prod 'cd ~/topems && bash scripts/ops/deploy-record.sh --kind rollback --target <sha> --note "手工回滚：<原因>"'
touch ~/topems-release/PAUSE
```

- [ ] **巡检**（可选，不依赖 air 在线）：WS10 每天读一次 `status.json` + 生产账本，异常才提醒。

---

## 边界（写清楚，避免走回头路）

- air **不跑生产实例、不存生产库、不挂生产常驻服务**；生产二进制与库只在 xingzhai。
- 生产**禁止** `sqlx migrate run`，迁移只走 `migrate.sh apply --only <v>`；破坏性迁移一律停等人。
- 前端静态（`dist/current`）仍是独立链路，本轮不动；后端快车道稳跑 24 小时无回滚后再合并。
- ws04 只做开发与 runner，不再进发布链。

## 待你拍板

1. 节奏选 **A** 还是 **B**。
2. air 能否在窗口内保持在线（接电源、不合盖）？做不到就接受「air 一上线才补发」的时延。
3. air 是否重装过——若确认是重装，阶段 1 全量走一遍并把 runbook 的 MAC/版本/IP 改掉。
4. 是否由 WS10 接管每日发布巡检。