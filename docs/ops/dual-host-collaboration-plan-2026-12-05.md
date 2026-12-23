# 双机协作（xingzhai / air）核查、调整与优化方案

> 首轮核查：2026-12-05 10:00
> 第一轮执行（身份/权限/磁盘）：2026-12-05 10:20–11:00
> 第二轮执行（服务/守卫/备份/收敛）：2026-12-05 11:00–11:45
> 原则：结论均来自实测；已执行动作留痕；未完成项写明原因。

---

## 一、设计定稿：账号 = 机器身份

> **口径更正（2026-12-23 owner 拍板）**：本节「同一人用两个 GitHub 账号 / machine user / 一人一免费账号政策」为 2026-12-05 旧判断，已作废。现行口径：`paulwy` / `topmap163` / `hbtykj` / `sqchc2` 四者皆独立自然人，互不为同人；`topmap163` 是 air 机专用开发账号、背后为独立自然人。本节作为当时隔离方案与身份归位的历史留痕，评审/别名口径以 `docs/developer/git-workflow.md` 身份段为准。

同一人用两个 GitHub 账号，不是"两个身份"，而是"两台机器的身份"，换来跨机互审与权限闸门。

| 维度 | xingzhai（Mac mini） | air（MacBook Air） |
|---|---|---|
| 定位 | 生产 + 部署 + 出包 + 开发主力 + 审核 | 随身开发 + 提交 PR |
| GitHub 账号 | **paulwy**（owner / admin） | **topmap163**（collaborator / write，机器账号） |
| 提交身份 | `paulwy <wy_hb@126.com>` | `topmap163 <topmap163@users.noreply.github.com>` |
| 推送通道 | HTTPS + gh token（`http.version=HTTP/1.1`） | SSH（topmap163 key） |
| main 直推 | 允许（admin 紧急通道） | 禁止（保护拦截） |
| 第三协作者 | hbtykj（write） | 同左 |

**互审机制**：CODEOWNERS 保持 `@paulwy @topmap163` 双 owner。GitHub"作者不能自批"的规则使 mini 提的 PR 只能由 air 批、反之亦然——这是双账号的真正收益，不是共享所有权。曾尝试改为单 owner，因会造成自提 PR 死锁而回滚。

**单写者流程**（CODEOWNERS 管不了，靠约定）：财务三条链路（收款/应收/预收/核销）同一时刻只有 mini 写；air 只读只 review。

**合规**：topmap163 应定位为 air 的 machine user；若作为第二个个人账号使用会与 GitHub"一人一免费账号"政策冲突。

---

## 二、已执行的调整

### 1. 身份与权限

- 本机 git 身份：`topmap163/topmap@163.com` → **`paulwy/wy_hb@126.com`**（repo + global）。
- air git 身份：`paulwy/wy_hb@126.com` → **`topmap163/topmap163@users.noreply.github.com`**（修复"用 topmap163 key 却填 paulwy"的错配）。
- 本机推送：HTTPS + `gh auth git-credential`（active=paulwy）+ `http.version=HTTP/1.1`（规避弱网 SSL 超时）；实测已以 paulwy 身份推送 main。
- SSH 备用：`github-paulwy`（SSH 443 + 本机专用 key，未注册）、`github-topmap163`（SSH 443）。
- main 保护：PR 必需、1 审批、CODEOWNERS 审批必需、禁 force push、禁删分支、要求对话解决；`enforce_admins=false`。

### 2. 服务与数据库契约

- air 已停止 `topems-unified-core`、`topems-scm`、`topems-pl`（8000/8040/8096 端口释放），删除 `~/topems-t90`（27 GB）。
- air 迁移守卫：`.git/hooks/pre-commit` 拒绝新增 `database/migrations/*` 与 `migration_manifest.yaml`，实测拦截生效。**（2026-12-05 18:00 复核：该钩子已被标准 lefthook wrapper 覆盖，守卫不再存在，见 §三.2）**
- air 库指向：`DATABASE_URL` 均为 `127.0.0.1:5432` 本地库，不连生产；`topems_prod` 仅在本机。

### 3. 构建门禁

- `scripts/release/build-release.sh` 磁盘水位 `MIN_FREE_GB`：20 → **40**。
- 保留既有机制：串行锁（mkdir 锁）、`-j 6`、共用 `CARGO_TARGET_DIR`、工具链断言。

### 4. 磁盘与归档

| | 调整前 | 调整后 |
|---|---|---|
| xingzhai | 21 GiB 可用（90%） | **90 GiB 可用（55%）** |
| air | 59 GiB 可用（87%） | **180 GiB 可用（59%）** |

- 本机：删除 10 个历史工作树（先推 `backup/wip-*-20261205` 或导出 patch），删 `target-web-smoke`；删除 20 个已合并本地分支；`backups/` 收敛至 2 份。
- air：删 `tp-hook/target`(80G)、`target-web-smoke`(25G)、`topems-t90`(27G)；删 `tp-t147/t148`（t149 有改动保留）。
- stash：66 个导出为 patch 并打包 `stash-archive-20261205.tgz`（7.5 MB）归档到 ACASIS，保留最近 3 个（b3 活跃线），清空其余 63 个。

### 5. 异地备份（TC 上外接 ACASIS）

- 目标：`~/mnt/ACASIS/topems-archive`（SMB，TC 主机 192.168.110.200，465 GiB，164 GiB 可用）。
- 脚本：`scripts/ops/backup-to-acasis.sh` —— 自愈挂载、`.part`+mv、sha256 双向校验、保留 30 天、`--check/--verify`。
- 定时：`com.topems.backup-acasis`，每日 03:10（本地 03:00 dump 之后）。
- 首次归档已完成：`topems_prod-20261205-030004.dump`（101 MB），sha256 通过。

