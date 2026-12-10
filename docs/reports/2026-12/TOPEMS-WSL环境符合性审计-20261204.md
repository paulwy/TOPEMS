# WSL 端项目环境符合性审计（2026-12-04，按当前状态复采）

> 采样说明：审计分两轮采样。首轮 11:45 前后，次轮 14:44（WSL 实例刚重启 3 分钟）。
> 期间环境发生变化：**12:22 执行迁移（pending 清零）、12:23 更新运行态 env（切 `topems_app`）、12:23–14:43 完成产物部署并重启服务**。
> 本报告以次轮实测为准，与首轮不同的结论标注「已变化」并给出新证据。

审计对象：`/root/topems`（源码）＋ `/opt/topems`（运行态），WSL2 Ubuntu 26.04，root 身份。
审计方式：只读核查（系统信息、工具链、脚本源码与语法、ldd、systemd、PG/Redis 只读查询、journal、产物与进程比对），未执行任何迁移/部署/安装动作。
判定基准：仓库自身声明（`rust-toolchain.toml`、`.nvmrc`、`package.json engines`、`.env.example`、README/CONTRIBUTING、`scripts/topems.sh` 用法与门禁说明）。

---

## 一、总体判定

| 维度 | 判定 | 一句话 |
|---|---|---|
| 环境（OS/资源/WSL/systemd） | ✅ 符合 | 24C/62G/868G 空闲，systemd 正常，仅 binfmt 单元失败（WSL2 通病） |
| 依赖（Rust/Node/系统库） | ✅ 基本符合 | 工具链精确命中；`nextest` 缺失是唯一硬缺口；产物动态依赖 OpenSSL 3 |
| 脚本（主链路 vs 历史脚本） | ⚠️ 部分符合 | 构建/服务主链路干净可用；**186 行 macOS 专用逻辑散落在 12+ 运维脚本，WSL 跑不了** |
| 门禁（构建 vs 质量） | ⚠️ 部分符合 | 构建门禁（磁盘/内存/锁/SQLx）全部生效；**本地质量门禁（lefthook/gitleaks/cargo-deny）空转** |
| 数据库（PG/迁移/RLS/Redis） | ✅ 符合 | 迁移 pending=0、1056 条全应用；RLS 已由 `topems_app` 非超级用户真实生效 |
| 运行态与构建一致 | ✅ 符合（已变化） | `/opt/topems/bin` 10:41~11:00、web 11:29 = 今日构建产物；29/29 服务 active |
| 备份 | ✅ 已补齐（14:5x 复核） | 新增 `scripts/backup-db-wsl.sh` + `topems-backup-db.timer`（每日 02:00，Persistent），13:02 首跑 success、dump 8561 条目可 `pg_restore -l`；仅缺 config/bin 资产备份 |
| 文档/仓库卫生 | ⚠️ 不符合 | README 版本口径过期；74 未提交、领先 origin 4019；属主 root/tykj 混用 |

**结论**：「能编、能跑、数据模型对」——构建与运行基线已达标；短板集中在**运维脚本跨平台适配、本地质量门禁、备份、生产级配置项**。

---

## 二、环境

| 项 | 实测 | 判定 |
|---|---|---|
| 发行版 / 内核 | Ubuntu 26.04.1 LTS / 6.18.40.1-microsoft-standard-WSL2 | ✅ |
| CPU / 内存 / 磁盘 / swap | 24 核 i9-7920X / 62GiB（可用 60）/ 1007G 用 88G 剩 868G / 16G | ✅ 远超构建需求 |
| systemd | `is-system-running=degraded`，唯一失败 `systemd-binfmt.service` | ✅ 业务无关 |
| 时区 / locale | Asia/Shanghai / `LANG=C.UTF-8` | ✅ |
| 内核参数 | `vm.max_map_count=1048576`、`inotify watches=524288`、`somaxconn=4096` | ✅ |
| shell ulimit -n | 10240（systemd 单元统一 `LimitNOFILE=65536`） | ⚠️ 交互 shell 偏低，不影响服务 |
| 容器 | 无 docker | ✅ 本地不需要（CI 另跑） |
| 前端入口 | nginx 1.28.3 监听 `0.0.0.0:80`，静态目录 `/opt/topems/web` | ✅ |

