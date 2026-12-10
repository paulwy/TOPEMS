# WSL 端 topems.sh build-all 编译错误排查（2026-12-04）

## 一、结论

`build-all` 之前**不是业务代码编译错误**，而是环境问题：WSL 里 `sccache` 没装，但仓库 `.cargo/config.toml` 强制 `rustc-wrapper = "sccache"`，导致**任何 cargo 命令在第一步就 spawn 失败**，后端编译根本没开始。

补齐 sccache 后按官方身份（`wsl -u root`）重跑，全量编译**通过**：

| 阶段 | 结果 |
|---|---|
| SQLx 离线缓存门禁（27 个包 cargo check） | 27/27 通过，耗时约 23 分钟 |
| 后端服务编译（release） | **成功 28，失败 0，跳过 0**，耗时 52m32s |
| 前端（tsc + vite build + brotli） | 通过，产出 `apps/web/dist` |
| 总退出码 | `BUILDALL_EXIT=0` |

代码层面零报错：12-02 日志里那批 TS 错误（`ScheduleGanttPage` TS7006、`HybridDashboard` 缺导出、`ApsSchedulingPage` unknown 等）当前已不存在，`tsc --noEmit` 现在 0 条。

## 二、原始错误清单（按出现顺序）

### 1. 主因：sccache 未安装，cargo 全链路阻断

现象（27 个包各报一次，逐字相同）：

```
error: could not execute process `sccache /root/.rustup/toolchains/nightly-2026-07-01-x86_64-unknown-linux-gnu/bin/rustc -vV` (never executed)

Caused by:
  No such file or directory (os error 2)
```

- 位置：`scripts/dev/sqlx-prepare.sh` 的 `--check` 阶段 → `_check_sqlx_cache_freshness` → 中止 `build_all_backend`
- 根因：`.cargo/config.toml` 第 24 行
  ```toml
  [build]
  rustc-wrapper = "sccache"   # 注释写着“2026-11-29 重新启用，实测 0.18.0 + nightly-2026-07-01 兼容”
  ```
  这段是在 macOS 上验证后提交的；本 WSL 发行版从未安装 sccache（`command -v sccache` 无结果，`/usr/local/bin`、`~/.cargo/bin`、`/usr/bin` 均无）。
- 佐证：`/tmp/sqlx-check-topems-*.log` 全部是这条错误，时间戳 09:17–09:18（今天更早的一次 root 构建也是同样挂在这一步）。

### 2. `sqlx-cli` 未安装（已被脚本自愈，但暴露 PATH 差异）

```
[sqlx-prepare][warn] 未安装 sqlx-cli，正在自动安装 ...
  Installing sqlx-cli v0.9.1
```

- 结果：以 tykj 跑时装到了 `/home/tykj/.cargo/bin/sqlx`（10:06 生成）；root 本来就有 `/root/.cargo/bin/sqlx`（11-09）。
- 影响：脚本能自愈，但两个身份各自一份，非 root shell 里 `sqlx` 不在 PATH。

### 3. `/tmp/sqlx-check-*.log: Permission denied`

```
/root/topems/scripts/dev/sqlx-prepare.sh: line 229: /tmp/sqlx-check-topems-pdm.log: Permission denied
```

- 根因：这些日志文件最早由 root 创建（`-rw-r--r-- root root`），`/tmp` 带 sticky 位，tykj 既不能覆盖也不能删除。
- 只有**用 tykj 身份**跑才出现；root 跑无此问题。

### 4. 前端 `EACCES node_modules/.vite-temp`（仅在 tykj 身份下）

```
failed to load config from /root/topems/apps/web/vite.config.ts
Error: EACCES: permission denied, open '/root/topems/apps/web/node_modules/.vite-temp/vite.config.ts.timestamp-...mjs'
```

- 根因：`apps/web/node_modules`（及 `.vite-temp`）是 11-29 root 构建生成的，属主 root、模式 755；tykj 无法写入。
- `pnpm build` 失败后脚本自动降级 `tsc && vite build`，同样 EACCES —— 两次尝试都失败，`前端编译失败`。
- 本质同 #3：**构建身份混用**。仓库 `/root/topems` 里现有 10054 个 root 属主文件，官方流程（见 `deploy/WSL同步构建说明.md`）就是 `wsl -d Ubuntu -u root`，直接跑 `wsl`（默认 tykj）必然大面积权限错。

## 三、已执行的修复与验证

```bash
# 1) 安装 sccache（root，apt 源已有 0.13.0）
apt-get install -y sccache            # → /usr/bin/sccache, sccache 0.13.0

# 2) 起服务并做最小真实编译验证
sccache --start-server
cd /root/topems && cargo check -p topems-shared-core   # 12.54s 通过，sccache 命中记录正常

# 3) 按官方身份全量重跑
wsl -u root -- bash scripts/topems.sh build-all        # → BUILDALL_EXIT=0
```

完整日志：`/root/topems/logs/build-all-root-20261204.log`（1701 行）

产物时间戳核对：
- `target/release/topems-unified-core` 10:41
- `target/release/topems-hrm` 10:55
- `apps/web/dist/index.html` 11:29（brotli 压缩 312 个文件）

## 四、后续建议

1. **环境基线**：把 `sccache` 纳入 WSL 前置依赖（apt 一行即可），或在新机器首次构建时自动检测并安装；否则任何新克隆的 WSL 都会卡在门禁。
2. **不要改仓库 `.cargo/config.toml`**：那是 macOS 侧验证过的共享配置。临时绕过用
   ```bash
   CARGO_BUILD_RUSTC_WRAPPER="" cargo check -p <pkg>    # 已验证可绕过，代价是失去缓存加速
   ```
3. **固定构建身份**：一律 `wsl -u root`（或统一 `chown -R tykj:tykj /root/topems` 后一律 tykj）。当前状态是 root/tykj 混属主，谁换身份谁踩 EACCES。
4. **耗时预期**：全量 `build-all` 冷态约 **1h15m**（门禁 ~23m + 后端 52m + 前端 ~6m）。只想验证服务可编，用 `--only-core` 能砍掉大半。
5. `sccache 0.13.0` 与 `nightly-2026-07-01` 实测兼容（本次 28 个服务全量编译无 spawn 故障）；若后续出现 exit 254 类故障，按仓库注释 `sccache --stop-server && sccache --show-stats` 排查。
