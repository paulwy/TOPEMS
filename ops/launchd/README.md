# ops/launchd — 本机常驻巡检单元

这两个 launchd 单元跑在同一台生产机（Mac mini），区别是查的东西不同：

| 单元 | 频率 | 查什么 | 包装脚本 | 产出 |
|------|------|--------|----------|------|
| `com.topems.patrol-migration-drift` | 1800s | 迁移插队 + 状态词表 | `scripts/ci/patrol-launchd-wrapper.sh` | `ops/patrol/` |
| `com.topems.ledger-drift-watch` | 3600s | 生产账本 checksum ↔ 仓库字节 | `scripts/ci/ledger-drift-launchd-wrapper.sh` | `ops/ledger/` |

两者都遵守同一套退出码口径， `ERROR`（读不到）不等于 `RED`（真漂移）：

- `0` 一致 → 只追加日志；从红/错恢复时发一条「已恢复」通知
- `1` DRIFT / RED → 写 `*-last-red.log` + 通知
- `2` 核对不可信 → 写 `*-last-error.log` + 通知（不当成漂移）
- `3` DB-UNREACHABLE → 写 `*-last-error.log` + 通知（不当成漂移）

通知只在**状态变化**时弹一次，不会每小时重复。

## 安装 / 重载

```bash
cp ops/launchd/com.topems.ledger-drift-watch.plist ~/Library/LaunchAgents/
launchctl unload ~/Library/LaunchAgents/com.topems.ledger-drift-watch.plist 2>/dev/null
launchctl load  ~/Library/LaunchAgents/com.topems.ledger-drift-watch.plist
launchctl list | grep com.topems.ledger-drift-watch
```

手动跑一次（不依赖 launchd）：

```bash
bash scripts/ci/ledger-drift-launchd-wrapper.sh; echo rc=$?
```

## 数据通道

`ledger-drift-launchd-wrapper.sh` 按优先级三选一，全部只读：

1. `TOPEMS_PROD_LEDGER_JSON=/path/to/prod_ledger.json` — 离线快照，不连库（适合 runner / 断网）
2. `TOPEMS_PROD_SSH_HOST=topems-prod` — 只读 ssh + psql
3. `TOPEMS_AUDIT_DSN`（默认 `dbname=topems_prod`）— 本机直连，与插队巡检同一条

plist 里不写任何口令或 DSN；要换通道改环境变量或 shell profile，不要写进单元文件（`check-launchd-secrets.sh` 会拦）。

## 与发布链的关系

`scripts/release.sh` 打 tag 前也会跑同一次核对（`prod_ledger_preflight`），
所以这里是「日常兜底」，发布时是「硬前置」：漂移（1）和不可信（2）阻断打 tag，不可达（3）只告警。

快照用法（先导出再离线比对）：

```bash
python3 scripts/ci/check-prod-ledger-drift.py --ssh-host topems-prod \
  --emit-ledger scripts/ci/data/prod_ledger.json
python3 scripts/ci/check-prod-ledger-drift.py --ledger-json scripts/ci/data/prod_ledger.json
```
