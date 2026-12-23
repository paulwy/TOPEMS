# TOPEMS 生产架构与协作闭环方案（xingzhai / air / NAS / WS 集群）

> 版本：**v0.7 草案**（2026-12-15 晚：P0-2 web 账本随 #1820 落地；v0.6 已含小时 dump、runner 审计、fastlane 对齐、#1815 rebase；P0-1/P0-3/P0-4 已执行；Q-1/Q-2/Q-3/Q-8 已答复）
> 状态：🟡 待最终拍板；代码类整改已以 PR 准备（#1816–#1820），合并、评审与窗口动作待指示
> 证据基线：2026-12-15 16:40–18:05 本机/air/GitHub 只读核查；命令见附录 A。
> 维护方式：**只追加、不抹历史**。每次细化更新 §0 变更记录、§3 状态、§10 路线图、§11 决策日志；被推翻的结论标 `~~删除线~~ + 已被 D-x 取代`，不要直接删。

---

## 0. 如何反复细化（维护约定）

1. 每条事项统一字段：**现状证据 → 决策 → 动作 → 验收标准 → 负责人 → 状态**。
2. 状态标记：🟢 已落地 / 🟡 进行中 / 🔴 未闭合 / ⚪ 待决策 / ⚫ 已废弃。
3. 决策编号 `D-xx`，一旦“拍板”就不再改结论；若要改，新增 `D-yy 取代 D-xx` 并写明原因。
4. 开放问题编号 `Q-xx`，用户回答后转成 `D-xx`。
5. 脚本/门禁/配置类改动走 PR（作者与推送均为 paulwy，评审回避作者/最后推送者）；本文档随同一 PR 更新。
6. 细化顺序：先清 P0 生产红项与密钥，再做 P1 告警/备份/恢复/测试环境，最后 P2 治理。

### 变更记录

| 版本 | 日期 | 变更 | 依据 |
|---|---|---|---|
| v0.1 | 2026-12-15 | 首版：现状实测、六环评估、目标角色、P0–P2 路线、待决策清单 | 本机核查 + 旧文档（附录 B） |
| v0.2 | 2026-12-15 | ① 查明 16:37 web 切换为绕过 publish-web 的裸拷贝（Q-8）；② 明确“air 发布到 xingzhai”的历史反转与目标形态（Q-1）；③ 增加生产/测试环境分离（Q-2）；④ 给出 RPO/RTO 建议值（Q-3）；⑤ 新增 D-9/D-10 与对应路线项 | `docs/deploy/release-pipeline.md`（12-02 废弃声明）、`deploy-prod.sh` 头注释、web-release.log、release-ledger、dist 时间戳、air 侧核查 |
| v0.3 | 2026-12-15 | 执行 P0-1：`publish-web.sh --prebuilt` 正规化 16:37 裸包（sha `1d09197ac`），新 current `topems-web-1d09197ac-20261215-171547`，线上 index 逐字节一致，health 转 PASS（exit 0）；确认 `publish-web.sh` 不写 RELEASES.md，web 账本自动化列入 P0-2 | web-release.log、VERSION、health 实测 |
| v0.4 | 2026-12-15 | 落地 P0-4：air→xingzhai 受限发布通道（`remote-release.sh` forced-command 白名单 + 专用密钥 + `air-release.sh` 客户端），ping/status/拒绝/上传/dry-run 实测通过；据 `release-role-split-2026-12-08.md` 修正为“air 出包、xingzhai 只安装”，新增 P0-6（air 出包/打包自动化缺口） | air 端到端 SSH 测试、`logs/remote-release.log` |
| v0.5 | 2026-12-15 | 纠正 P0-6：air 已有常驻 `fastlane-release.sh`（300s）承担构建/冒烟/打包/上传/安装/迁移闸门，17:19 包即其发布；P0-3 执行（air 生产 DSN/JWT 封存）；记录 fastlane 运行副本漂移、全权限 SSH、web 裸 `ln` 风险，转 P1-10；核查备份为每日 03:00 dump（144MB）+ACASIS+restic、`archive_mode=off` | air launchd/status/log、`~/.topems-secrets/`、xingzhai backups/PG 参数 |
| v0.6 | 2026-12-15 | ① 小时级 pg_dump 过渡备份上线（#1817，launchd 每小时 :17、留 24 份，首份 145M/13s）；② runner 只读审计（#1818：33 台 online/busy 但 in_progress 仅 4、queued 19，WIN/WS03/07/10 分组与 tail 标签缺口）；③ fastlane REPO 解析兼容仓库内/部署副本（#1819）；④ fastlane 前端改走 `publish-web.sh --prebuilt`（#1820：锁/nginx/逐字节校验/自动回滚/VERSION/自证）；⑤ #1815 rebase 到最新 main（`fb8d839d24`，无冲突）后重跑 CI；⑥ 判定 #1815 db-tests 红为 runner pgvector 容器初始化失败、#1819 OpenAPI 红为 TLS 中断/`not our ref` 抖动，均非代码问题 | launchd/hourly.log、`gh actions`、PR checks、rebase 实测 |
| v0.7 | 2026-12-15 | P0-2 代码随 #1820 落地：`publish-web.sh` 自证后写 `releases/RELEASES.md` web 段与 `deploy-registry.tsv`（新增 `--via`），不写二进制专用 `release-ledger.jsonl`；fastlane 去掉重复 web 台账登记、失败文案区分回滚/写账失败；沙箱两次发布验证 | 临时 REPO 端到端、shellcheck、#1820 |

---

## 1. 结论（TL;DR）

**架构方向合理：单台 Mac mini 承载生产、Cloudflare Tunnel 入站、本地 PG + TC/QNAP 备份、WS 集群跑 CI，适合当前规模。按 2026-12-08 v3 定案：air 出包、xingzhai 只安装；“air 发布到 xingzhai”已规范为受限通道（P0-4 已落地），不是把生产 DSN/密钥搬到 air。**

当前四个必须补齐的条件：**唯一发布入口、与开发隔离、可回滚可验证、故障可远程告警**。现状只满足一半，且 16:37 又发生一次绕过入口的 web 切换（health FAIL）。

针对用户三个答复的建议：

1. **Q-8（16:37 谁切的）**：无法从 shell 历史确定具体操作人（非交互执行不留 history），但可确定**不是 `publish-web.sh`**：无 web-release 日志、无 `web/VERSION`、RELEASES 无 web 条目、目录是裸构建产物。建议“补登记正规化”而非盲目回滚（见 §5.2）。
2. **Q-1（air 发布到 xingzhai）**：该模式在 2026-12-02 已被正式废弃（`release-pipeline.md` 顶部声明），现行是 **xingzhai 本机构建+安装**。建议保留“构建在 xingzhai”，但把 **air 作为发布发起方**：air 通过受限 SSH 部署密钥（forced-command）或 CI 触发 xingzhai 的发布包装脚本；air 不持生产 DSN/JWT。见 §5.3。
3. **Q-2（www 供其他机器访问生产，同时要测试/改代码）**：**生产与测试必须分离**。www 只跑稳定生产；另起一套 staging（独立端口/库/Redis/web 目录，Tailscale/LAN 或 CF Access 访问）供其他机器测试与改代码验证。见 §5.4。
4. **Q-3（RPO/RTO）**：建议 **RPO≤15 分钟（WAL 归档 + 每日基础 dump）、RTO≤2 小时**，并做月度恢复演练；无重启的过渡方案是 dump 提频到 1 小时。见 §6。

