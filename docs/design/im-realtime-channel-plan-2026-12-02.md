# IM 实时通道方案（D3 / W4-IM）2026-12-02

> 对应遗留清单 D3：`/im/chat` 接真实时通道。当前新消息靠 15s `refetchInterval` 轮询，无 WebSocket/SSE 推送。
> 本方案承接 `docs/design/bff-ws-wiring-decision.md` W4（业务模块 WS 通道，原挂起待业务），在既有 WS 底座上把 `im` 域接入实时推送。
> 状态：**方案设计（待拍板后分批实施）**；本文只做现状核实、选型与落地拆解，不含代码改动。

---

## 一、现状盘点（已核实）

### 1.1 已具备的 WS 底座（无需新建）

| 层 | 现状 | 证据 |
|---|---|---|
| 前端 WS 单例 | `webSocketService` 单连接多频道（JWT/tenant 握手、JSON-RPC 2.0、30s 心跳、指数退避重连、HMAC-SHA256 签名、频道订阅白名单、按 `type` 分发）；通知/看板 hook 已复用 | `apps/web/src/hooks/useWebSocket.ts` |
| 前端 IM hook 骨架 | `useImWebSocket.ts` 已写，路径 `/ws/core/im`、帧 `type: im_message`；但 `enabled=false`（注释「IM WS 未部署，默认关闭」），**未被 ChatPage 接线**；且当前走独立 `useWebSocket` 实例，与单例模式不一致 | `apps/web/src/hooks/useImWebSocket.ts` |
| 后端 WS 网关 | unified-core `ws.rs`：JWT 握手鉴权、租户锚定、Origin 白名单、并发 6 上限、心跳 30s、签名验签；推送原语 `send_to_tenant_user`（定向）、`broadcast_to_tenant_channel`（频道广播）、`broadcast_system`；模块白名单已含 `im` | `svc/unified-core/src/modules/communication/ws.rs` |
| 后端路由 | 固定 `/ws/core/notifications`、**`/ws/core/im`**、`/ws/healthz` + 通用 `/ws/{module}/{feature}`，均复用同一 `websocket_handler` | `svc/unified-core/src/routes/mod.rs:99-113` |
| 事件桥 | `ws_event_bridge.rs`：订阅 Redis Stream，白名单事件类型 → 定向/广播到在线连接；通知事件按 `target_users` 逐条定向，无目标用户则不广播（租户未定禁止广播） | `svc/unified-core/src/modules/communication/ws_event_bridge.rs:310-409` |
| 事件总线 | `shared-event` `EventPublisher`（`publish_event`，失败入 ZSET 重试队列）；`ServiceContext.event_publisher: Option<Arc<EventPublisher>>`，由 `config.enable_events` 开关构造；写路径走 `defer_post_commit` 提交后发布，避免「事件先到、数据后见」乱序 | `lib/shared-event/src/event/event_types.rs`；`lib/shared-bootstrap/src/lib.rs:758,906`；`svc/wms/src/shared/publish.rs` |
| 代理 | nginx `location /ws/` 已透传 `Upgrade`/`Connection: upgrade` + 读超时 60s，注释已预留 `/ws/core/im` | `deploy/nginx/topems.conf:171-179` |
| 路径规范 | 单 TCP 多频道；`im` 模块 feature `messages`/`typing`；频道命名 `im:messages`；每客户端 1 条连接 | `docs/developer/standards/websocket-path-mapping.md:10-55` |

### 1.2 IM 业务现状

