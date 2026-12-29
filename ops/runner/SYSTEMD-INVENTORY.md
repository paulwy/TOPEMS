# systemd 定时任务清单（8 宿主）

本目录的 `.timer` / `.service` 与 `dropins/` 是 8 台宿主上实际部署的 unit 文件快照。
**加这批文件的起因**：2026-12-26 做全量核对时发现，池子上有 4 套自动化（`ci-auto-rerun`、
`ci-image-prewarm`、`ci-watch-snapshot`、`topems-mirror-sync`）连同它们的脚本完全没有版本控制，
只存在于各台 `/etc/systemd/system` 和 `/usr/local/bin`；另有 9 种 drop-in 也一样。
出问题只能靠 `ssh` 上去看，无法评审、无法回滚。

## 部署位置约定

| 仓库路径 | 主机路径 |
|---|---|
| `ops/runner/<name>.timer` `.service` | `/etc/systemd/system/<name>.timer` `.service` |
| `ops/runner/<name>.sh` `.py` | `/usr/local/bin/<name>.sh` `.py` |
| `ops/runner/dropins/<unit>.d/<conf>` | `/etc/systemd/system/<unit>.d/<conf>` |
| `ops/runner/standby/<name>` | `/etc/systemd/system/<name>`（仅 WS09 备机版） |

## 本批新增（2026-12-26）

### 单元（8 个）

| unit | 周期 | 装在 | 脚本 | sha256(前12) |
|---|---|---|---|---|
| `ci-auto-rerun` | 10min | WS04 | `/usr/local/bin/ci-auto-rerun.py` | svc `a2d959cd86a2` / timer `90a1af5eab34` |
| `ci-image-prewarm` | 1h | WS01–WS10 全部 8 台 | `/usr/local/bin/ci-image-prewarm.sh` | svc `3b50f5cd5d77` / timer `5cb6de5aa1a8` |
| `ci-watch-snapshot` | 每日 04:20 UTC（日历型） | WS04 | `/usr/local/bin/ci-watch-snapshot.sh` | svc `5cb0ca68497c` / timer `34ae8d5da83c` |
| `topems-mirror-sync` | 5min | WS01 / WS06 / WS08 | `/usr/local/bin/topems-mirror-sync.sh` | svc `95f2749ae70c` / timer `33dc155ee2e7` |

### 脚本（4 个，均已核对无明文凭据）

| 脚本 | 大小 | sha256(前12) |
|---|---|---|
| `ci-auto-rerun.py` | 7914B | `1b4a931e2c21` |
| `ci-watch-snapshot.sh` | 4905B | `1369e02d968a` |
| `ci-image-prewarm.sh` | 693B | `142e137db0fd`（8 台完全一致） |
| `topems-mirror-sync.sh` | 291B | `39bd975382a9`（3 台完全一致） |

### drop-in（9 个）

| 目标 unit | 文件 | 生效值 | sha256(前12) | 装在 |
|---|---|---|---|---|
| `topems-codeload-upstream-refresh.service` | `zzz-timeout.conf` | `TimeoutStartSec=1800` | `b43e8b85c89e` | 8 台 |
| `topems-runner-watchdog.service` | `zzz-timeout.conf` | `TimeoutStartSec=900` | `b7f1c9bec893` | 7 台 |
| `topems-runner-watchdog.service` | `10-webhook.conf` | `EnvironmentFile=/etc/topems-webhook.env` | `11ee6a1277a9` | 7 台 |
| `topems-lane-reconcile.service` | `zzz-timeout.conf` | `TimeoutStartSec=900` | `b7f1c9bec893` | WS04 / WS09 |
| `topems-label-reconcile.service` | `zzz-timeout.conf` | `TimeoutStartSec=900` | `b7f1c9bec893` | WS04 |
| `runner-health-guard.service` | `zzz-timeout.conf` | `TimeoutStartSec=1200` | `38772ce18f7a` | WS04 |
| `topems-log-archive.service` | `zzz-timeout.conf` | `TimeoutStartSec=1800` | `1c14d8dc14a4` | WS04 |
| `topems-log-archive.timer` | `zzz-interval.conf` | 清空 `OnUnitActiveSec` + `OnUnitInactiveSec=5min` | `d13d34eaef3f` | WS04 |
| `topems-runner-chown.service` | `sccache.conf` | `SCCACHE_DIR` / `SCCACHE_CACHE_SIZE=20G` | `ed706efeda1f` | WS04 |

