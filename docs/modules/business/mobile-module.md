# Mobile 模块技术文档

> 文档状态：2026-11-07 新增（W6-B 批次 1）
> 代码入口：[svc/mobile/src/main.rs](../../../svc/mobile/src/main.rs)、[svc/mobile/src/shared/mod.rs](../../../svc/mobile/src/shared/mod.rs)
> API 参考：[docs/api/API_MOBILE.md](../../api/API_MOBILE.md)

## 1. 概述

Mobile 为原生移动端（Expo/React Native）提供精简 API：登录、工作台、审批、扫码、离线同步、设备推送、考勤、OA（公告/会议/任务）、库存/质量/生产只读查询。独立服务端口 **8070**，业务前缀 `/api/mobile`。

## 2. 中间件链与模块门

`svc/mobile/src/main.rs#L117-L132` 的实际执行顺序：

```
auth（验 JWT 注入 Claims）
→ require_mobile_write（非 GET/HEAD/OPTIONS 需要 mobile:admin）
→ require_module_access("mobile")（模块门）
→ tenant_middleware
→ rls_middleware
→ request_context_middleware
```

- 模块门与 BFF 侧 `svc/server/src/modules/mobile_real_module.rs` 保持同一口径：`require_module_access("mobile")`。
- 个人只读接口（审批列表、工作台、任务、公告等）对持有 `mobile:read` 的登录用户开放；写操作（审批提交、设备控制、离线同步、上传）必须持有 `mobile:admin`。
- 该设计保留「模块门放宽到只读、写操作独立动作门」的既有安全效果，避免 `mobile:read` 角色绕过写保护。

## 3. 主要端点（相对 `/api/mobile`）

| 分组 | 端点 |
|---|---|
| 认证 | `POST /auth/login`、`POST /auth/refresh`、`POST /auth/logout` |
| 工作台/统计 | `GET /workbench`、`GET /stats/dashboard`、`GET /stats/patrol`、`GET /stats/task`、`GET /dashboard/stats`、`GET /dashboard/kpis` |
| 审批 | `GET /approvals`、`GET /approvals/{id}`、`GET /approval/tasks` |
| 扫码/离线 | `POST /scan/barcode`、`POST /scan/qrcode`、`POST /scan/image-ocr`、`POST /offline/sync`、`POST /offline/sync-data`、`GET /offline/status` |
| 设备/推送 | `POST /devices/register`、`PUT /devices/token`、`GET /push/devices`、`GET /device`、`GET /device/stats` |
| 考勤 | `POST /attendance/check-in`、`POST /attendance/check-out` |
| OA | `GET /announcements`、`GET /announcements/{id}`、`GET /oa/stats`、`GET /task`、`POST /task`、`GET /task/my`、`GET /task/pending`、`GET /task/overdue`、`POST /task/{id}/complete`、`POST /task/{id}/reopen` |
| 会议 | `POST /meetings/{id}/join`、`POST /meetings/{id}/leave` |
| 业务只读 | `GET /inventory/items`、`GET /inventory/scan`、`GET /quality/tasks`、`GET /quality/tasks/{id}`、`GET /production/equipment` |
| 媒体 | `POST /user/avatar`、`POST /photos/upload`、`GET /photos`、`GET /media/photos|audio|video` |
| 用户/通知 | `GET /user`、`GET /user/{id}`、`GET /user/settings`、`PUT /user/{id}/status`、`GET /user/permissions`、`GET /notifications` |

## 4. 数据表（schema `mobile`）

`mobile.documents`、`mobile.push_config`、`mobile.shortcuts`、`mobile.oa_announcements`、`mobile.oa_announcement_reads`、`mobile.oa_calendar_events`、`mobile.oa_meetings`、`mobile.oa_tasks`。

## 5. 已知约束

- 本模块曾完成「全量降级 + 移动端假数据清理」（见 `docs/audit/P3-27_mobile全量降级与移动端假数据清理_批36_执行记录_2026-11-07.md`），下游服务不可达时返回 503 友好提示，不得回退到伪造数据。
- 契约冒烟中的占位 id 类 WARN 属已知项，不作为失败判据。