---

## 三、依赖

### 3.1 工具链

| 组件 | 声明 | 实测 | 判定 |
|---|---|---|---|
| Rust | `rust-toolchain.toml` = nightly-2026-07-01 | rustc 1.98.0-nightly(f46ec5218)，该 toolchain 为 active | ✅ |
| rustfmt / clippy | 声明 components | `rustfmt 1.9.0-nightly`、`clippy 0.1.98` 已装 | ✅ |
| Node | `.nvmrc` 22.22.3；engines `^22` | v22.22.1 | ⚠️ 差 1 补丁 |
| pnpm | `packageManager: pnpm@9.15.9` | 9.15.9 | ✅ |
| sqlx-cli | — | 0.9.0（crate sqlx 0.9.1） | ⚠️ 小版本差 |
| sccache | README 提到 ≥0.17 才读 5GiB 上限配置 | 0.13.0（apt） | ⚠️ 版本偏旧，用默认上限 |
| cargo-nextest | `.cargo/config.toml [test] runner` 依赖 | **未安装** | ❌ |
| cargo-deny / gitleaks / lefthook | CI 与 lefthook.yml 依赖 | 三者均**未安装** | ❌ |
| cmake / clang / lld | 无 | 未装 | ✅ aws-lc-sys 走 bindgen 路径，实测无需要 |
| protobuf-compiler / libssl-dev / libpq-dev / pkg-config / build-essential | setup-build-env.sh 声明 | 全部已装 | ✅ |
| brotli CLI | — | 未装 | ✅ 前端用 vite 内置插件，不依赖 CLI |

### 3.2 源码/产物依赖完整性

- `cargo metadata --offline` 通过；`.sqlx` 226 条缓存；SQLx 门禁 27 包全绿。
- `pnpm list --depth 0 --recursive` 无 `unmet/missing`；`node_modules` 1.7G、store 2.2G。
- `vendor/swagger-ui-v5.32.6.zip` 在位（1.7MB），离线打包可用。
- **二进制运行库**：`ldd target/release/topems-unified-core` → **0 个 not found**，但**动态依赖 `libssl.so.3` / `libcrypto.so.3`**（系统 OpenSSL 3.5.5）。
  → 产物非全静态，迁到别的机器必须保证同代 glibc + OpenSSL 3.x；跨发行版直接拷二进制有风险。

---

## 四、脚本

| 项 | 实测 | 判定 |
|---|---|---|
| 规模 | `scripts/` 187 个 `.sh`；`lib/` 9 模块（build/common/db/maintain/run/service/swagger-ui/topems…）；`topems.sh` 33 命令 | ✅ |
| 语法 | 全量 `bash -n`：**0 失败** | ✅ |
| 与 Windows 源一致性 | `scripts/` 187 文件全同；6 个关键文件 md5 一致 | ✅ |
| 主链路可移植性 | `topems.sh` + `lib/*` 无 macOS 依赖；`common.sh` 自动补 `~/.cargo/bin` 到 PATH，root/tykj 都能自愈 | ✅ |
| **macOS 残留** | **186 行**：`xingzhai` 101、`/opt/homebrew` 91、`/Users/` 54、`brew services` 27、`launchctl` 22、`osascript` 3 | ❌ |
| 受影响脚本 | `scripts/db/{provision-env,check-consistency,verify_menu_authority,window-execution,dict-replay-window}.sh`、`scripts/mes_guard.sh`、`scripts/dev/{verify-rls,install-deps,start-local,update-admin-password,collect-usage-daily,test-slow-db-startup}.sh` 等 | ❌ WSL 下不可直接执行 |
| 备份脚本 | `backup-topems.sh`：`/opt/homebrew/opt/postgresql@18/bin`、peer 认证依赖 OS 用户 `xingzhai`、库名 `topems_prod` | ❌ WSL 完全跑不了 |

判断：**构建/启停/迁移主链路干净**；问题集中在「历史运维脚本未做 Linux 适配」，其中备份脚本失效影响最大。

---

## 五、门禁

### 5.1 构建门禁（全部生效）