- 服务：`svc/communication`（端口 8084，前缀 `/api/communication`）；消息表 `communication.im_messages`，成员表 `communication.im_room_members(tenant_id, room_id, user_id, role, last_read_at, is_muted)`。
- 写路径：`send_message` 纯 SQL 插入 `im_messages` + 更新 `im_rooms.last_message_at`，**未发布任何领域事件**。
- 服务事件开关：`enable_events: false`，Cargo.toml **未依赖** `shared-event`，State 未注入 `EventPublisher`。
- 前端页面：`ChatPage.tsx` 纯 react-query；`messagesQuery` `refetchInterval: 15000`；选中房间 `activeRoomId`；发送走 `sendMutation`。
- 前端 API：`apps/web/src/api/im/index.ts`，`imApi.listChatMessages / createChatMessage / getChatRoomMembers` 等；类型 `ChatMessage{id, chat_id, sender_id, sender_name, message_type, content, file_url?, file_name?, created_at, is_read}`。

### 1.3 表结构事实（契约边界，已核实）

`im_messages` 实际列：`id, tenant_id, room_id, sender_id, sender_name, content, message_type, is_pinned, created_at, updated_at, deleted_at`。

- **无** `file_url/file_name` 列；前端类型里的文件字段为预留，后端未落库。
- **无** `is_read` 落库列在消息表（已读状态在成员表 `last_read_at`）。
- 后端 `message_json` 下发 `room_id`，前端 `ChatMessage.chat_id`；后端同时给 `type` 与 `message_type`。此映射页面现有 `loadMessages` 已做归一化，WS 增量须复用同一归一化函数，不另起一套。

---

## 二、缺口清单

| # | 层 | 缺口 |
|---|---|---|
| G1 | 事件类型 | `EventType` 无 IM 变体；无 `ImMessageSentPayload` 结构 |
| G2 | 生产端 | communication 未启用事件总线（`enable_events:false`、无 `shared-event` 依赖、State 无 publisher）；`send_message` 提交后未发布事件 |
| G3 | 桥接 | `BRIDGE_STREAM_EVENT_TYPES` 未登记 IM；`handle_event` 无 IM 分支；频道/数据帧白名单未含 IM |
| G4 | 推送目标 | 房间成员 ID 需由生产端查 `im_room_members` 随事件下发；桥接层不跨库反查成员 |
| G5 | 前端接线 | ChatPage 未接 WS，仍 15s 轮询；`useImWebSocket` 需从独立实例改造为复用单例；缺消息增量合并、发送回执去重、重连补偿 |
| G6 | 字段契约 | WS 帧字段须与 `message_json` 对齐；`room_id/chat_id`、`type/message_type` 映射复用既有归一化 |

---

## 三、选型决策

### 3.1 传输：复用既有 WebSocket，不引入 SSE

- **结论**：IM 走既有 unified-core WS Hub（`/ws/core/im`，频道 `im:messages`）。
- 理由：底座（鉴权/心跳/重连/签名/桥接/代理放行/模块白名单）已在线；通知域已跑通同款链路；WS 为双向，二期 typing、已读回执、撤回等上行消息可复用同一连接。SSE 需另建通道且只出不进，无收益。

### 3.2 推送粒度：定向到房间成员（`send_to_tenant_user`），不做房间频道订阅

- **结论**：事件携带 `target_user_ids`（房间成员），桥接逐条定向；不引入「订阅房间频道」的服务端订阅态。
- 理由：既有桥接模型按用户定向/租户频道广播；IM 权限边界 = 房间成员，定向最贴合、无需在 WS 连接上维护房间订阅关系；成员名单由生产端在写消息时算好，桥接不跨库。
- **扇出上限**：大群成员逐条 fan-out 成本需观察；成员数超阈值（建议 50）时二期再评估房间频道批量下发，本期先定向。

### 3.3 前端连接：复用 `webSocketService` 单例，取消独立连接

- **结论**：IM 与通知/看板共用一条 WS；ChatPage 通过单例 `subscribeChannel('im:messages')` + `subscribe('im_message', handler)` 接入。
- 理由：规范要求每客户端 1 条连接（上限 6/token、32 频道）；`useImWebSocket.ts` 当前独立 `useWebSocket` 实例与该原则冲突，改造为单例封装（保留 hook 对外 API：`isConnected / onMessage / reconnect`）。

