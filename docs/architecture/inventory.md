# TOPEMS Module Inventory

> **Auto-generated**：由 `scripts/generate-inventory.mjs` 从目录树派生，勿手改。
> 本文件只列**结构明细**，不保存汇总数字（服务数 / 路由数 / 迁移数 / 文档篇数按需取数：
> `node scripts/generate-inventory.mjs --json`）。

---

## Backend Services

| Directory | Package | Port |
|-----------|---------|------|
| ai | topems-ai | 8013 |
| analytics | topems-analytics | 8060 |
| communication | topems-communication | 8084 |
| crm | topems-crm | 8029 |
| ehs | topems-ehs | 8052 |
| erp | topems-erp | 8010 |
| finance | topems-finance | 8011 |
| gis | topems-gis | 8071 |
| hrm | topems-hrm | 8020 |
| integration | topems-integration | 8072 |
| lims | topems-lims | 8051 |
| master-data | topems-master-data | 8090 |
| mes | topems-mes | 8030 |
| mobile | topems-mobile | 8070 |
| monitor | topems-monitor | 8095 |
| pdm | topems-pdm | 8031 |
| plugin-registry | topems-plugin-registry | 8096 |
| pm | topems-pm | 8023 |
| portal | topems-portal | 8063 |
| qms | topems-qms | 8050 |
| rd | topems-rd | 8053 |
| scm | topems-scm | 8040 |
| search | topems-search | 8082 |
| server | topems-server | 8099（services.yaml） |
| srm | topems-srm | 8042 |
| ticket | topems-ticket | 8086 |
| tms | topems-tms | 8073 |
| unified-core | topems-unified-core | 8000 |
| wms | topems-wms | 8041 |

---

## Frontend Modules

| Directory | Module Name |
|-----------|-------------|
| admin | admin |
| ai | ai |
| aps | aps |
| asset | asset |
| automation | automation |
| bi | bi |
| crm | crm |
| doc | doc |
| ehs | ehs |
| erp | erp |
| finance | finance |
| gis | gis |
| hrm | hrm |
| iam | iam |
| im | im |
| integration | integration |
| lims | lims |
| master | master |
| mes | mes |
| mobile | mobile |
| monitor | monitor |
| notification | notification |
| oa | oa |
| pdm | pdm |
| plugin | plugin |
| pm | pm |
| qms | qms |
| rd | rd |
| report | report |
| scm | scm |
| srm | srm |
| ticket | ticket |
| tms | tms |
| wms | wms |
| workflow | workflow |

---

## 维护

```bash
node scripts/generate-inventory.mjs          # 重新生成
node scripts/generate-inventory.mjs --check   # 校验（pre-commit 钩子用，不一致则 exit 1）
node scripts/generate-inventory.mjs --json    # 按需取汇总数字（不落盘）
```

新增服务（`svc/`）或前端模块（`module-configs/`）后重跑本脚本；增删迁移、增删文档**无需**重跑。
