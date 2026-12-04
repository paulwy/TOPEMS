# TOPEMS Module Inventory

> **Auto-generated**: 2026-12-04（勿手改，重跑 `node scripts/generate-inventory.mjs`）
> **Generator**: `scripts/generate-inventory.mjs`
> **Backend services**: 29 | **Frontend modules**: 35

---

## 仓库规模

| 指标 | 数值 |
|------|------|
| 后端服务（`svc/`） | 29 |
| 前端业务模块（`module-configs/`） | 35 |
| 前端路由 / 导航项 | 1070 / 462 |
| 数据库迁移 active / drills / retired | 1040 / 23 / 18 |
| 后端 Rust 源文件 | 1748 |
| docs Markdown / 一级目录 | 1268 / 24 |

---

## Backend Services

| # | Directory | Package | Port | Rust Files |
|---|-----------|---------|------|------------|
| 1 | ai | topems-ai | 8013 | 156 |
| 2 | analytics | topems-analytics | 8060 | 44 |
| 3 | communication | topems-communication | 8084 | 12 |
| 4 | crm | topems-crm | 8029 | 65 |
| 5 | ehs | topems-ehs | 8052 | 46 |
| 6 | erp | topems-erp | 8010 | 133 |
| 7 | finance | topems-finance | 8011 | 103 |
| 8 | gis | topems-gis | 8071 | 34 |
| 9 | hrm | topems-hrm | 8020 | 54 |
| 10 | integration | topems-integration | 8072 | 40 |
| 11 | lims | topems-lims | 8051 | 38 |
| 12 | master-data | topems-master-data | 8090 | 34 |
| 13 | mes | topems-mes | 8030 | 95 |
| 14 | mobile | topems-mobile | 8070 | 50 |
| 15 | monitor | topems-monitor | 8095 | 17 |
| 16 | pdm | topems-pdm | 8031 | 31 |
| 17 | plugin-registry | topems-plugin-registry | 8096 | 19 |
| 18 | pm | topems-pm | 8023 | 70 |
| 19 | portal | topems-portal | 8063 | 70 |
| 20 | qms | topems-qms | 8050 | 46 |
| 21 | rd | topems-rd | 8053 | 46 |
| 22 | scm | topems-scm | 8040 | 175 |
| 23 | search | topems-search | 8082 | 10 |
| 24 | server | topems-server | 8099（services.yaml） | 40 |
| 25 | srm | topems-srm | 8042 | 48 |
| 26 | ticket | topems-ticket | 8086 | 10 |
| 27 | tms | topems-tms | 8073 | 21 |
| 28 | unified-core | topems-unified-core | 8000 | 160 |
| 29 | wms | topems-wms | 8041 | 81 |

**Totals**: 29 services · 1040 active migrations（全库集中，见 `database/migrations`；另有 23 个 drill、18 个 retired 于独立目录） · 1748 Rust source files

---

## Frontend Modules

| # | Directory | Module Name | Routes (`path:`) | NavItems (`labelKey:`) | TS/TSX Files |
|---|-----------|-------------|------------------|------------------------|--------------|
| 1 | admin | admin | 42 | 19 | 1 |
| 2 | ai | ai | 28 | 13 | 1 |
| 3 | aps | aps | 32 | 12 | 1 |
| 4 | asset | asset | 12 | 5 | 1 |
| 5 | automation | automation | 12 | 5 | 1 |
| 6 | bi | bi | 27 | 12 | 1 |
| 7 | crm | crm | 39 | 15 | 1 |
| 8 | doc | doc | 14 | 6 | 1 |
| 9 | ehs | ehs | 33 | 15 | 1 |
| 10 | erp | erp | 45 | 21 | 1 |
| 11 | finance | finance | 55 | 24 | 2 |
| 12 | gis | gis | 12 | 5 | 1 |
| 13 | hrm | hrm | 48 | 21 | 1 |
| 14 | iam | iam | 14 | 6 | 1 |
| 15 | im | im | 8 | 3 | 1 |
| 16 | integration | integration | 20 | 9 | 1 |
| 17 | lims | lims | 38 | 16 | 1 |
| 18 | master | master | 28 | 13 | 1 |
| 19 | mes | mes | 82 | 39 | 1 |
| 20 | mobile | mobile | 28 | 12 | 1 |
| 21 | monitor | monitor | 18 | 8 | 1 |
| 22 | notification | notification | 14 | 5 | 1 |
| 23 | oa | oa | 12 | 5 | 1 |
| 24 | pdm | pdm | 44 | 21 | 1 |
| 25 | plugin | plugin | 9 | 3 | 1 |
| 26 | pm | pm | 29 | 11 | 1 |
| 27 | qms | qms | 49 | 19 | 1 |
| 28 | rd | rd | 42 | 17 | 1 |
| 29 | report | report | 20 | 9 | 1 |
| 30 | scm | scm | 58 | 28 | 1 |
| 31 | srm | srm | 32 | 14 | 1 |
| 32 | ticket | ticket | 6 | 2 | 1 |
| 33 | tms | tms | 32 | 12 | 1 |
| 34 | wms | wms | 62 | 26 | 1 |
| 35 | workflow | workflow | 26 | 11 | 1 |

**Totals**: 35 modules · 1070 routes · 462 navItems · 36 TS/TSX files

---

## 维护

```bash
node scripts/generate-inventory.mjs          # 重新生成
node scripts/generate-inventory.mjs --check   # 校验（pre-commit 钩子用，不一致则 exit 1）
```

新增服务（`svc/`）、新增模块（`module-configs/`）、增删迁移、增删文档后重跑即可。