**不建议现在做的事**：不维护实际不承载流量的 k8s 双轨（`deploy-k8s.yml` 最近全 skipped、本机无 kubeconfig）；不做高可用双活；不把同局域网 QNAP 当“异地”；不回到“air 手工 rsync 出包”的旧链路。

---

## 2. 现状拓扑（2026-12-15 实测）

```
                        公网用户
                           │  HTTPS
                     Cloudflare 边缘（www/app.topmap.net）
                           │  Tunnel（cloudflared，出站，无需端口转发）
                           ▼
        xingzhai Mac mini（192.168.110.61/.18，生产 + 开发 + 备份编排 + 评审）
          nginx :80/:443  ── root dist/current/web（静态）
                           └─ proxy_pass 127.0.0.1:8099（com.topems.server, pid 60616）
          PostgreSQL（topems_prod，本地 /tmp socket，archive_mode=off）
          Redis / 其他模块（按需）
          备份：每日 03:00 pg_dump（留 7）+ 每小时 :17 增量 dump（留 24，#1817）
                → 本地 backups/、backups-hourly/ + TC ACASIS 归档
                restic → TC 主仓 + QNAP（192.168.110.41, share/home）
          launchd：server/nginx/cloudflared/health/restic/qnap-mount/patrol/git-mirror…

   air MacBook Air（Tailscale 100.77.157.1）        QNAP hbtykj（192.168.110.41）
     开发主力（docs/perf-c3 分支）                    SMB share=home，restic 仓 2eec5c2a4a
     无 nginx/cloudflared/server 在跑               （同局域网，非异地、非不可变）
     持有 .env / .env.production（含生产 DSN/JWT）
     restic 第二仓已删；salvage 分支仅本地

   WS 自托管 runner（GitHub paulwy/TOPEMS，2026-12-15 晚审计）
     33 台均 online 且 busy=true，但 in_progress run 仅 4、queued 19（Rust Tests 排队约 5.7–6.3h）
     分组：WIN 系列 9（win-01..07/10/11，疑似 WS04/其 VM）、WS03×4、WS07×4、WS10×16
     标签：io 33、heavy 27、lane-1/2 各 26、tail 仅 7（win-01/02/03/10/11、ws10-01/02）
     注：无 ws04 命名，仅有 topems-win-04（是否即 WS04、win 系列是裸机还是 VM 待确认 Q-5）；
         明细与只读处置步骤见 docs/audit/2026-12/runner-topology-2026-12-15.md（#1818）
```

### 2.1 机器角色与健康

| 机器 | 名义角色 | 实测状态 | 主要问题 |
|---|---|---|---|
| xingzhai | 生产 + 发布 + 开发 + 评审 + 备份编排 | server/nginx/cloudflared 运行；内存空闲约 76%、load≈2.3；数据卷可用约 66G；17:15 web 补登记后 health PASS；小时备份已上线 | 单机 SPOF；macOS 防火墙关闭；WAL/PITR 未开 |
| air | 开发主力（用户口径） | 可达；数据卷 177G 已用/253G 可用；无生产入口 | 持生产密钥；“air 发布”旧链路已废弃；restic 仓已删 |
| QNAP | 备份（NAS） | 已挂载、restic 首备成功、`check --read-data-subset=10%` 无错 | 同址、共享账号 share、私有 home、无不可变/异地 |
| TC/ACASIS | 本地外接归档 | dump 每日 03:00 归档（旧文档记录系统域 daemon） | 需复核当前归档与卷健康 |
| WS03/07/10（+WS04?） | CI runner + 开发 | 审计时 33 台均 online/busy；真实在跑仅 4、排队 19；tail 标签仅 7 台 | busy 与 job 数不匹配、标签分布不均、与开发混用；处置 SOP 见 #1818 |

### 2.2 GitHub 与发布治理

- 活跃账号：`paulwy`（owner/admin）；`topmap163` 为 air 机器账号。
- main 保护（实测）：`enforce_admins=true`、需 1 审批、必需上下文 `ci-fast`、`dismiss_stale_reviews=true`。
- CODEOWNERS：`* @paulwy @topmap163`，并对 `/svc/finance`、`/svc/erp`、`/scripts/release`、`/scripts/ops`、`/database`、`/.github` 单独列出。
- 发布脚本：`scripts/release/publish-web.sh`、`verify-web-release.sh`、`build-release.sh`、`install-release.sh`、`restart-prod.sh`（发布锁 `~/.topems-release.lock`）、`deploy-record.sh`、`scripts/deploy-prod.sh`（兼容入口）。
- 发布账本：`releases/RELEASES.md` 与 `ops/release-ledger.jsonl`；**RELEASES.md 中 web 条目为 0**（web 发布未入账本）。
- k8s：`deploy-k8s.yml` 仅 `v*` tag/手动，最近运行均 skipped；xingzhai 无 `~/.kube/config`，**当前未实际运行**。

### 2.3 “air 发布到 xingzhai”的历史结论（重要）

`docs/deploy/release-pipeline.md` 顶部明确：**自 2026-12-02 起，“air 构建 → xingzhai 安装”已废弃**，现行是 xingzhai 本机 `build-release.sh` 出包 + `install-release.sh` 安装。废弃理由：

1. 不启用 CI 出包时，air 成为单点（合盖即不能发）；
2. xingzhai 本身就是开发机，“生产机纯度”论据不成立；
3. air 磁盘最紧张，再养一份 target 不划算。

隔离方式由“机器隔离”降级为“工作树隔离 + 共用 target”。`scripts/deploy-prod.sh` 头注释仍写“air 出包 → xingzhai”，属**过时注释**，应随本次方案更正。

> 因此用户 Q-1 的“air 发布到 xingzhai（不一定合理）”：**手工 rsync 直写生产的旧模式不合理（12-02 废弃、12-08 又改为 air 出包）；当前规范为“air 出包 → 受限通道上传 → xingzhai 安装”**，通道已落地，见 §5.3。

---

## 3. 六环闭环评估