| 门禁 | 阈值/实现 | 实测 | 判定 |
|---|---|---|---|
| 磁盘 | release 冷编 20GiB / debug 30GiB（`BUILD_DISK_NEED_GB_*` 可覆盖） | 868GiB 空闲 | ✅ 放行 |
| 内存 | <2GiB 警告、<1GiB 阻断（`BUILD_MEMORY_WARN_GB`/`FATAL_GB`） | 60GiB 可用 | ✅ 放行 |
| 构建锁 | `target/.topems-build.lock` + perl flock（软锁/排队两模式） | perl 在位，本轮构建正常加解锁 | ✅ |
| SQLx 离线缓存 | `sqlx-prepare.sh --check` 逐包 `cargo check`（27 核心包） | 27/27 通过 | ✅ |
| 预检 | 杀后台 cargo、清 `llvm-cov-target`、磁盘检查 | 正常 | ✅ |
| 前端 lint | `--skip-lint` 分支存在，`build` 本身不跑 lint | 设计如此 | ✅ |

### 5.2 质量门禁（本地为空转）

| 门禁 | 声明位置 | 实际 | 判定 |
|---|---|---|---|
| pre-commit（gitleaks/lint/fmt） | `lefthook.yml` | lefthook 缺失 → hook shim 打印 `Can't find lefthook in PATH` 后**正常退出**，等于放行 | ❌ |
| 密钥扫描 | `.github/workflows/secret-scan.yml`、gitleaks | 本地 gitleaks 缺失，只能靠 CI | ❌ |
| 依赖合规 | `.github/workflows/ci.yml` 的 cargo-deny | 本地 cargo-deny 缺失 | ❌ |
| 后端测试 | `[test] runner = cargo-nextest run` | nextest 缺失 → `topems test-backend` 执行阶段必挂 | ❌ |
| API/分层审计 | `api-audit-gate`、`axum-layer-gate` | 仅 CI 有 | ⚠️ 本地不可预检 |

结论：**「能建出来」有门禁保障，「改得对不对」没有本地门禁保障**——本地与 CI 不对等，问题只能等 CI 反馈。

---

## 六、数据库

### 6.1 PostgreSQL（18.6，`postgresql@18-main`）

| 项 | 实测 | 判定 |
|---|---|---|
| 迁移文件 / 已应用 | 1016 个 `.sql` / `_sqlx_migrations` **1056 条**（含历史编号） | ✅ |
| 待应用 | **pending = 0**（最新 `20261204130000`，今日 12:22:43 应用） | ✅（首轮 201 pending 已清零，状态已变化） |
| 失败迁移 | `success=false` = 0 | ✅ |
| 表 / 库大小 | public 96 张表，97MB | ✅ |
| 扩展 | `plpgsql`、`uuid-ossp`、`vector` | ✅ 与需求匹配 |
| 连接 | `max_connections=600`，当前 117（topems_app 85 + topems_owner 29 + 管理连接） | ✅ 余量充足 |
| 关键参数 | shared_buffers=128MB、work_mem=4MB、maintenance_work_mem=64MB、effective_cache_size=4GB、wal_level=replica、fsync=on、autovacuum=on | ⚠️ 默认值，62G 机器未调优（能用，非最优） |
| pg_hba | local peer、host scram-sha-256 | ✅ |

### 6.2 RLS 与角色（首轮误判，已修正）

| 项 | 实测 |
|---|---|
| 启用 RLS 表 | 62 张（其中 **61 张 FORCE ROW LEVEL SECURITY**），1004 条策略 |
| 策略模型 | `current_setting('app.rls_system')='on'` 或 `tenant_id = current_setting('app.tenant_id')`；代码侧 414 处 GUC 设置/读取 |
| 运行态连接用户 | **`topems_app`**（85 连接）— `rolcanlogin=true`、`rolsuper=false`、`rolbypassrls=false` |
| owner 连接 | `topems_owner` 29 条（schema_defense/DDL 走 owner 池，符合模板设计） |
| `topems_app` 授权 | public 表权限 432 项 + 序列 6 项，已具备运行条件 |
| 遗留 `topems` 角色 | 仍是 `SUPERUSER`，但**服务已不再使用**；仓库根 `.env` 仍用它（本地开发口径） |

