# IM 实时通道方案（D3 / W4-IM）2026-12-02

> 对应遗留清单 D3：`/im/chat` 接真实时通道。当前新消息靠 15s `refetchInterval` 轮询，无 WebSocket/SSE 推送。
> 本方案承接 `docs/design/bff-ws-wiring-decision.md` W4（业务模块 WS 通道，原挂起待业务），在既有 WS 底座上把 `im` 域接入实时推送。
> 状态：**批次 1–4 已落地并推送 origin/main**（2026-12-02）；代码/单测/门禁证据见 §九 验收清单。**本机 scratch 库端到端联调已通过**（`scripts/dev/im-e2e/`，17 项断言：双通道收发、非成员拒订 4003、已读回执同步、断线重连重订 + 基线补发、出站帧脱敏）。**真机浏览器二次复测（2026-12-02 午，§9.x-2）已打通实时推送**：首轮复核定位的两处前端握手缺口（单例未注入 token、超管 `tenant_id` query 键名不一致）已修复并补 5 例单测；A/B 双标签握手鉴权通过、订阅房间频道，双向消息实时到达、刷新重连无重复。联调另需将与后端 `JWT_SECRET` 一致的 `VITE_WS_SIGNING_SECRET` 注入前端进程（环境项，非代码缺陷）。未读角标与增量扣减归二期（见 §八）。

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
| 路径规范 | 单 TCP 多频道；`im` 模块 feature `messages`/`typing`；本方案资源级频道 `im:room:{room_id}`；每客户端 1 条连接 | `docs/developer/standards/websocket-path-mapping.md:10-55` |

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
| G1 | 事件类型 | `EventType` 无 IM 变体；无 `ImMessageEventPayload` 结构 |
| G2 | 生产端 | communication 未启用事件总线（`enable_events:false`、无 `shared-event` 依赖、State 无 publisher）；`send_message` 提交后未发布事件 |
| G3 | 网关/桥接 | `BRIDGE_STREAM_EVENT_TYPES` 未登记 IM；`handle_event` 无 IM 分支；`normalize_channel` 仅固定裸名白名单、不支持 `im:room:{uuid}` 参数化频道；`subscribe` 无资源归属鉴权钩子；数据帧白名单未含 IM |
| G4 | 订阅鉴权 | 房间成员身份校验落点未定义：unified-core `search_path=public` 不直连 communication 成员表，需补授权回调（或成员投影）闭环非成员拒订 |
| G5 | 前端接线 | ChatPage 未接 WS，仍 15s 轮询；`useImWebSocket` 需从独立实例改造为复用单例；缺进/出房订阅生命周期、消息增量合并、回环去重、重连重建订阅与补偿、未读增量 |
| G6 | 字段契约 | WS 帧字段须与 `message_json` 对齐；`room_id/chat_id`、`type/message_type` 映射复用既有归一化 |

---

## 三、选型决策（按一步到位 / 通用 / 性能定稿）

> 定稿原则：架构按终态一次落位，避免二期返工；模型可复用到工单/审批/订单等资源级实时场景；连接数、扇出成本、常态请求量最优。

### 3.1 传输：复用既有 WebSocket，不引入 SSE

- **结论**：IM 走既有 unified-core WS Hub（`/ws/core/im`），单 TCP 多频道。
- 理由：底座（鉴权/心跳/重连/签名/桥接/代理放行/模块白名单）已在线；通知域已跑通同款链路；WS 为双向，已读回执/typing/撤回等上行可复用同一连接。SSE 只出不进、需另建通道，无收益。

### 3.2 推送粒度：资源级房间频道订阅（终态），定向仅作兜底特例

- **结论**：以房间为资源建频道 `im:room:{room_id}`；前端进活跃房间订阅、离开退订；桥接把消息事件**广播到房间频道**，只有订阅了该房间的在线连接收到。`send_to_tenant_user` 定向保留给系统通知等单点兜底，不作为 IM 主路径。
- **现状基础（已核实）**：网关已有完整「连接 × 频道」注册表（`ChannelMap {tenant}:{channel} → 连接 key 集合`）、`subscribe_to_channel / unsubscribe_from_channel / get_channel_subscribers`、断线自动清理；缺的只是参数化频道白名单与资源鉴权钩子，不是订阅态从零新建。
- **三原则对照**：
  - *一步到位*：终态必然是多房间 + 房间级隔离推送 + 已读/未读上行；一期若只做逐条定向，二期切频道要动网关订阅模型、前端订阅生命周期、桥接路由，属返工。
  - *通用*：`{module}:{resource_type}:{resource_id}` 是通用原语，工单/审批单/订单/库存预警后续直接复用同一订阅模型。
  - *性能*：频道广播 O(在线订阅者)，避免每条消息后端查成员名单随事件下发、桥接逐条 fan-out；大群/多关注者场景成本随房间数而非成员数增长。