| 环节 | 状态 | 证据 | 缺口 |
|---|---|---|---|
| 代码交付（开发→CI→评审→合并） | 🟢 基本闭合 | main 保护、1 审批、ci-fast、dismiss stale；PR 列表正常 | “非作者/最后推送者评审”是人工策略，GitHub 不能原生禁止最后推送者审批；仅 ci-fast 为必需，重型/安全门禁是否必需待明确（Q-7） |
| 发布上线（合并→生产→验证→回滚） | 🔴 半闭合 | 发布锁、探针、RELEASES、`bin/*.prev` 回滚锚点；16:36 server 发布探针 BFF=200/nginx=200 | 16:37 web 被裸切、缺 VERSION、无日志/账本；web 不入 RELEASES；k8s 双轨未决策（Q-2 已答：www=生产，测试另立） |
| 数据备份与恢复 | 🟡 备份更密、恢复未闭合 | QNAP+TC+每日 dump；**小时级 dump 已上线（#1817，RPO≈1h）**；QNAP 快照 `a187e131`、校验通过；12-01 手动恢复一次（835 迁移/1381 表） | `archive_mode=off`（无 PITR，目标 RPO≤15min 仍需 WAL 重启窗口）；小时 dump 尚未同步 QNAP/TC、保留仅 24h；演练无定时、只验库；QNAP 同址/非不可变；无第三异地；密码保管待确认 |
| 监控告警与容量 | 🔴 未闭合 | health 定时跑、能发现 web 红项；磁盘 66G | 失败仅本机 `osascript`；`.secrets/ops-alert.env` 缺失（仅 `.example`）；无远程触达；无容量趋势告警 |
| CI 算力（runner） | 🟡 部分闭合 | 33 台 online/busy；标签 io/heavy/lane 较全；#1818 完成只读拓扑审计 | 真实 in_progress 仅 4、queued 19（排队 5.7–6.3h）；tail 仅 7 台；WS04 身份/win 系列形态不明（Q-5）；runner 与开发混用、fork PR 安全待确认 |
| 身份/密钥/网络 | 🔴 有缺口 | paulwy/topmap163 分离、SSH 通道正常 | air 持生产 DSN/JWT 与 restart 脚本；QNAP 共享账号；Mac 防火墙关闭、nginx 监听 `*:80/443`，需确认源站不被直连；仓库 public/private 旧决策悬置（Q-6） |

---

## 4. 目标角色定稿（建议，待 D-1/D-3/D-9 确认）

| 机器 | 目标定位 | 允许做 | 禁止做 |
|---|---|---|---|
| **xingzhai** | 唯一生产机 + 安装执行器（12-08 起不构建）+ 评审/轻量验证 + 备份编排 | PR 评审、静态门禁、轻量 `cargo check`/单测、测试库验证、`install-release` 安装与运维、备份恢复 | 正常出包（应急 `TOPEMS_ALLOW_LOCAL_BUILD=1`）、重编译/全量 e2e 抢资源、对生产库迁移/压测/写操作、手工切 current、在脏工作区发布 |
| **air** | 开发主力 + **出包方** + 发布发起方 | 特性开发、重型编译、`cargo build --release`/打包、提 PR、经受限通道上传并触发 xingzhai 安装 | 持生产 DSN/JWT、直接 SSH 手工改生产、绕过发布入口、用 scp/rsync 直写 releases 或 bin |
| **QNAP** | 局域网第二备份仓 | restic 目标、dump/WAL 归档（建议专用账号 + 独立共享 + 只写/不可变） | 作为唯一异地、用共享个人账号长期承载、Mac 持有可删除凭据 |
| **TC/ACASIS** | 本地外接归档 | dump 与配置包归档、离线副本 | — |
| **WS04/03/07/10** | CI/重型测试 runner（可兼开发，但需资源隔离） | 跑 job、构建、测试 | fork PR 无审批触发自托管、工作目录无限堆积、与交互式开发抢满 CPU/磁盘 |
| **GitHub 身份** | paulwy=owner/作者/推送；topmap163=air 机器账号 | 按 `topems-push-as-author` 推送；CODEOWNERS 评审 | 作者/最后推送者自审自合；admin 绕过保护（`enforce_admins=true` 已禁止） |

> 12-05 文档中“xingzhai=开发主力、air=随身开发、`enforce_admins=false`、air 连本地库”等结论已被现状取代，仅作历史依据。
> **身份口径更正（2026-12-23 owner 拍板）**：上表「topmap163=air 机器账号」按旧隔离方案记为机器身份；现行口径四账号（paulwy/topmap163/hbtykj/sqchc2）皆独立自然人，`topmap163` 即 air 机专用开发账号、背后为独立自然人，凭证分离可核验。评审口径以 `docs/developer/git-workflow.md` 身份段为准。

---

## 5. 发布与环境（P0/P1）

### 5.1 唯一发布入口与一致性校验

1. web 只允许 `scripts/release/publish-web.sh`（写 `web/VERSION`、切 `dist/current`、写日志与 RELEASES、reload、线上逐字节校验）；server 只允许 `build-release.sh` + `install-release.sh` + `restart-prod.sh`（发布锁、探针、回滚锚点）。
2. 禁止手工 `ln -sfn dist/current`。`verify-web-release.sh` 维持“指针→目录→VERSION(name/sha)→发布日志→index.html”五环校验；health 每 30 分钟检查，FAIL 即告警。
3. **server 与 web 都必须写 `releases/RELEASES.md`**（2026-12-15 晚前 web 条目为 0）。server 字段：时间、commit、包名/sha256、探针、回滚锚点；web 字段（#1820）：时间、commit、前端目录、index sha256、来源（`--via`）、线上核对结果、保留策略。web 同时写 `deploy-registry.tsv`；**不写 `ops/release-ledger.jsonl`**（二进制专用，prune 取末行判活跃版本）。
4. 发布从**干净 main 检出 + 固定 commit** 构建；优先用隔离 worktree（`~/TOPEMS-wt/release-*`），避免主工作区 37 个未提交 WIP 混入（2026-12-15 晚计数，随提交变动）；发布窗口避开生产库压测/迁移（本次 pre-push 被 `bench_wms` 行锁阻塞即为例证）。
5. 迁移仍走既有迁移链：**生产禁 `sqlx migrate run`**，先 `pg_dump`、按链执行、`validate.sh` 通过后再启动新二进制。

### 5.2 Q-8 处置：16:37 web 裸切换（建议“补登记”而非回滚）

**取证事实**

- `dist/current` 于 16:37:14 指向 `topems-web-1d09197ac-20261215-163711`；目录 16:37:11 生成，内含完整 `index.html`/`assets`/`fonts` 等，线上 `https://www.topmap.net/` 返回 200。
- 该目录**无 `VERSION`**；`logs/web-release.log` 最后一条是 14:31（`b437a6c05`，self-check OK）；`releases/RELEASES.md` 无 web 条目。
- 16:36:27 server 经 `install-release.sh` 正常安装（commit `1d09197ac`，bin sha `9354dc37…`，探针 BFF=200/nginx=200，回滚锚点 `bin/topems-server.prev`）。
- 本机与 air 的 zsh history 均无相关命令（非交互执行不写 history），**无法据此确定操作人**；如需追责可另查 macOS 统一日志/文件审计，但当前更应补流程防复发。

