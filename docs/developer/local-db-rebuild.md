# 本地 dev 库重建（topems → 基线 + 前向全量）

> 适用：dev 库出现「账本到顶、schema 却有洞」（历史版本被 `--defer` 跳过），或库状态无法解释时。
> 2026-12-11 实操：dev 库缺 26 个版本（`20261203`+`20261208*`+`2026121015/16`），账本 max 却已到 `20261210170000`。
> 结论口径：**重建，不逐条补**——被跳过的版本里有已被后续迁移覆盖的中间态，逐条补只会把脏状态固化。

## 步骤

```bash
# 1) 备份（必须超管，见坑 1）
pg_dump -h /tmp -U air -d topems -Fc -f ~/backups/devdb/topems-dev-$(date +%Y%m%d).dump

# 2) 从基线重建到临时库（库名须含 verify/test/tmp/mig/baseline）
PGHOST=/tmp PGUSER=air TOPEMS_ALLOW_BACKLOG=1 \
  bash scripts/migration/rebuild-from-baseline.sh --db topems_mig_1

# 3) 换库（旧库留作回滚，不删）
psql -h /tmp -U air -d postgres \
  -c "ALTER DATABASE topems RENAME TO topems_pre_1;" \
  -c "ALTER DATABASE topems_mig_1 RENAME TO topems;"

# 4) 补授权（基线 dump 不恢复 GRANT，见坑 2）
PGHOST=/tmp DB=topems APP_ROLE=topems_app OWNER_ROLE=topems_owner \
  bash scripts/migration/grant-app-role.sh

# 5) 补身份种子（基线只带参考数据，不带任何用户行，见坑 3）
```

## 三个必踩的坑

1. **`pg_dump` 必须用超管**。`topems_owner` 会撞 FORCE RLS：pg_dump 固定 `SET row_security=off`，遇到 `ai.ai_models` 这类 FORCE 表直接 `query would be affected by row-level security policy`；`topems_app` 还缺 `public.tmp_rls_probe` 的权限。`PGOPTIONS='-c app.rls_system=on'` 对 pg_dump **无效**（row_security=off 优先）。本地用 socket 上的 `air` 角色。
2. **重建后 `topems_app` 对整库没有 SELECT**。基线只恢复 schema 与参考数据，不恢复 GRANT；不补 `grant-app-role.sh` 会得到「登录 500 / 列表 permission denied」。授权前实测 1424 个对象无权限，授权后 0。
3. **身份表要单独搬**。基线按 PII 口径只带 10 张参考表（menus / roles / permissions / currencies…），`core_tenants` 有、`iam.users` 无，于是 `/auth/login` 必然 401。用旧库 `--data-only` 搬 `core_tenants` / `iam.users` / `core_tenant_users` / `core_tenant_modules` / `core_tenant_settings` / `core_user_roles` 六张表；`core_tenant_users` 在旧库本来就是空（单租户直挂），别以为搬失败。

## 验收

- 账本：`max(version)` = 磁盘最新，`count(*)` 只增不减（本次 1133 → 1156）。
- 表数：本次 1345（基线锚点）→ 1498（全量前向后）。
- 越权/rls：`topems_app` 带 `app.tenant_id` 读 `public.core_menus` 有数（本次 509），不带则 0。
- 起服务端口口径：**监听端口由 `SERVER_PORT` 决定**（缺省 8099），`BIND_ADDR` 只管 host（`127.0.0.1` / `0.0.0.0`），写成 `BIND_ADDR=:18080` 不会改端口。search 模块的单体自调用地址由 `SERVER_PORT` 推导（`http://127.0.0.1:{server_port}`），端口改错会看到「投影回填 第 N/6 次失败」刷几轮后成功，属预期重试，不是缺陷。