- **订阅鉴权（已定稿 · 路径 A：内部授权回调）**：当前 `subscribe` 只做固定频道白名单 + 32 频道配额，无资源归属校验；且 unified-core `search_path=public`、不直连 communication schema。房间频道在网关侧闭环鉴权（非成员拒订，4003）：
  - **回调方式**：subscribe 命中 `im:room:{id}` 时，unified-core 经既有内部 `ServiceClient`（reqwest，支持 bearer/api-key 与多端点负载均衡）调 communication 校验成员身份；鉴权收口在网关。
  - **回调端点**：communication 新增内部只读端点 `GET /internal/im/rooms/{room_id}/access?user_id=<uuid>`，响应 `{ "member": bool, "role": Option<String> }`；以 `im_room_members` 为准，不把成员列表透传给网关。
  - **内部鉴权**：回调走 service bearer/api-key（既有 `with_bearer_token/with_api_key`）+ `X-Tenant-ID` 头，不复用终端用户 JWT。
  - **缓存**：成员身份短 TTL 缓存（建议 30–60s，键 `(tenant, room_id, user_id)`）；成员 add/remove 后短 TTL 自然过期，必要时主动失效。
  - **失败降级**：回调超时 / 5xx / 解析失败 → **拒绝订阅**（保守，不收消息），记 `warn!`；不默认放行。
  - **B · 成员只读投影**（二期优化，不在一期）：仿 B1/F-37 投影把成员表落到 core 可读 schema，去掉同步往返；成员量/延迟敏感时再迁。C（事件成员名单 + 频道传输，网关不闭环鉴权）**不采用**。
- **订阅纪律**：前端只订阅当前活跃房间（切房退旧订新）；频道数控制在 32 配额内；断线重连后按当前房间重建订阅（重建时重新走鉴权回调）。

### 3.3 前端连接：复用 `webSocketService` 单例，取消独立连接

- **结论**：IM 与通知/看板共用一条 WS；ChatPage 通过单例订阅 `im:room:{room_id}` 频道、按 `im_message` 类型分发。
- 理由：规范要求每客户端 1 条连接（上限 6/token、32 频道）；`useImWebSocket.ts` 当前独立 `useWebSocket` 实例与该原则冲突，改造为单例封装（保留 hook 对外 API：`isConnected / onMessage / reconnect`）。

### 3.4 投递语义：WS 只做实时加速，不保证送达

- 离线/断线/重连期间的消息，**靠拉取补偿**（重连后 `refetch` 当前房间 + 房间列表未读基线）；WS 帧不做持久化与重放。事件发布失败走既有 ZSET 重试队列，不阻塞写消息主路径。

### 3.5 轮询与未读数口径

- **常态去掉消息 15s 轮询**：消息列表以 WS 增量 + 重连拉取补偿为准；仅 WS 断连期间回退低频拉取，恢复后撤销。
- **未读数口径（落地调整）**：一期只落地已读回执回写（`last_read_at` + `op=read` 广播）；**未读角标、房间列表未读增量与回执扣减留二期**（当前聊天侧无未读计数 UI，非当前房间消息仅刷新房间列表排序）。二期实现时走「进入/重连拉基线 + 消息事件增量 + 已读回执扣减」。

---

## 四、目标链路与帧契约

### 4.1 链路

```
communication:8084 写消息(im_messages 提交后)
   └─ publish ImMessageEvent(op=sent) 事件 (Redis Stream)
        └─ unified-core WsEventBridge 消费（白名单命中）
             └─ 按 room_id 广播到房间频道 im:room:{room_id}
                  └─ 前端 webSocketService 单例（已订阅该房间）收到 im_message
                       └─ ChatPage 增量合并到当前房间
```

- 订阅关系在网关侧维护（连接 × 房间频道）；事件只带房间标识与消息体，**不带成员名单**，不做逐条定向。
- 鉴权闭环：订阅 `im:room:{id}` 时网关按 3.2 选定路径校验成员身份，非成员拒订。

