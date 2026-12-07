# P2 `effective_cache_size` 校准复核（2026-12-07）

> 结论：**当前不需要调整**。默认值已有 10 倍余量，调整只会改变优化器成本估算、不改变实际内存分配，属无收益变更。

## 现状读数（生产 `topems_prod`，PG 18.4 / Homebrew / aarch64，2026-12-07）

| 项 | 值 | 来源 |
|---|---|---|
| 机器内存 | 24.0 GB | `sysctl hw.memsize` |
| 库总大小 `topems_prod` | 402 MB | `pg_database_size` |
| `shared_buffers` | 512 MB（65536 × 8kB） | postgresql.conf |
| `effective_cache_size` | 4 GB（524288 × 8kB） | default |
| `work_mem` | 4 MB | default |
| `maintenance_work_mem` | 64 MB | default |
| `seq_page_cost` | 1.0 | 默认 |
| `random_page_cost` | 1.1 | 已显式按 SSD 校准（非默认 4.0） |

按 schema 体量：`pg_catalog` 32MB、`mes` 17MB、`public` 11MB，其余均在 1MB 级。

## 判定依据

1. `effective_cache_size = 4GB` 是库实际大小（402MB）的 **10 倍**。它只是告诉优化器「OS 缓存里大概有多少页可用」，库全量常驻都不成问题，再调大不会让任何计划变好。
2. `random_page_cost = 1.1` 说明这台机器此前已做过 SSD 校准（默认 4.0 会把索引扫描估得过分昂贵），这一项无需再动。
3. `shared_buffers = 512MB` 也大于整库 402MB，缓存命中没有缺口；改 `shared_buffers` 需要重启实例，收益不足，留到有维护窗口再说。
4. `maintenance_work_mem = 64MB` 对 402MB 的库做 `CREATE INDEX` / `VACUUM` 已够用（本轮 `20261207150000` 建索引实测秒级完成）。

## 何时需要回来复核

- 库增长到 **8GB 以上**（接近 effective_cache_size 的 2 倍以内）时重估；
- 机器上新增其他常驻大内存进程（当前同机还跑 server + 前端静态服务 + CI runner），若出现内存压力再调 `shared_buffers`；
- 迁移到非 SSD 存储时，`random_page_cost` 需回到 4.0 附近。

## 复现

```bash
ssh topems-prod 'sysctl -n hw.memsize; export PATH=/opt/homebrew/bin:$PATH; psql -d topems_prod -Atc "select pg_size_pretty(pg_database_size(current_database()))"'

ssh topems-prod 'export PATH=/opt/homebrew/bin:$PATH; psql -d topems_prod -At' <<'SQL'
select name||'='||setting from pg_settings
 where name in ('effective_cache_size','shared_buffers','random_page_cost','maintenance_work_mem');
SQL
```