### 3.4 投递语义：WS 只做实时加速，不保证送达

- 离线/断线/重连期间的消息，**靠拉取补偿**（重连后 `refetch` 一次当前房间 + 房间列表未读数）；WS 帧不做持久化与重放。事件发布失败走既有 ZSET 重试队列，不阻塞写消息主路径。

---

## 四、目标链路与帧契约

### 4.1 链路

```
communication:8084 写消息(im_messages 提交后)
   └─ publish ImMessageSent 事件 (Redis Stream)
        └─ unified-core WsEventBridge 消费（白名单命中）
             └─ 按 target_user_ids 定向 send_to_tenant_user
                  └─ 前端 webSocketService 单例 → im:messages 频道
                       └─ ChatPage 增量合并到当前房间
```

### 4.2 事件契约（shared-event 新增）

```rust
EventType::ImMessageSent

pub struct ImMessageSentPayload {
    pub tenant_id: Uuid,
    pub room_id: Uuid,
    pub message_id: Uuid,
    pub sender_id: Option<Uuid>,
    pub sender_name: Option<String>,
    pub content: String,
    pub message_type: String,
    pub created_at: DateTime<Utc>,
    /// 房间成员（含发送人本人）；桥接据此定向，不跨库反查
    pub target_user_ids: Vec<Uuid>,
}
```

- 租户上下文：`tenant_id` 由生产端写入（既有 `require_event_tenant` 口径）；缺失则桥接拒收、不广播。
- 不含文件字段（表无此列）；不含 `is_read`（已读走成员表 `last_read_at`，二期再推未读数）。

### 4.3 WS 出站帧（unified-core → 前端）

```json
{
  "type": "im_message",
  "payload": {
    "id": "<message_id>",
    "room_id": "<room_id>",
    "sender_id": "<uuid|null>",
    "sender_name": "<string|null>",
    "content": "<string>",
    "message_type": "text|...",
    "created_at": "<rfc3339>",
    "is_pinned": false
  }
}
```

- 频道：`im:messages`；数据帧字段走白名单（对齐 1.3 实际列），不透传 `target_user_ids/tenant_id` 等内部字段。
- 前端合并时按既有归一化把 `room_id → chat_id`、`type/message_type` 对齐到 `ChatMessage`。

---

## 五、分批落地计划

### 批次 1 · 后端生产端（communication）

1. `svc/communication/Cargo.toml` 增加 `topems-shared-event` 依赖（版本对齐 wms/lims 现有口径）。
2. main.rs：`enable_events: true`；State 增加 `event_publisher: Option<Arc<EventPublisher>>`（仿 wms `event_publisher: ctx.event_publisher.clone()`）。
3. shared-event：新增 `EventType::ImMessageSent` 变体 + `ImMessageSentPayload` + serde roundtrip 单测（对齐既有 payload 测试风格）。
4. `im_service::send_message`：消息与 `last_message_at` 提交后，查 `im_room_members` 取成员 `user_id` 列表，经 `defer_post_commit` 发布 `ImMessageSent`；发布失败 `tracing::warn!` 并入重试队列，不回滚写库。
5. 验收：本地起 communication + core，发一条消息，Redis Stream 出现 `ImMessageSent`，payload 成员列表与成员表一致；写库主路径不受事件失败影响。

### 批次 2 · 后端桥接（unified-core）

1. `ws_event_bridge.rs`：`BRIDGE_STREAM_EVENT_TYPES` 登记 `ImMessageSent`；`handle_event` 新增 IM 分支——取租户（缺失拒收），按 `target_user_ids` 逐条 `send_to_tenant_user`，帧 `type: im_message`，字段经白名单 `pick`。
2. 频道白名单 / 数据帧白名单补 IM 字段；补桥接单测（定向命中成员、非成员不收、缺租户丢弃、字段白名单不透传内部字段）。
3. 验收：两个成员在线，其一发消息，仅房间成员收到 `im_message`；离线成员不收；非成员连接无该帧。