**处置结果（2026-12-15 17:15 已执行，用户选 A 补登记）**

- 执行：`publish-web.sh --prebuilt dist/topems-web-1d09197ac-20261215-163711/web --sha 1d09197ac36bfdae0c68ce2ded759d4b1529e983`（`--prebuilt` 跳过分支/脏工作区检查；必须显式 `--sha`，否则会误用当前 ops 分支 HEAD）。
- 结果：新 current `topems-web-1d09197ac-20261215-171547`，VERSION 四字段正确，nginx reload，线上 index 逐字节一致，脚本 self-check OK；旧裸目录与 14:31 包仍保留（keep=3，仅清理了 06:27 包）。
- 验证：`health-gate.sh` exit 0、PASS、无 FAIL/WARN；`https://www.topmap.net/` 200。
- 遗留：`publish-web.sh` 不追加 `releases/RELEASES.md`（该文件为 gitignore 的本地运行账本），web 发布的权威留痕是 `logs/web-release.log` + `VERSION`；“web 自动写 RELEASES”作为 P0-2 代码改进，不手工补造账本。
- 若需回滚：`ln -sfn topems-web-b437a6c05-20261215-143130 dist/current && nginx -s reload`（应急后仍须补一次脚本发布）。

### 5.3 air 出包、xingzhai 安装（Q-1 / D-10，通道已落地）

**角色口径（以 2026-12-08 v3 定案为准）**：air 负责 `cargo build --release` 与打包；xingzhai **只安装、不构建**（`build-release.sh` 默认 exit 3，应急需 `TOPEMS_ALLOW_LOCAL_BUILD=1`）。这与 12-02“xingzhai 出包”的旧结论相反，旧文档仅作历史。

**已落地的受限通道（2026-12-15，未做真实生产安装）**

- xingzhai 服务端：`scripts/ops/remote-release.sh`，由 `~/.ssh/authorized_keys` 的 `command=` 强制调用，白名单子命令：
  - `ping` / `status`（只读：bin sha、最新 ledger、发布锁、web 指针）；
  - `upload --name <pkg.tar.gz> [--sha256 h]`：经 stdin 落盘到 `releases/`，校验 sha256 并写 `.sha256`，不开放 scp/sftp；
  - `install --pkg <pkg.tar.gz> [--dry-run]`：复用唯一入口 `install-release.sh`（自带发布锁、sha256、探针、失败自动回滚、RELEASES/ledger）。
  - 非法子命令/路径穿越/空上传/错误 sha 一律拒绝（rc=2）；审计写 `logs/remote-release.log`。
- air 侧：专用密钥 `~/.ssh/id_ed25519_deploy_xingzhai`（无密码，注释 `air-deploy@macmini-20261215`）；`~/.ssh/config` 别名 `xingzhai-deploy`（Tailscale `100.97.132.116`，可改 LAN `192.168.110.61`）。
- air 客户端：`scripts/ops/air-release.sh`（已复制到 air `~/bin/air-release`）：
  - `air-release <pkg.tar.gz>`：上传 + 安装（安装会重启生产）；
  - `--upload-only` 只上传；`--dry-run` 只打印计划；`--status` 只读查看。
- 已实测：air→xingzhai `ping/status`、`id` 被拒、`install --dry-run`、stdin 上传+sha（自测文件已清理）。

**标准发布动作（首次真实发布需用户确认窗口）**

```bash
# air：构建并按 12-08 §5 打包（topems-server-<sha>-<ts>.tar.gz + .sha256）
~/bin/air-release releases/topems-server-<sha>-<ts>.tar.gz   # 上传+安装
# 或先只上传：~/bin/air-release <pkg> --upload-only
```

**air 出包自动化现状（2026-12-15 核查，纠正“缺打包脚本”的旧判断）**

- air 常驻 `scripts/release/fastlane-release.sh`（launchd `com.topems.release-fastlane`，300s 一轮，未暂停）：从 origin/main 建独立 worktree、`cargo build --release`、空库启动冒烟、写 `built_by=fastlane@air` 的 VERSION、sha256、scp 到 xingzhai 并调 `install-release.sh`；自带发布锁/限速/合批/黑名单/非破坏性迁移自动应用/前端构建。17:19 的 `438bd0402` 包即由它发布（构建约 408s）。
- 因此 **P0-6“补打包脚本”不成立**：出包/打包/上传/安装编排已在运行。剩余是“规范对齐”，见 P1-10。
- **运行副本漂移（代码已修，待合并同步）**：launchd 实际执行 `~/topems-release/bin/fastlane-release.sh`（`c38c9ea8dc47`），与仓库版仅差 1 行——运行副本把 `REPO` 硬编码为 `/Users/air/TOPEMS`；仓库版用 `$(cd "$SELF_DIR/../.." && pwd)`，在“复制到 `~/topems-release/bin` 运行”时会错误解析到 home。**已由 #1819 改为 `TOPEMS_REPO` > 上两级存在 `.git` 则自动探测 > `$HOME/TOPEMS`，仓库内与部署副本两种布局均验证通过**；合并后需按 release-fastlane 文档同步不可变运行副本（`chflags uchg`），并让部署副本由仓库生成（P1-10）。
- **与受限通道的关系**：fastlane 现用全权限 `topems-prod` SSH 做读账本、迁移、web 切换、deploy-record、清理等；P0-4 的 forced-command 通道目前只覆盖 server 的 `upload/install`。要把自动化也收进受限通道，需按“server 安装 / 迁移 / web 发布 / 记录”拆分授权，而不是给一个万能 shell（P1-10）。
- **前端风险（代码已修，待合并同步）**：fastlane 第 10 步原在生产端裸 `tar xzf + ln -sfn current` 并以 `curl https://localhost/` 判活，绕过 `publish-web.sh`（无锁/VERSION/日志/逐字节校验/自动回滚），与 16:37 事故同型。**已由 #1820 改为：air 构建打包后上传，生产端解到 `/tmp` 暂存并调用 `publish-web.sh --prebuilt --sha <full> --keep 3`，成功后 readlink 取真实目录名写 `last_web_sha` 与 deploy-record；失败自动回滚并保留现场告警**。已核实生产 `publish-web.sh` 17:15 成功、外网 200 且 index 一致、air→prod 以 xingzhai 登录可 reload nginx。合并同步后在发布窗口观察下一次前端发布；`TOPEMS_FASTLANE_WEB=0` 可紧急关闭前端自动发布。
- **P0-3 已执行（2026-12-15，可逆）**：air `.env.production`（生产 DSN/JWT）与 `.env.production.bak-2026-11-24` 已封存到 `~/.topems-secrets/air-prod-env-20261215/`（目录 700、文件 600）；仓库内仅剩非密模板 `config/env/.env.production.template`，开发用 `.env` 未动，fastlane 不读 `.env.production`。在仓库与常见 config 备份目录未发现额外明文副本（find 深度有限，建议后续全量扫一次）。**JWT/DB 密码轮换需在发布窗口协调（轮换会使现有会话/连接失效），本次未做。**
- 可选加固：authorized_keys 增加 `from="100.77.157.1"` 源限制、部署密钥加 passphrase + ssh-agent、定期轮换；未来若要 CI 出包，正解是 macOS arm64 runner（现有 WS 为 Linux/Windows）。