判定：**RLS 在当前运行态真实生效**（非超级用户 + FORCE）。首轮「RLS 被绕过」只对应 11:45 前状态，12:23 切角色后已修复。

### 6.3 Redis（8.0.5）

| 项 | 实测 | 判定 |
|---|---|---|
| 绑定 / 认证 | `bind 127.0.0.1 -::1`，无 requirepass | ⚠️ 仅本机可接受；对外暴露前必须加密码 |
| 内存 / 淘汰 | used 38.77MB，`maxmemory=0`（不限制），`maxmemory-policy=noeviction` | ⚠️ 无上限保护 |
| 持久化 | RDB 开启（`rdb_last_bgsave_status=ok`），AOF 关闭 | ⚠️ 可接受，视业务容忍度 |
| 数据量 | 90 keys | ✅ 当前规模小 |

### 6.4 运行态配置（生产硬化相关）

journal 中的稳定告警（非崩溃）：

```
[Plugin] PLUGIN_TOKEN_ENFORCE 未开启 - 插件注册放行（dev 模式）
⚠️ Dify 集成未启用：缺少 DIFY_API_KEY
⚠️ FILE_SERVICE_URL 未设置，DocumentService 以兼容模式运行
未配置字段加密密钥（TOPEMS_FIELD_ENCRYPTION_KEY / SETTINGS_ENCRYPTION_KEY / ENCRYPTION_KEY）
```

判定：**功能可跑，但不是生产安全姿态**——插件注册免鉴权、敏感字段未加密、AI/文件服务降级。

---

## 七、运行态

| 项 | 实测 | 判定 |
|---|---|---|
| 服务 | 29 个 `topems-*.service` 全部 `active running`，0 failed；`topems.target=active` | ✅ |
| 单元质量 | `Restart=on-failure`、`RestartSec=5`、`LimitNOFILE=65536`、`NoNewPrivileges=true`、`PrivateTmp=true`、`ReadWritePaths=/opt/topems/logs`、`EnvironmentFile=/opt/topems/config/<svc>.env` | ✅ 基本规范 |
| 产物一致性 | `/opt/topems/bin/unified-core-service` 10:41、`wms-service` 11:00、`web/index.html` 11:29 = 今日构建产物 | ✅（首轮「未部署」已变化） |
| 启动编排 | ✅ 已修复：为 17 个依赖 core 的单元加 drop-in `Wants/After=topems-unified-core.service`；14:52 验证「只起 wms」→ core 被先拉起、wms 首次注册成功、零 ERROR/WARN | ✅ |
| 端口 | 80（nginx）、8040–8099 各服务，全部 `127.0.0.1` 或仅 nginx 对外 | ✅ |

---

## 八、遗留缺口清单

### P1（影响可用性/可维护性）

1. **测试链路断**：`cargo-nextest` 未装，`[test] runner` 指向它 → `topems test-backend/test-all` 必挂。
   `apt-get install -y cargo-nextest`（或 `cargo install cargo-nextest --locked`）。
2. **本地质量门禁空转**：lefthook/gitleaks/cargo-deny 三缺，pre-commit 静默放行。
   `apt-get install -y lefthook gitleaks && cargo install cargo-deny --locked && lefthook install`。
3. ~~**备份不可用 + 10 天无备份**~~ → **已补齐（14:5x 复核）**：`scripts/backup-db-wsl.sh`（pg_dump -Fc + `pg_restore -l` 校验 + 14 天轮转）+ `topems-backup-db.timer`（`OnCalendar=02:00`、`Persistent=true`、oneshot/root），13:02 首跑 `Result=success`，产物 `topems_20261204_130240.dump`（9.7M/8561 条目）。
   剩余小缺口：只备 DB，不含 `/opt/topems/config`（含口令）与 `/opt/topems/bin`；首跑日志有一次「开始备份」无结束记录（13:02:21 那次疑似被中断，13:02:40 重跑成功），建议观察下次定时执行日志是否完整。
