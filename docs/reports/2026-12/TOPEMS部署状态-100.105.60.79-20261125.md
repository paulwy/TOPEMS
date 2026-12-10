# TOPEMS 更新部署状态报告 — 100.105.60.79

- 生成时间：2026-11-25
- 目标机：`100.105.60.79`（`WIN-4C5NJEE7NLV`，Windows Server + WSL2 `Ubuntu-26.04`）
- 包：`E:\tywork\部署\pkgbuild-offline-20261125.tar.gz`（380,695,417 字节，commit `a25809aa` dirty=7088）
- 当前状态：**生产库与二进制均未改动**（29 个 `topems-*` unit 仍为旧件、旧库 724 条账本）；全部动作发生在隔离演练库

---

## 1. 已完成的准备工作（均不触碰生产）

| 项 | 结果 |
|---|---|
| 停服前备份 | `/root/topems-deploy/backup/20261125-131321/`，`db-topems.dump` 7.7MB + bin/web/config/units/nginx |
| 离线包解包校验 | `/opt/topems-pkg-20261125/pkgbuild-offline-20261125/`，`binaries=29`、`web_files=2600`、`assets/index-DfTH6EnP.js`、web 33MB，与 MANIFEST 一致 |
| 迁移运行时 | `/opt/topems-migrt-1125/`（含 `apply-forward.sh`，已修正 `execution_time` → `execution_time_ms`） |
| SSH 通道 | WS10 WSL → OpenSSH 9.5 → 目标机（必须低频单连接复用，突发重试会被 RST 封禁） |

## 2. 关键结构发现（本次最重要的结论）

目标机 `topems` 库是 **11-20 从零安装**建出来的，不是生产库克隆：

- 1270 张表，**全部业务数据仅约 184 行**（`core_dict_types`、`ai_prompt_templates` 等均为 0 行）
- 账本 724 条，水位 `20261115142500`
- 相对仓库，有 **32 条 ≤ 水位的迁移从未执行**（`20261029185000` → `20261115141100`），这正是本机缺 `iam.core_tenant_plugins`、`flow.core_comments` 等对象的原因
- 仓库迁移链本身**建不出 prod 结构**：本地 dev 库（1323 表）同样缺 `mes.qa_sampling_plans`、`flow.core_comments`

结论：126 条待应用迁移里有一批是「按 prod 表/数据校准」的（0 行前提、行数基线 8/48/16/1/1、prod 独有表），在这台机器的库上**永远不可能满足**，硬推只会不断堆 defer。

### 路线 A（原地收敛，已放弃）实测
隔离库 `topems_drill_1125`：应用到 `20261118120000`（账本 735），**已 defer 5 条**，且新阻塞点持续出现（`flow.core_comments`、`iam.core_tenant_plugins`、`mes.qa_sampling_plans` 缺失）。即使跑完，也是「结构不完整的库 + 一堆未执行的 RLS 收紧」。

## 3. 路线 B（已验证通过，建议采用）

**以本地 dev 库（代码实际开发/验证的库）作为新基线，再应用今天新增的迁移。**

在隔离库 `topems_drill_dev` 上完整演练：

1. `pg_dump` 本地 dev 库 `topems`（856 条账本、1323 表、95MB → dump 8.6MB）
2. 还原到 `topems_drill_dev`（`pg_restore --no-owner --no-privileges --role=topems`）
3. 应用水位之后的 **26 条**新迁移
4. 结果：**882 / 882 条全部成功，零失败**，账本 max = `20261125011000`（与仓库 HEAD 完全一致）

过程中唯一一次失败是 dev 自身脏数据：`qms.qa_eightd_reports` 有 1 行 `status='active'`，不在新 CHECK 允许集内；以超级用户归一为 `in_progress` 后即通过。目标机该表 0 行，实机上不会触发。

## 4. 剩余步骤（待你确认后执行，预计停服 10–15 分钟）

1. **数据库切换**（破坏性，会弹确认）
   - `topems` → 重命名为 `topems_prev_20261125`（保留，不删）
   - 把已迁移到 882 条的 `topems_drill_dev` 重命名为 `topems`
   - 回滚方式：两条 `ALTER DATABASE ... RENAME` 反向执行即可
2. **二进制/前端安装**（按包内目录覆盖）
   - `opt/topems/bin` 29 个二进制、`opt/topems/web` 33MB
   - `etc/systemd/system/*.service` 30 个 unit、`etc/nginx` 配置
3. **重启 + 健康检查**
   - `systemctl daemon-reload` → 全量 `restart topems-*`
   - 检查：unit 全 active、`ss -ltn` 端口、nginx `127.0.0.1:3000` 200、`/api/server/health`

## 5. 需要你知道的两个取舍

- **会带上 dev 库的数据**：约 1323 张表的结构 + dev 里的租户/用户/字典等少量数据（8.6MB dump）。这样做的好处是登录账号、字典、种子数据齐全，装完即可用；代价是 dev 里的测试账号/密码会一并过来。
- **不用 dev 库也可以**：若你希望目标机保持现在的空库，那就只能走路线 A —— 结果是库结构比代码少约 53 张表，部分功能（在线评论/收藏、插件目录、部分 QMS 表）会在运行时缺表。

## 6. 建议

采用路线 B。若你同意，回一句「执行切换」，我就按第 4 节顺序做，每一步都留日志与回滚点。

---

### 附：目标机常用现场核查命令

```bash
systemctl list-units 'topems*' --no-pager
ss -ltn | grep -E ':(3000|8011|8029|8041|8099)'
su - postgres -c "psql -d topems -tA -c 'select count(*),max(version) from _sqlx_migrations'"
ls -l /opt/topems/bin | head
```