### 5.4 生产 / 测试环境分离（Q-2 / D-9，建议）

用户诉求“别的机器能访问生产版本，同时可以测试、改代码”，标准做法是三套环境：

| 环境 | 入口 | 数据 | 部署 | 用途 |
|---|---|---|---|---|
| **prod** | `www/app.topmap.net`（CF Tunnel） | `topems_prod` | 仅 main/tag，经 §5.1 流程 | 真实用户与其他机器访问 |
| **staging/test** | 建议 Tailscale/LAN：`http://xingzhai:8090` 或 `test.topmap.net`（CF Access 限制） | 独立库 `topems_staging`、独立 Redis db、独立 web current | main 合并后自动/手动部署，可随时重置 | 其他机器联调、测试、改代码验证 |
| **dev** | air/本地 | 本地/测试库 | 开发者自行启动 | 日常开发 |

落地要点（P1）：

1. 建 `topems_staging`（从 prod 脱敏/子集导出，禁止直接连 prod）；
2. 新增 staging launchd（独立端口 8090、独立 `.env.staging`、独立 `dist/current-staging`）与 nginx server 块；
3. 部署脚本支持 `--env staging`，health 区分 prod/staging；
4. staging 不暴露公网（优先 Tailscale/LAN；若用域名则加 Cloudflare Access）；
5. 这样“访问生产”走 www，“测试改代码”走 staging/air，避免在生产上直接试错。

### 5.5 k8s 双轨（Q-2 衍生 / D-7）

现状 `deploy-k8s.yml` 仅 tag/手动且最近 skipped、本机无 kubeconfig。建议：**当前阶段明确本机发布为唯一生产路径**；k8s workflow 要么补齐集群/镜像/流水线作为正式预发或生产，要么标注实验/停用，避免“以为在 k8s 发布、实际在 Mac 发布”。

---

## 6. 数据安全、RPO/RTO 与恢复（Q-3 / D-4，建议）

**建议目标：RPO ≤ 15 分钟，RTO ≤ 2 小时；月度恢复演练、季度整机重建演练。**

- **过渡（已落地，#1817）**：`backup-hourly.sh` 每小时 :17 执行（launchd `com.topems.backup-hourly`，RunAtLoad=false），peer socket、custom 格式、`.partial`+`pg_restore --list` 校验、1MiB 下限、单实例锁、独立 `~/topems/backups-hourly/`、保留 24 份、磁盘 <5G 跳过；首份 145M/13s。**待办**：小时 dump 同步到 QNAP/TC、保留策略从 24h 延长到 7 天/4 周（需评估磁盘）。
- **目标（需 PG 重启窗口）**：开启 WAL 归档（当前 `archive_mode=off`、`wal_level=replica` 已满足后者）：
  - `archive_command` 先归档到本地 `backups/wal/`（`test ! -f ... && cp`，快速失败、不阻塞），再由独立 launchd 增量复制到 QNAP；
  - 每日基础 dump + WAL 实现 PITR；归档失败/磁盘不足必须告警（PG 归档堆积会阻塞写入）；
  - 变更走维护窗口、先备份、改后验证 `pg_switch_wal()` 与归档目录增长。
- **QNAP 加固**：专用备份账号 + 独立 `TOPEMS-BACKUP` 共享 + 收紧 ACL；评估不可变/只写（QNAP 快照/Write-Once），备份凭据与生产凭据分离。
- **第三副本**：QNAP 与 TC 都在同一地点，需增加异地/离线副本（加密云对象存储或定期离线盘），满足 3-2-1。
- **凭据保管**：restic/QNAP 密码入密码管理器；air 上的 `~/.topems-secrets/restic-pass` 在 air 备份仓已删后评估移除或仅保留只读副本。
- **恢复演练**：`restore-drill.sh` 定时化（月度），除恢复库外增加应用启动、登录、核心接口、文件恢复；结果入 `ops/logs/` 并在 health 显示“最近演练时间”。
- **整机重建**：基于 `backup-config.sh` 打包的 plist/nginx/密钥/账本/环境信息，补“新机→恢复 PG/文件→恢复 launchd→切流”runbook，并做一次真实演练。

---

## 7. 监控告警与容量（P1）

1. 远程告警：配置 `.secrets/ops-alert.env`（当前缺失，仅有 `.example`），health FAIL、备份失败、磁盘/内存/load、WAL 归档失败推送到 Bark/飞书/Server 酱（渠道 Q-9）。
2. 分级：FAIL 立即推；WARN 每日汇总；避免噪声。
3. 容量：Mac 数据卷约 66G，dump/worktree/cargo/历史二进制会反复占用；`disk-guard.sh` 阈值与远程告警联动；air 纳入巡检。
4. 文案校准：`backup-state.json` 的 “dump 12h” 与实际每日 dump（阈值约 24h）表述不一致，核对后改准确。

---

## 8. Runner 集群治理（P1/P2）

1. WS03/僵死注册：2026-12-15 晚审计时 33 台均 online（早期 WS03 offline 已恢复）；若再出现 offline+busy，按 #1818 报告在对应 Windows 机重启 runner 或注销注册，核对标签/版本。
2. 确认 WS04：GitHub 仅有 `topems-win-04`，确认是否即用户所说“WS04 负责光纤组网”的机器，以及 win-01..11 是裸机还是 VM（Q-5）。
3. busy 对账（#1818）：33 台 online/busy 但 in_progress 仅 4、queued 19（Rust Tests 排队 5.7–6.3h）；按报告在 Windows 侧只读核对、重启释放、cancel 重跑，固化清理 SOP 与超时；`tail` 标签仅 7 台（win-01/02/03/10/11、ws10-01/02），评估是否扩到 WS10/WS03。
4. 资源隔离：runner 与开发混用，设 CPU/内存/磁盘/并发上限、工作目录定期回收（复用 `worktree-reaper.sh`）；重型任务走 heavy/io/tail 标签。
5. 安全：确认 fork PR 无审批不触发自托管 runner；runner 不存生产密钥，作业用短期 token。
6. 光纤网络：记录 WS04/03/07/10 拓扑、带宽、交换机/光模块单点。

---

## 9. 身份、密钥与网络安全（P0/P1）