**卷健康加固（2026-12-05 实测后）**：
- TC 的 SMB 会话会内核态挂起：`ls/shasum/df/cp` 无限阻塞、`kill -9` 无效、`ping` 却正常、`diskutil unmount force` 亦卡死。归档脚本改为三层探测（445 端口 → 挂载条目 → 限时列举）+ 全部卷操作限时 + 超时后不 `wait`，挂死卷上 1s 内 `exit 3` 快速失败，本地 dump 保留。
- TC 重启后旧挂载点会变成"僵尸挂载"（`ls` 报 `Permission denied`，`umount -f` 无法清除，仅重启 mac 可清）。`tc-mount.sh` 检测到"已挂载但不可用"时自动改挂 `<share>.fallback`，并把实际路径写入 `ops/acasis.mount`；归档脚本读该文件定位。实测 fallback 上 `--check` 通过（164 GB 可用），归档 SKIP（与既有副本 sha256 一致，数据完好）。

**最终方案：系统域 LaunchDaemon + 任务自建 SMB 会话**（2026-12-05 实测定型）：
- 根因：macOS 的 smbfs 挂载**只对建立该会话的进程域可见**。用户域 launchd 进程访问报 `Operation not permitted`/`Permission denied`；给 `/bin/bash` 加完全磁盘访问后仅 `stat` 可用，读内容/写/列目录仍 `EACCES`；**root 访问同一挂载点同样 `Permission denied`**；且同一共享全机只允许一个 SMB 会话，`mount_smbfs` 重复挂载返回 `File exists`。
- 结论：复用挂载点这条路不成立，必须由执行进程**自己建立会话**，而这需要系统域（root daemon）。
- 落地方案：
  1. `/Library/LaunchDaemons/com.topems.backup-acasis.plist`（模板 `scripts/ops/com.topems.backup-acasis.daemon.plist`，权限必须 644 root:wheel，否则 bootstrap 报 `5: Input/output error`）每日 03:10 以 root 执行归档脚本。
  2. 脚本先 `umount -f` 清理用户会话残留挂载（`~/mnt/ACASIS`、`~/.fallback`），再以 `.secrets/tc.env` 凭证 `mount_smbfs` 到 `~/mnt/acasis-root` 自建会话，归档后 `chown` 回 `xingzhai`。
  3. 用户域 `com.topems.backup-acasis` 的 LaunchAgent 已删除；`tc-mount.sh` 的 `SHARES` 改为仅 `TC`，不再抢 ACASIS 会话。
- 实测结果（13:17）：`清理残留挂载` → `已自建 SMB 会话 ~/mnt/acasis-root` → `已存在且校验一致，跳过 topems_prod-20261205-030004.dump` → `完成 archives=1 size=108M`，exit 0。
- 已知副作用：`~/mnt/acasis-root` 属 root 会话，普通用户 `ls` 报 `Permission denied`（不影响备份，检查时用 `sudo ls`）。

---

## 三、剩余待办（2026-12-05 18:00 复核）

已完成、不再列为待办：备份定时授权（系统域 daemon 13:17 实测 `exit 0`，`完成 archives=1 size=108M`）；巡检修复（`com.topems.patrol-migration-drift`、`com.topems.health` 等用户域作业当前全部 `exit=0`）。

1. **停双写合入**：air `ci/green-main-20261203` 已推进到 `e0b871060`（含 `1a32cb89d8` 停双写与 `1557d2f51` 值集登记），均未进 main。本机已对 `1a32cb89d8` 跑过 `cargo check -p topems-erp -p topems-scm -p topems-crm -p topems-finance`：0 error，5m45s；`e0b871060` 另有 17 文件改动，合入前需在同一工作树再验一次，然后走 PR（作者 topmap163、mini 审批）合并。
2. **air 钩子回归**：air `.git/hooks/pre-commit` 现为 74 行标准 lefthook wrapper（结尾 `call_lefthook run "pre-commit"`），全文已无 `migration` 守卫逻辑，与"守卫 + lefthook 合成版"的约定不符，需在 air 上补回守卫（拒绝新增 `database/migrations/**` 与 `migration_manifest.yaml`），否则 local 层漏拦，只能靠 CI。
3. **air 剩余工作树**：`~/tp-t149` 现有 6 处未提交改动（改动主体已推 `backup/wip-t149-20261205`），确认后删；`~/tp-hook` 保留。
4. **生产指纹告警**：`bin/topems-server` 指纹 `c20b9f54…`（12-05 10:41）与 `ops/release-ledger.jsonl` 末条 `74d2b37d…`（12-04 15:00）不符，疑似并行会话直接替换未留痕；需确认来源，再决定补账或追查，未代补。
5. **仓库可见性（按你的要求暂缓）**：`paulwy/TOPEMS` 仍 public；转 private 见 `gh api -X PATCH repos/paulwy/TOPEMS -f private=true`。
6. **单点风险**：生产（nginx + cloudflared + 8099 + PG）完整落在 mini。短期 air 冷备，中期可迁云主机。

---

## 四、长期机制

1. 每机只一个 `CARGO_TARGET_DIR`（写入 `~/.cargo/config.toml` 的 `build.target-dir`）。
2. sccache 跨机共享：air 作 server 绑内网地址，mini 经 Tailscale 连接。
3. 备份三层：本地 7 日（mini）、ACASIS 30 日（异地）、可选 restic 云端 90 日。
4. 临时工作树一律建在 `~/TOPEMS/.worktrees/`，72 小时内回收，禁止再往 `/private/tmp` 建。
5. 监控：swap > 80% 或 load > 2×核数持续 10 分钟告警（PG 仅 128 MB shared_buffers，不是内存根源；根源是多份 rustc 并发）。
