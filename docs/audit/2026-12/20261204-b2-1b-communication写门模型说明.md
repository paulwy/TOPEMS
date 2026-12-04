# B2-1b communication 写门模型说明（2026-12-04）

## 结论

communication **不套** `require_scope_write`，保留现有的 `communication:admin` +
`admin_only(...)` 模型。改为加一条棘轮 `svc/communication/src/admin_gate_ratchet.rs`
锁住「管理类写动词必须挂门」。

## 为什么不能照抄其它服务

其它 19 个服务的写门回答的是「谁能写哪个资源域」。communication 的写操作绝大多数
是**用户操作自己的数据**：

- 标记自己的通知已读 / 归档 / 删除
- 改自己的通知偏好（免打扰、静默时段）
- 发自己的邮件、删自己的邮件、标记已读
- 发自己所在房间的消息、加自己的联系人、建自己的联系人分组

若按资源域给 `communication:notification:update` 这类码，普通用户在「标记自己的通知
已读」上就会 403——这是实质性功能削减，与 B2-1b「零削减」原则冲突。

而真正跨用户/全局的操作是少数：群发、主动推送、代他人建通知、通知模板、推送渠道
（含凭据）、归档策略与归档任务、批量重发历史邮件、地理围栏。这些已经用
`admin_only(...)` 挂在 MethodRouter 粒度上，同一路径的读写可分别归类
（如 `/notification/notifications` 的 GET 是个人、POST 是管理）。

## 棘轮守的是什么

`admin_gate_ratchet.rs` 维护一张 (动词, 路径) 表，逐条断言该动词被某个
`admin_only(...)` 区间包住；表里列了但源码里找不到对应路由也会失败（防止表腐化）。

覆盖的 16 条管理类写路由：`/notify/send`、`/notify/broadcast`、
`POST /notification/notifications`、模板 3 条、渠道 4 条、归档策略 2 条、
`/mail/emails/resend`、地理围栏 3 条。

## 已切子域写门的服务（19 个）

qms、crm、scm、srm、wms、pm、tms、pdm、rd、hrm、lims、ehs、mes、erp、ticket、
finance、master-data、integration，以及本服务的等效替代（admin_only 棘轮）。

## 尚未处理

analytics、ai、gis、search、monitor、plugin-registry、portal、mobile、server、
unified-core。