1. **air 密钥收敛（P0）**：移除或替换 `.env.production`（生产 DSN/JWT）；开发连库走本地/测试库或只读、短时效账号；`restart-prod.sh` 等生产脚本不应留在开发机，或加“仅 xingzhai 可执行”的主机断言。air 发布改用 §5.3 的受限部署密钥（与 DB 凭据分离）。
2. **源站隐藏（P1）**：确认路由器无 80/443 转发；开启 macOS 防火墙；nginx 仅监听回环或用防火墙限制为 Cloudflare 回源段；核对真实源站 IP 未泄露。
3. **评审回避（P1）**：CODEOWNERS 双 owner 已在；确认分支保护开启“Require review from Code Owners”。GitHub 无法原生禁止“最后推送者审批”，用流程 + CODEOWNERS + `dismiss_stale_reviews` 固化；paulwy 不自审自合，合并需用户明确指示。
4. **必需门禁（P1）**：评估把 db-tests、gitleaks、migration 校验等设为 main 必需上下文（`enforce_admins=true` 下 admin 也不能绕过）。
5. **仓库可见性（Q-6）**：`paulwy/TOPEMS` 仍 public（12-05 记录“暂缓转 private”），结合自托管 runner 与生产代码暴露面一并决策。

---

## 10. 路线图与验收

> 状态：🟢 已落地 / 🟡 进行中 / 🔴 未开始 / ⚪ 待决策。每项都要有可复跑的验收命令或证据链接。

| ID | 优先级 | 事项 | 状态 | 验收标准 | 证据/备注 |
|---|---|---|---|---|---|
| P0-1 | P0 | 正规化 16:37 web 裸切换（`--prebuilt` 补 VERSION/日志） | 🟢 | health exit 0 PASS；current/VERSION/日志一致；首页 200 | 2026-12-15 17:15 完成，见 §5.2；RELEASES 自动追加转 P0-2 |
| P0-2 | P0 | 发布唯一入口 + web 入账本 + 三一致校验 | 🟡 | 手工切 current 被 verify-web/health 拦截（已具备）；web 写 RELEASES.md+deploy-registry 代码已随 #1820 准备，合并并同步生产后生效 | publish-web/verify-web/install-release；#1820（不写二进制专用 release-ledger.jsonl） |
| P0-3 | P0 | air 移除生产 DSN/JWT 与生产重启能力 | 🟢 | `.env.production*` 已封存（700/600），仓库仅剩模板；开发 `.env` 与 fastlane 不受影响 | 2026-12-15 完成封存；JWT/DB 密码轮换留发布窗口；主机断言 `assert-prod-dsn.sh` 已在 crontab 每 10 分钟跑 |
| P0-4 | P0 | air→xingzhai 受限发布通道（forced-command 密钥 + remote-release.sh + air-release 客户端） | 🟢 | ping/status/拒绝非法命令/上传 sha/dry-run 实测通过；真实安装复用 install-release | 2026-12-15 落地，见 §5.3；首次真实发布待确认窗口 |
| P0-6 | P0 | air 出包/打包自动化 | 🟢 | fastlane 常驻自动构建/冒烟/打包/上传/安装，包内 `built_by=fastlane@air`、sha256、账本齐全 | 2026-12-15 核查确认，见 §5.3；规范对齐转 P1-10 |
| P0-5 | P0 | 源站不被直连 + 开启防火墙 | 🔴 | 外网直连真实 IP:80/443 失败；仅 CF 回源可达 | 路由器 + macOS 防火墙 |
| P1-1 | P1 | 远程告警（health/备份/容量/WAL） | 🔴 | 测试失败能在手机收到；`ops-alert.env` 600 不入库 | 渠道 Q-9 |
| P1-2 | P1 | RPO 提频：dump 1h 过渡 + WAL 归档/PITR | 🟡 | 小时 dump 已上线并首跑成功；WAL 归档与恢复实测通过 | 小时级见 #1817（:17、留 24 份、独立目录）；每日 03:00 dump（144MB，本地+ACASIS+restic）保留；`archive_mode=off`、`wal_level=replica`，开 WAL/PITR 需 PG 重启窗口；小时 dump 同步 QNAP/TC 与延长保留待办 |
| P1-3 | P1 | QNAP 专用账号/独立共享/不可变 + 第三异地 | 🔴 | 专用账号仅能写备份；异地副本可恢复；勒索模拟不影响备份 | Q-4 |
| P1-4 | P1 | 恢复演练定时化 + 应用级恢复 | 🔴 | 月度自动演练成功（库+登录+接口+文件）；报告入档 | 现有 restore-drill.sh 仅手动 |
| P1-5 | P1 | 整机重建 runbook + 一次演练 | 🔴 | 新机按文档在 RTO 内恢复并切流 | backup-config.sh 已打包配置 |
| P1-6 | P1 | runner 清理与对账（WS03/WS04/busy） | 🟡 | 无离线僵死；busy 与 job 一致；WS04 身份与拓扑文档化 | 只读审计已完成（#1818，`docs/audit/2026-12/runner-topology-2026-12-15.md`）；Windows 侧重启/取消重跑与 Q-5 现场确认待执行 |
| P1-7 | P1 | runner/开发资源隔离与 fork 安全 | 🔴 | 并发/磁盘上限生效；fork PR 不触发自托管；工作目录自动回收 | 复用 worktree-reaper.sh |
| P1-8 | P1 | 生产/测试环境分离（staging：端口/库/Redis/域名） | ⚪ | 其他机器经 Tailscale/LAN 访问 staging；与 prod 数据隔离；可一键重置 | Q-2 已答，待确认域名/访问方式 |
| P1-9 | P1 | k8s 双轨去留 | ⚪ | Q-2 衍生决策；正式运行或停用标注 | 当前无 kubeconfig、最近 skipped |
| P1-10 | P1 | fastlane 规范对齐：运行副本漂移、受限通道拆分、web 走 publish-web、迁移自动应用策略 | 🟡 | 部署副本由仓库生成且 sha 一致；server/web/迁移/记录各走最小授权；web 切换有 VERSION/账本；迁移策略经 Q-11 确认 | REPO 解析 #1819、web 走 publish-web #1820 已开 PR（待评审/合并/同步不可变副本）；剩余：迁移/web/记录/清理按最小授权拆分 forced-command（需窗口+密钥轮换）、非破坏性迁移自动应用策略（Q-11）；活跃发布链路，不直接改运行副本 |
| P2-1 | P2 | 关键门禁设为 main 必需 | ⚪ | db-tests/gitleaks/migration 等必需且 CI 全绿 | 评估历史红灯与迁移窗口 |
| P2-2 | P2 | 仓库 public/private 决策 | ⚪ | Q-6 拍板并执行 | 12-05 暂缓项 |
| P2-3 | P2 | 备份状态文案/阈值校准 | 🔴 | “dump 12h”等文案与实际阈值一致 | ops/backup-state.json |
| P2-4 | P2 | 评审回避与 CODEOWNERS 固化 | 🟡 | 保护含 code-owner review；文档写明非作者/最后推送者评审 | 确认 code-owner 强制是否开启 |
| P2-5 | P2 | 清理本机 37 个未提交 WIP 与 #1815 收尾 | 🟡 | WIP 分类提交/暂存/丢弃；#1815 经非作者评审后合并 | #1815 已 rebase 到 main（`fb8d839d24`，无冲突，脚本语法通过）并重跑 CI；主工作区仍在该分支且有 37 个未提交 WIP，rebase 在独立 detached worktree 完成、未动工作区；db-tests 红为 runner 容器初始化失败 |
| P2-6 | P2 | 更正 deploy-prod.sh 过时的“air 出包”注释 | 🔴 | 注释指向现行 xingzhai 构建/安装与本文档 | 低风险文档修正 |