### 批次 3 · 前端接线（web）

1. 改造 `useImWebSocket.ts`：基于 `webSocketService` 单例（移除独立 `new WebSocket`），对外保留 `{ isConnected, onMessage, reconnect }`；`subscribeChannel('im:messages')`、`subscribe('im_message', handler)`。
2. `ChatPage.tsx`：
   - 选中房间时接 hook；`im_message` 帧按 `chat_id` 路由：命中当前 `activeRoomId` 则追加到消息列表，否则只刷新房间列表未读/排序（未读数本期可先靠房间列表 refetch）。
   - 去重：按 `message_id` 幂等追加；自己发送的消息（乐观更新已有临时 id/服务端 id）避免被回环帧重复插入。
   - 重连补偿：`onReconnect`/连接恢复后对当前房间 `invalidateMessages` 拉取一次；断线期间回退轮询，连接成功后拉长或停掉 15s 轮询。
3. 归一化复用现有 `loadMessages` 的字段映射，不新增第二套类型转换。
4. 验收：双标签/双账号互发实时到达；刷新/断线重连后消息补齐；发送者不重复看到自己的消息。

### 批次 4 · 联调与收口

1. 端到端联调：在线收发、跨标签、跨设备、断线重连、大房间定向。
2. 回归：typecheck、master/im 相关 vitest、i18n/vocab/service-map 门禁；后端 `cargo check` + 相关单测。
3. 文档回填：遗留清单 D3 状态、tracker 变更日志、WS 路径规范 IM 行落地说明。

---

## 六、鉴权与安全边界

- 握手鉴权沿用既有 JWT + 租户锚定 + Origin 白名单 + HMAC 签名，不新增安全面。
- 定向仅限事件 `target_user_ids`（房间成员）；桥接不按房间名做开放订阅；非成员不会收到该房间帧。
- 租户隔离：事件缺 `tenant_id` 拒收；桥接定向以 `(tenant, user_id)` 为键。
- 帧大小受既有 64KB 上限约束；长文本/文件走 HTTP REST，WS 只通知「有新消息」。

## 七、风险、降级与补偿

| 风险 | 处置 |
|---|---|
| WS 不可用/被代理降级 | 保留轮询作为兜底：连接断开回退 15s，恢复后降频；不删除 `refetchInterval` 逻辑 |
| 事件乱序/丢失 | 提交后发布（defer_post_commit）；WS 不保证送达，重连后拉取补偿；失败入重试队列 |
| 大群 fan-out 放大 | 本期定向逐条；成员数阈值观察，超量二期改房间频道批量下发 |
| 事件重复投递 | 前端按 `message_id` 幂等；后端事件幂等键 = `message_id` |
| 字段漂移 | 出站帧白名单字段对齐 `message_json`；表结构变更须同步帧契约与前端归一化 |

## 八、不在本期范围（二期）

- 文件消息（`file_url/file_name` 落库 + 上传 + WS 通知）。
- typing 指示、已读回执/未读数上行与推送、撤回/编辑实时同步。
- 在线状态回写：`/im/online-status/{id}` 目前为占位；连接上下线事件回写成员在线态二期评估。
- 大群房间频道批量下发与扇出频控。

## 九、验收清单

- [ ] `ImMessageSent` 事件入 Stream，payload 成员与成员表一致，缺租户被拒
- [ ] 仅房间成员在线连接收到 `im_message`，非成员/跨租户不收
- [ ] 前端单例一条连接；当前房间实时追加、按 id 去重、自己消息不回环重复
- [ ] 断线重连后消息补齐；WS 断开时轮询兜底生效
- [ ] typecheck / 前端相关 vitest / 后端单测 / 既有门禁全绿