### 4.2 事件契约（shared-event 新增）

一步到位定义 IM 事件族（单类型 + `op`），后续编辑/删除/已读复用同一事件与桥接分支，不再扩事件类型。

```rust
EventType::ImMessageEvent

pub struct ImMessageEventPayload {
    pub tenant_id: Uuid,
    /// sent | updated | deleted | read
    pub op: String,
    pub room_id: Uuid,
    pub message_id: Uuid,
    pub sender_id: Option<Uuid>,
    pub sender_name: Option<String>,
    pub content: String,
    pub message_type: String,
    pub created_at: DateTime<Utc>,
    /// op=read 时的阅读人；其余 op 为空
    pub reader_id: Option<Uuid>,
}
```

- 租户上下文：`tenant_id` 由生产端写入（既有 `require_event_tenant` 口径）；缺失则桥接拒收、不广播。
- 不含文件字段（表无此列）；`is_read` 不落消息表，已读走成员表 `last_read_at` + `op=read` 事件。

### 4.3 WS 出站帧（unified-core → 前端）

```json
{
  "type": "im_message",
  "payload": {
    "op": "sent",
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

- 频道：`im:room:{room_id}`；数据帧字段走白名单（对齐 1.3 实际列），不透传 `tenant_id` 等内部字段。
- 前端合并时按既有归一化把 `room_id → chat_id`、`type/message_type` 对齐到 `ChatMessage`；按 `message_id` 幂等追加。

---

## 五、分批落地计划

### 批次 1 · 后端生产端（communication）

1. `svc/communication/Cargo.toml` 增加 `topems-shared-event` 依赖（版本对齐 wms/lims 现有口径）。
2. main.rs：`enable_events: true`；State 增加 `event_publisher: Option<Arc<EventPublisher>>`（仿 wms `event_publisher: ctx.event_publisher.clone()`）。
3. shared-event：新增 `EventType::ImMessageEvent` 变体 + `ImMessageEventPayload`（含 `op`）+ serde roundtrip 单测（对齐既有 payload 测试风格）。
4. `im_service::send_message`：消息与 `last_message_at` 提交后，经 `defer_post_commit` 发布 `op=sent` 事件（只带房间/消息标识，不带成员名单）；发布失败 `tracing::warn!` 并入重试队列，不回滚写库。
5. 内部访问校验端点：新增 `GET /internal/im/rooms/{room_id}/access?user_id=<uuid>`，响应 `{ "member": bool, "role": Option<String> }`，以 `im_room_members` 为准；挂内部路由前缀、走 service token/api-key 鉴权（不复用终端用户 JWT），不向终端用户暴露。
6. 验收：本地起 communication + core，发一条消息，Redis Stream 出现 `ImMessageEvent(op=sent)`，房间/消息字段齐全；访问端点对成员返回 `member=true`、非成员 `false`；写库主路径不受事件失败影响。

### 批次 2 · 网关订阅态 + 桥接（unified-core）

1. 参数化频道白名单：`normalize_channel` 放开 `im:room:{uuid}` 前缀（UUID 格式校验、长度上限、拒绝额外分隔符）；保留固定裸名频道不变。
2. 订阅鉴权钩子（路径 A）：`subscribe` 命中 `im:room:` 时，经既有内部 `ServiceClient` 调 communication 访问校验端点，按 `(tenant, room_id, user_id)` 短 TTL 缓存成员身份；非成员/回调失败均拒订（4003，保守不放行）。
3. `ws_event_bridge.rs`：`BRIDGE_STREAM_EVENT_TYPES` 登记 `ImMessageEvent`；`handle_event` 新增 IM 分支——取租户（缺失拒收），按 `room_id` `broadcast_to_tenant_channel` 到 `im:room:{room_id}`，帧 `type: im_message`，字段经白名单 `pick`。
4. 单测：成员可订、非成员拒订、回调超时/5xx 拒订、缺租户丢弃、广播仅到订阅该房间的连接、字段白名单不透传内部字段、断线订阅自动清理、缓存命中与过期。
5. 验收：两个成员在线订阅同一房间，其一发消息，两者都收到；非成员连接订阅被拒、收不到帧；回调故障时新订被拒；离线成员不占用推送。

### 批次 3 · 前端接线（web）

1. 改造 `useImWebSocket.ts`：基于 `webSocketService` 单例（移除独立 `new WebSocket`），对外保留 `{ isConnected, onMessage, reconnect }`。
2. `ChatPage.tsx` 订阅生命周期：进入/切换 `activeRoomId` 时 `subscribeChannel('im:room:{id}')`，离开/切房 `unsubscribe`；重连后按当前房间重建订阅。
3. 消息合并：`im_message` 帧按 `chat_id` 路由，命中当前房间则追加；按 `message_id` 幂等；自己发送的消息（乐观更新已有临时 id/服务端 id）避免被回环帧重复插入。
4. 未读增量：非当前房间消息只更新房间列表未读/排序；进入房间或重连拉未读基线。
5. 补偿与降级：连接恢复后对当前房间 `invalidateMessages` 拉取一次；常态撤掉 15s 消息轮询，仅 WS 断连期间回退低频拉取。
6. 归一化复用现有 `loadMessages` 的字段映射，不新增第二套类型转换。
7. 验收：双标签/双账号互发实时到达；切房只收当前房间；刷新/断线重连后消息与订阅补齐；发送者不重复看到自己的消息。

### 批次 4 · 上行回执与收口

1. 已读回执：前端 `mark_read` 经 WS 上行（或既有 HTTP 标记后发 `op=read` 事件），回写成员表 `last_read_at`，广播到房间频道扣减未读。
2. typing：预留帧类型与 method，本期不强制实装。
3. 端到端联调：在线收发、跨标签、跨设备、断线重连、多房间切换、已读回执同步。
4. 回归：typecheck、im 相关 vitest、i18n/vocab/service-map 门禁；后端 `cargo check` + 相关单测。
5. 文档回填：遗留清单 D3 状态、tracker 变更日志、WS 路径规范 IM 频道落地说明。

---

## 六、鉴权与安全边界

- 握手鉴权沿用既有 JWT + 租户锚定 + Origin 白名单 + HMAC 签名，不新增安全面。
- 房间频道订阅在网关侧闭环鉴权（**路径 A 内部回调，已定稿**）：core 经 service token/api-key 调 communication 访问端点校验成员；仅房间成员可订 `im:room:{id}`，非成员拒订且收不到帧；回调超时/故障按保守策略拒订；二期成员量/延迟敏感时可转成员投影 B。
- 租户隔离：事件缺 `tenant_id` 拒收；频道键带租户前缀 `{tenant}:im:room:{id}`，跨租户不可见。
- 帧大小受既有 64KB 上限约束；长文本/文件走 HTTP REST，WS 只通知「有新消息」。

## 七、风险、降级与补偿

| 风险 | 处置 |
|---|---|
| WS 不可用/被代理降级 | 断连期间回退低频拉取，恢复后撤销；不删除拉取补偿路径 |
| 事件乱序/丢失 | 提交后发布（defer_post_commit）；WS 不保证送达，重连后拉取补偿；失败入重试队列 |
| 订阅鉴权回调延迟/故障 | 订阅失败按未订阅处理（保守降级，不收消息）；鉴权结果短 TTL 缓存；回调不可用时拒绝新订 |
| 事件重复投递 | 前端按 `message_id` 幂等；后端事件幂等键 = `message_id` |
| 频道数超限 | 只订当前活跃房间，切房退旧；守住 32 频道/连接配额 |
| 字段漂移 | 出站帧白名单字段对齐 `message_json`；表结构变更须同步帧契约与前端归一化 |

## 八、不在本期范围（二期）

- 文件消息（`file_url/file_name` 落库 + 上传 + WS 通知）。
- 未读角标与未读数：房间列表/会话未读计数、消息事件增量累加、`op=read` 回执扣减、进入/重连拉未读基线（一期仅回写 `last_read_at` 并广播 `op=read`，无计数 UI）。
- typing 指示实装（帧类型一期预留）、撤回/编辑的实时同步（`op=updated/deleted` 事件通路已留，前端交互二期接）。
- 在线状态回写：`/im/online-status/{id}` 目前为占位；连接上下线事件回写成员在线态二期评估。
- 鉴权路径 A→B 迁移（成员只读投影）、大群扇出频控与批量下发优化。

## 九、验收清单

> 状态口径：**✅** 代码 + 单测/门禁证据已覆盖（静态可证）；**🟡** 代码已落地，待本机 Redis/DB 环境端到端实跑确认；**⬜** 二期范围，本期未做。

- [✅] `ImMessageEvent(op=sent)` 入 Stream，房间/消息字段齐全，缺租户被拒。生产端 `send_message` 提交后发布、桥接缺租户/合法 room_id 拒收已有单测；本机联调实测 Stream 出现 `op=sent` 条目且成员侧收到 `im_message` 帧。
- [✅] 成员可订阅 `im:room:{id}`，非成员拒订（4003）；仅订阅该房间的在线连接收到 `im_message`，跨租户/非成员不收。网关鉴权钩子（HTTP 回调 + 60s 缓存，故障保守拒订）与解析/隔离单测就位；本机联调实测 A/B 成员订阅成功、C 非成员 4003 拒订、B 实时收到 A 的 sent 帧。
- [✅] 前端单例一条连接；进/出房订阅同步，当前房间实时追加、按 `message_id` 去重、自己消息不回环重复。`useImWebSocket` 复用 `webSocketService`、订阅生命周期/幂等合并/回环去重已落地，typecheck/eslint/通知组件测试绿；静态复核确认切房退订旧频道、订阅新频道，非当前房间帧只刷新房间列表不并入消息流。**真机复核（§9.x-2）**：缺口 1/2 已修复（单例 `getWsUrl` 回退 localStorage token、超管租户 `current_tenant_id` 回落 `tenant_id`）；二次复测 A/B 握手带 token+租户鉴权通过并订阅房间频道，双标签 `REAL-A-B-003`/`REAL-B-A-003` 双向实时到达，自身/对方对齐、按 `message_id` 单份并入无回环重复。
- [✅] 断线重连后订阅重建 + 消息补齐；WS 断开时低频拉取兜底生效，常态无 15s 消息轮询。重连补偿拉基线、断连回退 15s 轮询已落地；本机联调实测 B 断开重连后重订成功，REST 拉历史基线命中此前消息；前端断连轮询回退路径经静态复核确认（在线撤轮询、`isConnected=false` 回退 15s）。**真机复核（§9.x-2）**：B 刷新重连后 11 条历史完整、无重复、正序正确；握手/订阅在缺口修复后复测打通，重连后订阅重建与基线补齐成立。
- [✅] 已读回执（`op=read`）回写成员表 `last_read_at` 并广播到房间频道；前端进入/切换房间上报已读。**⬜** 未读计数扣减、未读角标、事件增量累加与基线拉取归二期（见 §八）。
- [✅] typecheck / 前端相关 vitest / 后端单测 / 既有门禁本轮跑绿：communication/unified-core `cargo check`+clippy(`-D warnings`)+fmt 0 告警；web typecheck/eslint 0 错误、通知组件 21 测试通过、**ChatPage 组件测试 9 例通过**（既有房间列表/默认选中正序/切房/搜索防抖/发送 4 例修复转绿；新增 WS 帧并入当前房间、同 `message_id` 幂等去重、非当前房间帧过滤、`op=read` 不落气泡、`onOpen` 边沿失效当前房间基线 5 例；测试按项目组件范式桩化 react-query，断言事件路由与合并/去重 updater，真实 cache 渲染并入不在桩覆盖范围）；i18n/vocab/manifest 门禁 PASS。既有基线红（openapi 通知/mail 路径断言、service-map 漂移、contract-gate/perm-matrix 缺口）非本轮引入，未在本期收口。

### 联调覆盖与剩余实跑项

本机 scratch 库（`topems_im_test`）已实跑通过（脚本 `scripts/dev/im-e2e/ws-e2e.mjs`，17/17）：

- ✅ 双成员在线订阅同一房间，其一发消息另一成员实时收到 `op=sent` 帧；非成员连接订阅 4003 拒订、收不到帧。
- ✅ 已读回执同步：一方 POST `/read` 后，同房间其他成员收到 `op=read` 帧；出站帧不透传 `tenant_id`/`reader_id`。
- ✅ 断线重连：断开后重连并重订成功，REST 拉历史基线补发此前消息。

前端代码层静态复核（`useImWebSocket.ts` / `useWebSocket.ts` / `ChatPage.tsx`）已确认接线正确：

- ✅ 自身消息回环去重：`ChatPage.mergeIntoMessages` 按 `message_id` 幂等合并，重复帧（含自己发出消息的回环帧）不重复插入。
- ✅ 多房间过滤：`handleImMessage` 比对 `room_id` 与当前活跃房间，非当前房间帧只刷新房间列表、不并入消息流；切房由 `subscribeRoom` 退订旧频道、订阅新频道。
- ✅ 重连补偿：单例 `onopen` 走 `resubscribeAll` 补发已订频道；连接边沿触发 `onOpen` 回调 invalidate 当前房间基线。
- ✅ 断连轮询回退：在线时不轮询，`isConnected=false` 时回退 15s 低频拉取兜底。

仍需真机 / 多端实跑验证（静态代码无法覆盖）：

- 跨标签页 / 跨设备互发的真实送达与排序；多标签各自单例连接的频道状态一致性。
- 上述去重 / 过滤 / 基线拉取在真实浏览器 WS 断连、重连边沿下的交互表现。

### 9.x 真机浏览器复核补记（2026-12-02）

环境：独立模式 vite:3000 代理 → communication:8084 / core:8000，scratch 库 `topems_im_test`，A(e2e_a)/B(e2e_b) 双成员，内置浏览器双标签。

**REST 渲染层通过（真机实测）**：

- 房间列表与历史基线：A/B 均载入「E2E 联调群」6 条历史，按 `created_at` 正序渲染。
- 自身/对方气泡对齐：A 视角自身消息 `flex-end`，B 视角同一批消息 `flex-start`；`sender_name`/时间戳正确。
- 自身发送并入：A 发送 `REAL-A-B-001` 后自身气泡并入（`flex-end`），按 `message_id` 仅 1 份（回环帧未重复插入）；B 侧消息流经 REST invalidate / 轮询兜底出现。
- 重连基线：B 刷新重连后 8 条历史完整、无重复 id、正序正确。
- read 回执不落气泡：B 重进房间上报已读并广播 `op=read`，A 侧气泡数不增加。

**未通过：真实浏览器 WS 实时推送未打通（缺口待修）**：

后端日志持续出现 `/ws/core/notifications` 握手 `token present: false` 并按退避循环重连。页面内探测：不带 token 被拒；带真实 token 但缺租户被 `tenant_required` 拒；**带齐 `token + tenant_id` 直连 8000 握手 OPEN 并收到 `auth_success`（e2e_b / tenant ...0001）**——后端 WS 契约与通路正常，问题收敛在前端握手接线：

1. **〔前端接线·通用〕IM 复用的 `webSocketService` 单例从未注入 token**：`useImWebSocket` 直接调 `webSocketService.connect()`，单例 `getWsUrl()` 只取私有 `authToken`（由 `setAuthToken()` 设置），而全前端无 `setAuthToken` 调用点，`authToken` 恒为 null，握手 URL 永不带 token。对比：通知/看板走 `useWebSocket` hook 自管连接、从 localStorage 取 token 拼 `fullUrl`；IM 改走单例时漏了 token 注入。
2. **〔超管握手·键名〕超管身份握手缺 `tenant_id` query**：后端 `resolve_ws_identity` 对 `is_superuser` 只认 query `tenant_id`（不回退 `claims.tenant_id`）；前端 `getSuperuserTenantId()` 读 localStorage `current_tenant_id`，而 dev 注入器只写 `tenant_id`（`current_tenant_id` 仅切换租户时由 useAuth 写入），键名不一致导致超管握手缺租户被拒。
3. **〔dev 注入·待查〕URL `_tok` 注入后 localStorage 的 `token/user/roles/permissions` 未落住**（仅留 `tenant_id`/`dev_auth_bypass`），REST 渲染依赖本地后端宽松降级；注入/恢复链需在修复 1/2 时一并复核。

> 结论：协议层 e2e（node 直连 WS）17/17 与本次反证均证明后端正确；前端 WS 握手接线（缺口 1、2）未修前，浏览器侧「到达即显」实际仍由 REST invalidate + 15s 轮询兜底，实时推送不成立。组件测试因桩化 `webSocketService` 未覆盖单例 token/租户注入，属测试盲区。证据截图：`.screenshots/im-realtime-2026-12-02/`（`a-baseline-room.png`、`b-received-from-a.png`、`a-received-from-b.png`）；后端日志 `/tmp/topems-im-e2e-core.log`、`/tmp/topems-im-e2e-communication.log`。

> 联调中修复一处 D3 集成缺陷：core 成员校验回调原先只取响应顶层 `member`，未兼容 communication 统一信封 `data.member`，导致成员被保守拒订；已在 `im_access.rs` 兼容两层解包（顶层 `member` 回落 `data.member`）。

> 联调中修复第二处契约隐患：WS 上行帧 HMAC 签名原文口径前后端不一致。前端按对象插入序 `JSON.stringify` 计算签名，后端验签时解析帧、剔除 `signature` 后用 `serde_json::to_string` 重序列化；因 serde_json 未启用 `preserve_order`，对象按字母序重排，签名原文漂移，浏览器侧 subscribe 必然返回 `-32001 invalid message signature`。已在根 `Cargo.toml` 为 serde_json 启用 `preserve_order`（保留插入序，与前端 `JSON.stringify` 一致），并在 `ws.rs` 补签名往返保序单测；联调脚本签名口径改回前端真实插入序，17/17 回归通过。

### 9.x-2 握手缺口修复与二次真机复测（2026-12-02 午）

针对 §9.x 定位的缺口 1/2 完成最小代码修复，并在同一独立栈（vite:3000 → 8084/8000，scratch 库）双标签复测：

**代码修复（`apps/web/src/hooks/useWebSocket.ts`）**：

1. **缺口 1 · 单例握手注入 token**：`WebSocketService.getWsUrl()` 在私有 `authToken` 为空时回退读取 `localStorage.getItem('token')`，与 `useWebSocket` hook 路径口径一致；显式 `setAuthToken` 仍优先。修复前单例 `authToken` 恒 null，握手 URL 永不带 token。
2. **缺口 2 · 超管租户键名回落**：`getSuperuserTenantId()` 读取租户时 `current_tenant_id` 优先、回落 `tenant_id`，覆盖 dev 注入/部分登录态只写 `tenant_id` 的场景，补齐超管握手必需的 `tenant_id` query。

**缺口 3 复核结论**：二次复测中 URL `_tok/_tid/_uid` 注入后，localStorage 的 `token/user/roles/permissions` 均正常落住（token 536 字符、`tenant_id`/`dev_auth_bypass` 在），未再被清理；本次不复现，暂不改动 useAuth 恢复链，留作后续若再观察到清空再定位。

**复测中新定位的环境项（非前端代码缺陷）**：dev 栈前端进程未注入 `VITE_WS_SIGNING_SECRET`，`generateSignature` 返回空、上行 subscribe 帧不携签名；后端验签 fail-closed（无 `signature` 即 `sig_ok=false`，回 `-32001` 且不登记订阅）。心跳 ping/pong 免签故保活正常，但房间订阅被拒，广播虽到频道却无连接订阅者。前端 `send`/`sendJsonRpc` 签名代码本身正确；联调时将与后端 `JWT_SECRET` 相同的值经 `VITE_WS_SIGNING_SECRET` 注入前端进程环境后，subscribe 帧携签名并验签通过。生产部署须确保该前端变量与后端 jwt_secret 一致（见 `useWebSocket.ts` 头部注释）。

**二次真机实测结果（通过）**：

- 握手：A(e2e_a)、B(e2e_b) 均 `token present: true`、带 `tenant_id=...0001`，日志 `WebSocket authenticated tenant=...0001 user=...a1/...b2`，`User subscribed to channel im:room:...aa`，无 `verification failed` 告警，total connections=2。
- 双向实时推送：A 发 `REAL-A-B-003 签名打通后 A 发`，B 未刷新实时并入（10→11 条，对方 `flex-start`）；B 回 `REAL-B-A-003 签名打通后 B 回`，A 未刷新实时并入（11 条，自身/对方气泡并存）。
- 重连去重：B 刷新重连后 11 条历史完整、无重复 `message_id`、双向 003 均在。
- 测试回归：新增 `apps/web/src/hooks/__tests__/useWebSocket.test.ts` 5 例（普通用户带 token 不带租户 / 超管回落 `tenant_id` / `current_tenant_id` 优先 / 无 token 裸连 / 显式 `setAuthToken` 优先）；ChatPage 组件测试 9 例绿；web typecheck、eslint 0 错误。

证据截图：`.screenshots/im-realtime-2026-12-02/` 新增 `a-received-after-sign.png`（A 视角自身右 / 对方左并存）、`b-received-after-sign.png`（B 视角收到 A 的 003）。