这些 drop-in 的共同点：**只加不改原 unit**。`zzz-timeout.conf` 解决 `Type=oneshot` 默认
`TimeoutStartSec=infinity` 导致 gh 卡死时永久 `activating`、timer 静默停摆的问题；
`zzz-interval.conf` 解决「单轮耗时 > timer 周期」导致的零间隔常驻。

### 备机变体（2 个）

`topems-lane-reconcile` 在 WS04 是控制面、在 WS09 是备机，两份 unit 有意不同：

| 差异 | WS04（控制面，见 `topems-lane-reconcile.service`） | WS09（备机，见 `standby/`） |
|---|---|---|
| `Environment` | 无 `STANDBY` | `STANDBY=1` |
| `EnvironmentFile` | 无 | `topems-gh-token.env` |
| `After` | 无 | `network-online.target` |
| timer 抖动 | 无 | `RandomizedDelaySec=60` |

## 已清理的僵尸（2026-12-26 删除）

- `topems-lane-heal.service/.timer/.sh` — 无任何主机部署，早期设计残留 → 已删除
- `topems-runner-sync.service/.timer/.sh` — 2026-12-25 全池停用 → 已删除

删除前逐台复核 8 台：`/etc/systemd/system/` 无文件、`timers.target.wants/` 无链接、
`/usr/local/bin/` 无脚本、`systemctl list-timers --all` 零命中，仓库内无其他引用。

## 部署方式（手工，尚无 install 脚本）

```bash
# unit
sudo install -m 644 ops/runner/<name>.timer /etc/systemd/system/
sudo install -m 644 ops/runner/<name>.service /etc/systemd/system/
# 脚本
sudo install -m 755 ops/runner/<name>.sh /usr/local/bin/
# drop-in
sudo install -D -m 644 ops/runner/dropins/<unit>.d/<conf> /etc/systemd/system/<unit>.d/<conf>
sudo systemctl daemon-reload
sudo systemctl enable --now <name>.timer
```

## 2026-12-26 已对齐

`topems-codeload-upstream-refresh.timer` 此前 7 台是 166B 旧版（缺 `Persistent=false`），
WS04 是 183B 仓库版。已把 7 台刷成仓库版，8 台 sha 统一为 `2d6b13986f37`；
`daemon-reload` 后 `NextElapseUSecMonotonic` 未变、service 未被打断。

`ci-image-prewarm.timer` 在 WS01 的 `Description` 误写为 `every 6h`（实际 `OnUnitActiveSec=1h`），
已改为 `hourly`，8 台 sha 统一为 `5cb6de5aa1a8`。

## 漂移比对基线

`systemd-manifest.tsv` 记录每个 unit / drop-in / 被 systemd 调用脚本的期望 sha256 与部署宿主
（135 行 / 135 文件 / 8 台 441 个实际文件；`path` 以 `/` 开头表示脚本的绝对路径）。
其中 32 行是 sccache 容量 drop-in：WS04 31 个 `topems-*.service.d/sccache.conf`（统一 30G，
模板 `dropins/sccache-home-30g.conf`）+ WS10 `topems-gov.service.d/sccache.conf`（`/opt/gh/sccache`，
模板 `dropins/sccache-optgh-30g.conf`）。
改动 unit 或脚本后必须同步更新该文件，否则 `systemd-drift.sh` 会报 `DRIFT`。
2026-12-29 起 `/usr/local/bin/systemd-drift.sh` 自身也进基线（此前不在），改它同样要同 PR 改期望 sha。

```bash
sudo install -m 644 ops/runner/systemd-manifest.tsv /etc/topems/
sudo install -m 755 ops/runner/systemd-drift.sh /usr/local/bin/
systemd-drift.sh --brief
```

脚本只读，退出码 0/1/2 可直接当巡检判据。详见 `README.md` 的「漂移比对」一节。

要把仓库版本装回宿主时用 `ops/runner/systemd-apply.sh --src <仓库目录> --apply`
（默认 dry-run；只做 `install` + 一次 `daemon-reload`，不 enable / restart）。
落盘前会校验源文件 sha256 与 `systemd-manifest.tsv` 一致，不符直接拒装，避免把机器上的手改当基线回灌。