---

## 11. 决策日志与待拍板问题

### 11.1 已答复问题（v0.2）

- **Q-1 air 的“部署”**：用户本意是“air 发布到 xingzhai”。结论：**按 12-08 v3，air 出包、xingzhai 安装；P0-4 受限通道已落地；air 出包由常驻 fastlane 承担（P0-6 已具备），剩余为 P1-10 规范对齐**（D-10）。
- **Q-2 www 用途**：供其他机器访问生产版本，同时要能测试/改代码。结论：**生产与 staging 分离**（D-9）；www 只跑 prod，测试走独立 staging。
- **Q-3 RPO/RTO**：建议 **RPO≤15min、RTO≤2h**，dump 提频作为无重启过渡（D-4，待确认）。
- **Q-8 16:37 来源**：已查明非脚本发布、为裸拷贝/软链；操作人无法从历史确定；建议补登记（§5.2）。

### 11.2 待决策（需要用户拍板）

- **Q-4 QNAP 加固方式**：是否建专用账号 + 独立 `TOPEMS-BACKUP` 共享 + 不可变/只写；是否增加第三异地副本（云/离线盘）。
- **Q-5 WS04 与拓扑**：`topems-win-04` 是否即 WS04；光纤组网、WS03 重启/责任人、runner 与开发是否同机。
- **Q-6 仓库是否转 private**：自托管 runner、生产代码与密钥暴露面相关。
- **Q-7 哪些 CI 门禁是合并必需**：仅 `ci-fast` 还是加入 db-tests/gitleaks/migration 等；注意 `enforce_admins=true`。
- **Q-9 远程告警渠道**：Bark / 飞书机器人 / Server 酱 / 邮件；告警接收人。
- **Q-10 staging 访问方式**：Tailscale/LAN 直连端口，还是 `test.topmap.net` + Cloudflare Access；是否需要从 prod 脱敏导数据。
- **Q-11 发布触发细节**：air 发起用 forced-command SSH 密钥（推荐）还是 GitHub Actions 手动触发；发布是否需要双人确认。**2026-12-15 晚补充**：fastlane 现会自动应用“非破坏性迁移”，是否保留自动应用、还是改为双人确认/迁移窗口，需拍板；web 发布已在 #1820 对齐 `publish-web.sh`。

### 11.3 建议决策（确认后转正式 D-x）

- **D-1**：xingzhai 定位“单机生产 + 冷备/可重建”，当前不做 HA；RTO/RPO 按 D-4。
- **D-2**：发布唯一入口，server/web 全量入账本，禁止手工切 current，health 红项阻断发布。
- **D-3**：air 为开发主力，不持生产密钥、不直接改生产；发布经 D-10 受控通道。
- **D-4**：RPO≤15min（WAL+每日基础 dump）、RTO≤2h；月度恢复演练、季度整机演练。
- **D-5**：备份 3-2-1：本地 dump + TC 归档 + QNAP（加固）+ 第三异地。
- **D-6**：WS 集群以 CI 为主、开发为辅并做资源隔离；runner 注册/标签/卡死 SOP 化。
- **D-7**：k8s 在 Q-2 衍生决策前不投入新建设；若选本机路径则停用/标注 `deploy-k8s.yml` 为实验。
- **D-8**：paulwy 为作者/推送/owner，topmap163 为 air 机器账号；评审回避靠 CODEOWNERS + 流程 + dismiss-stale（GitHub 无“最后推送者不可审批”原生能力）。
- **D-9**：prod/staging/dev 三环境分离；staging 独立库/端口/Redis/域名，默认不暴露公网。
- **D-10**：air 出包、xingzhai 安装（沿用 12-08 v3 定案，取代 12-02“xingzhai 出包”）；air 经 fastlane 自动出包、经 P0-4 受限通道/唯一 install 入口安装，不持生产 DSN（P0-3 已封存）；fastlane 与受限通道/web 入口的对齐见 P1-10。

---

## 12. 变更记录（续）

- 2026-12-15 v0.1：首版。证据来自 `gh api`、`launchctl`、`nginx -T`、cloudflared 配置、`ops/backup-state.json`、health 日志、RELEASES、旧文档。
- 2026-12-15 v0.2：补充 `release-pipeline.md` 废弃声明、`deploy-prod.sh` 旧注释、16:37 取证（dist 时间戳/web-release.log/release-ledger/history）、Q-1/Q-2/Q-3/Q-8 结论、D-9/D-10 与 P0/P1 路线项。
- 2026-12-15 v0.5：核查 air fastlane 常驻发布（纠正 P0-6）、执行 P0-3 凭据封存、记录运行副本漂移与 web 裸切换风险（P1-10）、备份/RPO 现状（每日 dump、archive off）。
- 2026-12-15 v0.6：小时级 dump 上线（#1817）；runner 只读审计（#1818）；fastlane REPO 解析（#1819）与 web 走 publish-web（#1820）；#1815 rebase 到 main 并重跑 CI；判定 db-tests/OpenAPI 红为基础设施抖动。待办：WAL 窗口、Q-4/5/6/7/9/10/11、fastlane 通道拆分与迁移策略、小时 dump 异地同步与保留延长。
- 2026-12-15 v0.7：P0-2 web 入账本随 #1820 实现（RELEASES.md web 段 + deploy-registry.tsv，`--via` 来源；不污染 release-ledger.jsonl）；P0-2 由 🔴 转 🟡（待合并与生产同步）。
- 2026-12-19 v0.8：新增 §13 构建身份闭环。此前 `/api/info` 只报服务名 + API 版本，账本 `commit` 来自包内 `VERSION`（air 认为它打了什么），从未与进程实际在跑的东西对账——「新版有没有上线」只能靠业务数字反推（当天复验财务看板 12 个 0 时正是这种处境）。

---

## 13. 构建身份闭环（2026-12-19 追加）

### 13.1 问题

发布链路的每一环都只记录「意图」，没有一处记录「事实」：