4. **186 行 macOS 专用脚本逻辑**：`scripts/db/*`、`scripts/dev/*`、`scripts/mes_guard.sh` 等 12+ 脚本在 WSL 直接跑会失败（`/opt/homebrew`、`xingzhai`、`launchctl`）。
   建议按 `uname -s` 分支拆出 Linux 路径，或在 Linux 下显式提示「不支持」而非静默出错。

### P2（口径/安全/整洁度）

5. **生产硬化配置缺失**：`PLUGIN_TOKEN_ENFORCE` 未开、`DIFY_API_KEY`/`FILE_SERVICE_URL` 未设、字段加密密钥未配。
6. **README 版本口径过期**：徽章 `rust-1.75`、表里 `PG ^16 / SQLx ^0.8`；实际 1.98-nightly / PG 18.6 / sqlx 0.9.1。
7. **`.env` 完整度**：120 键 / 模板 302 键，AI、审计归档等整组未配（与第 5 条同源）。
8. **PG 未调优**：shared_buffers 128MB / work_mem 4MB / effective_cache_size 4GB，相对 62G 内存偏保守。
9. **Redis 无上限无密码**：`maxmemory=0`、AOF off。
10. **工具版本小漂移**：node 22.22.1 vs 22.22.3；sqlx-cli 0.9.0 vs 0.9.1；sccache 0.13 vs 文档 ≥0.17。
11. **仓库卫生**：未提交 18 改 + 56 未跟踪（`deploy/probe-*.sh`、34MB tar 包）；main 领先 origin/main 4019；属主 root 647 / tykj 5368 混用。
12. **产物可移植性**：二进制动态链 `libssl.so.3`，跨机部署需同代 OpenSSL/glibc。

---

## 九、处置建议（按性价比排序）

1. ~~备份先行（P1-3）~~ → 已落地（见第十节）。
2. 补 nextest + lefthook + gitleaks + cargo-deny（P1-1/2），让本地门禁与 CI 对齐。
3. ~~单元补 `After=/Wants=topems-unified-core.service`~~ → 已落地并验证（见第十节）。
4. 开 `PLUGIN_TOKEN_ENFORCE`、补字段加密密钥与 `FILE_SERVICE_URL`/`DIFY_API_KEY`（P2-5）。
5. 清理 `deploy/` 探测脚本与 tar 包、统一属主、更新 README 口径。

---

## 十、落实与复核记录（2026-12-04 14:49–14:53）

| 动作 | 内容 | 结果 |
|---|---|---|
| 备份链路 | 复核已存在的 `scripts/backup-db-wsl.sh` + `topems-backup-db.timer`（每日 02:00、`Persistent=true`、oneshot/root、14 天轮转） | ✅ `is-enabled=enabled`、`is-active=active`、13:02 运行 `Result=success`，dump 9.7M/8561 条目，`pg_restore -l` 可读 |
| 启动顺序 | 为 17 个单元（crm/erp/gis/hrm/integration/lims/mobile/monitor/pm/portal/rd/scm/srm/tms/wms/plugin-registry/server）创建 drop-in `/etc/systemd/system/<unit>.service.d/10-after-unified-core.conf`，含 `Wants=` + `After=topems-unified-core.service` | ✅ `daemon-reload` 后 `systemctl show -p After/-p Wants` 均命中 core |
| 顺序验证 | 停 core+wms 后**只 `start topems-wms`** | ✅ core 于 14:52:32 被先拉起，wms 同秒进入 active；wms 首次即 `Successfully registered to core`，本窗口 wms ERROR/WARN = 0 |
| 残留现象解释 | 测试窗口内 4 次 `Failed to connect to core` 来自 gis/mobile/portal/rd（这些服务未参与测试、在 core 停机期间持续重试），属测试副作用 | ✅ 非缺陷 |
| 全局状态 | 测试后 | 29/29 active、0 failed |

补充说明：
- 单元文件本身仍带 executable 位，`systemd-analyze verify` 给出「marked executable」告警（不影响运行），清理可选项。
- 备份仅覆盖数据库；`/opt/topems/config`（含数据库口令）与 `/opt/topems/bin` 未纳入，如需整机可恢复需再加资产备份步骤。
- 本报告为只读核查 + 上述两项针对性修复的结论；其余 P1/P2 未执行。
