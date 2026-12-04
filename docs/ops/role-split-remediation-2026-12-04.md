# 角色分工通知的落实记录（2026-12-04）

> 对应通知：`docs/deploy/notice-xingzhai-role-split-2026-12-04.md`
> 回函：`docs/deploy/reply-xingzhai-role-split-2026-12-04.md`

## 一、结论

通知里的规则本身合理，但**现场与通知描述有四处实质性偏差**，其中两处已经在裸奔：

1. 发布不止两个脚本 —— 实际在跑第三条链路，77 次替换无留痕，最近一次 12-04 02:34 来源不明；
2. 备份断了 3 天 —— 主仓挂不上、第二仓目录被删，两仓同时不可用；
3. 12-02 18:48 有一次 `git` 回滚，把 12-01 做的可靠性加固全部抹掉（增量缓存检测、磁盘 25% 预警、air 仓检查），这是上面第 2 项的放大器；
4. 两条发布链路共用 `target` 但只有一条拿锁，并发时互相踩。

本轮已逐项处置，见下。

## 二、处置明细

### 1. 备份恢复

| 项 | 处置 | 结果 |
|---|---|---|
| air 第二仓 | 目录不存在 → 重建 `restic init` | 快照 `e824f1e3`（3.037GiB/796MiB，49s），累计 2 快照 801M |
| 主仓 TC | 钥匙串 acct 为"星斋"，`security -w` 被 ACL 拒绝（会弹窗阻塞） | 未恢复，需 `.secrets/tc.env` 填基站密码 |
| tc-mount.sh | 重写：读 `tc-mount.env`、落 `ops/tc-mount.state`、无凭证记 `no-credential` 而非静默 exit | 0.016s 返回，不弹窗 |
| 备份脚本 | 主仓不可用不再整体失败，降级跑第二仓，状态标 `degraded` | 实跑 `DEGRADED 主仓=unavailable，第二仓 ok` |

### 2. 发布留痕

- `ops/release-ledger.jsonl` 新建，记录 bin sha256 + commit + 时间 + 经哪个脚本；
- 当前 `b59f9b6c…`（12-04 02:34）已按 `via=manual-unrecorded` 补录，commit 标 `UNKNOWN`；
- `bin/topems-server.sha256` 原记录 `db6eec60…` 与实际不符，已重算；
- `releases/RELEASES.md` 追加该次未留痕记录，写明回滚锚点为 `bak-20261204-0234`。

### 3. 并发锁

`build-prod-mac.sh do_build()` 补上与 `build-release.sh` 同一把 `target/.release.lock.d`（mkdir 原子锁、3h 陈旧回收、EXIT 释放）。实测占用时正确 die。

### 4. 门禁重建（`scripts/ops/reliability/health-gate.sh`）

12-02 被回滚后只剩 8 项旧检查。已重写为：

| 检查 | 级别 |
|---|---|
| server health / degraded_count | FAIL |
| launchd 三件套 | FAIL |
| 本地 dump ≤26h | FAIL |
| 主仓 TC 挂载 | WARN（有第二仓兜底） |
| 主仓快照 ≤26h | FAIL（挂载时） |
| 第二仓快照 ≤26h | WARN |
| air 密码副本在位 / air 可用 ≥30G | WARN |
| 双仓均无快照 | FAIL |
| backup-state：ok/degraded/failed | OK/WARN/FAIL |
| 磁盘 <15% / <25% | FAIL / WARN |
| 增量缓存 0 文件 / <5G / ≥5G | OK / WARN / FAIL |
| bin 指纹是否在发布账本 | WARN |
| 脚本 `$VAR`+中文 展开隐患 | WARN |

当前实跑：PASS 项 9 个，WARN 3 项（TC 未挂载、备份降级、无脚本隐患残留）。耗时 2.6s。

### 5. 脚本隐患清零

`$VAR` 紧跟中文括号会被 bash 吞进变量名，`set -u` 下报 unbound variable，且**只出现在报错分支**。本轮共修 9 处，全部在失败路径上：

- `scripts/release/build-release.sh:120` —— 发布锁冲突提示（这条一旦触发就是发布失败，脚本会先崩）
- `scripts/ops/tc-mount.sh:36` —— 备份自愈入口（就是这次断 3 天的直接原因之一）
- `scripts/ci/check-cargo-fmt.sh` ×2、`check-migration-insert-shape.sh`、`check-ledger-ddl-drift.sh`
- `scripts/dev/verify-runtime-permissions.sh`、`scripts/migration/validate.sh`、`deploy-rls-failclosed-prod.sh`、`topems.sh`

复扫 `scripts/**/*.sh` 全部 0 残留，并把这条扫描做成门禁常驻项。

### 6. 磁盘

- `bin/` 曾积 77 份历史二进制共 19G → 保留最近 5 份，释放 **18G**；
- `disk-guard.sh` 增加常驻卫生段：每次运行保留最近 5 份 `bak-*`，放在水位判断之前（水位充足也执行），避免再堆；
- 磁盘可用 69G → **87G（58%）**。

## 三、当前状态

```
服务      pid 39826（12-04 02:34 起），health ok，31 模块 degraded 0
版本      b59f9b6c…（来源不明，已补录账本）
备份      air 仓可用（快照 0h 前）；TC 主仓待凭证
门禁      2.6s，9 项 OK / 3 项 WARN，无 FAIL
磁盘      87G 可用（58%），target 15G
```

## 四、未闭环

1. **TC 主仓**：需在 `.secrets/tc.env` 填 `TC_PASS`（基站密码，非 Apple ID）。填好后 `bash scripts/ops/tc-mount.sh` 即挂载，再跑一次备份即可双仓。
2. **12-04 02:34 那版二进制**：无 commit 可追溯，等 air 侧答复；否则下次发布直接覆盖。
3. **67 个未推送提交**（`feat/b3-ar-collection-writeback`）：走 PR 还是 rebase 推 main，待 air 确认。
4. **两套发布链路并存**：`build-release.sh + install-release.sh`（通知口径、有包有哈希有探针）与 `build-prod-mac.sh deploy`（直编 target、无包）。现已都能写账本，但建议收敛到前者，需要用户拍板后给后者加守卫。
5. **同 target 混编风险**：`build-release.sh` 用 `topems-build` 源码树编到 `topems/target`，而 `build-prod-mac` 用当前工作区分支编同一处。增量编译虽按路径判失效，但发布前夕若工作区在 feature 分支，建议先 `cargo clean -p topems-server` 再发。
6. **飞书告警未配**：`.secrets/ops-alert.env` 仍缺，无人值守时只能桌面通知。
7. **12-02 18:48 的批量回滚来源未明**：需要查清是谁/什么流程做的（`git checkout`、同步脚本或人工恢复），否则加固仍可能被再次抹掉。