| 环节 | 记录了什么 | 缺失 |
|------|-----------|------|
| `fastlane-release.sh` | `VERSION: commit=$MAIN_SHA` | 是 air 打了什么，不是编译产物认不认这个提交 |
| `remote-release.sh upload/install` | 包名、sha256 | 二进制内容可校验，**内容对应哪个提交**不可知 |
| `ops/release-ledger.jsonl` | `commit`（抄自 VERSION）、`bin_sha256` | 运行中的进程没被问过 |
| `/api/info` | `service_name`、`versions` | 无提交号、无构建时间 |

后果：判断「新版上线了吗」只能看业务数字变没变。财务看板全 0 时，无法区分「修复没上」与「修复上了但没修对」。

### 13.2 处置（一个 PR 内的五处改动）

1. `lib/shared-core/build.rs`（新增）：编译期注入构建身份，取值顺序 环境变量（`TOPEMS_BUILD_SHA`/`GIT_SHA`/`GITHUB_SHA`）→ `git rev-parse HEAD`；两者都没有时**不写假值**，全部置空并打 `cargo:warning`，`BuildInfo::current()` 返回 `None`。
2. `lib/shared-core/src/api_version.rs`：`/api/info` body 增 `build{sha,short_sha,ref,built_at,dirty,version,profile,target}`，同时打 `X-Topems-Build: <short_sha>` 响应头（curl -D- 即可取，不必解 JSON）。
3. `install-release.sh` 新增第 6 步「构建号自证」：进程自报的 `build.sha` 前 9 位必须等于包内 `VERSION:commit`，不等或取不到即 `fail()` 走回滚；`RELEASES.md` 与账本追加 `reported_sha` / `verified` 两列。
4. `fastlane-release.sh` 在 cargo build 前注入 `TOPEMS_BUILD_SHA="$MAIN_SHA" TOPEMS_BUILD_REF=main`（在 `git worktree --detach` 出来的树里，HEAD 是 detached，`ref` 只能显式给）。
5. `deploy/docker/Dockerfile.server` / `Dockerfile.service` 增 `ARG GIT_SHA`，`docker-build.yml` 传 `github.sha`：镜像里没有 `.git`，不传就编不出身份。

门禁 `scripts/ci/check-build-identity.mjs`（pre-commit `build-identity`，含 `--selftest` 4 条反证）静态校验这条链两端：build.rs 的 `cargo:rustc-env` 必须覆盖 `api_version.rs` 的全部 `env!()` 读取点、不许出现 `unknown` 占位、所有编 Rust 的 Dockerfile 有 `ARG GIT_SHA`、CI 传 `GIT_SHA`、fastlane 注入、installer 真的读并对账。链路断了不会让编译失败，只会让生产静默不报身份——那与「老二进制」在外观上完全一样，所以必须靠门禁钉住。

### 13.3 运维口径（本机只读，不需要 SSH）

```bash
# 生产在跑哪个提交（外部公网路径，Cloudflare 之后）
curl -s https://www.topmap.net/api/info | jq '.build'
curl -sD- -o /dev/null https://www.topmap.net/api/info | grep -i x-topems-build

# xingzhai 侧同一判据（经既有受限通道，只读子命令）
scripts/ops/remote-release.sh status   # 含 runtime_build 一行
```

三种返回必须分清，不许互相冒充：

| `/api/info` 的 `build` | 含义 | 处置 |
|------------------------|------|------|
| 有 `sha` 且与账本一致 | 生产跑的就是账本说的那个提交 | — |
| 有 `sha` 但与账本不一致 | 被另一路发布覆盖，或有手工替换 | 查 `RELEASES.md`/账本时间线，按未留痕替换处理 |
| 无 `build` 字段 | 二进制太老（本机制之前构建）或构建时没注入 | 看 `runtime_build` 是 `<absent>` 还是 `<unreachable>`；前者限制只能是旧包，后者是真故障 |

兼容性：回滚到「带身份之前」的旧包时，自证必然拿不到 `build.sha`，此时用 `TOPEMS_ALLOW_NO_BUILD_IDENTITY=1` 显式放行，账本记 `verified=absent-allowed`——留痕而不是静默，仍然可以事后追。

### 13.4 边界（明确不做）

- 不做远程探测轮询服务：本机仍保持零 SSH 到 xingzhai/air，判据走公网 `/api/info` 与 air 侧既有发布通道。
- 不改 `SOURCE_DATE_EPOCH` 体系：`built_at` 默认为实际构建时间，可复现构建不在本轮范围。
- 不把 `ref` 脱敏：生产应来自 tag 或 `main`，原样展示更利于排障。

---

## 附录 A：可复跑核查命令（只读）

```bash
cd /Users/xingzhai/TOPEMS

# 生产入口与服务
nginx -T 2>/dev/null | grep -E 'server_name|proxy_pass|root |listen '
ps -o command= -p "$(pgrep -f 'nginx: master' | head -1)"
ps -o command= -p "$(pgrep -f 'cloudflared tunnel' | head -1)"
launchctl list | grep -i topems

# 备份与健康
cat ops/backup-state.json
tail -40 ops/logs/health-$(date +%Y%m%d).log
mount | grep -i qnap

# 发布账本与当前 web
readlink dist/current
ls -la dist/current/web/VERSION 2>&1
grep -c topems-web releases/RELEASES.md
tail -20 logs/web-release.log
tail -5 ops/release-ledger.jsonl

# GitHub 保护 / runner / PR
gh api repos/paulwy/TOPEMS/branches/main/protection \
  --jq '{enforce:.enforce_admins.enabled, reviews:.required_pull_request_reviews.required_approving_review_count, ctx:.required_status_checks.contexts}'
gh api 'repos/paulwy/TOPEMS/actions/runners?per_page=100' \
  --jq '.runners[]|[.name,.status,(.busy|tostring)]|@tsv'
gh pr list --repo paulwy/TOPEMS --state open --limit 10

# air
ssh air 'hostname; df -h /System/Volumes/Data; launchctl list | grep -iE "nginx|cloudflared|topems.server"; cd ~/TOPEMS && git branch --show-current'
```

## 附录 B：关联文档

- `docs/deploy/release-pipeline.md`（**12-02 起废弃**：air 出包→xingzhai 安装；含前端发布与手工切换事故判据）
- `docs/deploy/release-role-split-2026-12-02.md`（现行角色契约与脚本）
- `docs/ops/dual-host-collaboration-plan-2026-12-05.md`（双机身份/备份/磁盘；部分结论已被取代）
- `docs/ops/role-split-remediation-2026-12-04.md`（发布留痕、health 门禁、飞书告警缺口的历史处置）
- `docs/ops/backup-reliability-2026-12-01.md`（备份架构与 §9 QNAP 接入、air 回收）
- `docs/ops/ws04-ws09-ws10-cluster-plan-2026-12-11.md`、`docs/ops/ci-runner-optimization-2026-12-11.md`
- `docs/deploy/macos-production-ops.md`（生产部署与换机流程，部分为历史决策材料）
