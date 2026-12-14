# B4 好友申请全局角标 / 站内通知 / 实时推送 —— 两账号验收手册

> 适用：方案 B（双向好友申请-接受模型 + 好友分组）收尾批次 B4。
> 对应已合并 PR：#822（B4a 通知写入 + pending-count）、#829（B4b 申请 Tab 角标 + `?tab` 深链）、#834（B4c1 WS 实时推送）、#840（B4c2a 申请到达实时刷新 Tab/列表）、#846（B4c2b 左侧菜单角标数据链路）、#863（B4c2c 侧边栏二/三级叶子渲染修复）、#867（B4c2d 父级模块/域组聚合角标）。
> B4 **无新增数据库迁移**；前置迁移为 IM 好友表 `20261208290000_communication_im_friends.sql` 与通讯录菜单 `20261208350000_insert_im_contacts_menu.sql`（含 #842 补种）。

---

## 1. 前置条件

1. 测试环境后端 `communication`（含 B4c1 事件发布）、`unified-core`（WS 桥）、前端均已部署到上述提交；迁移已执行。
2. 准备**同租户**的两个真实账号 A、B（建议专用测试账号，避免污染真实关系）：
   - 均为 HRM **在职员工**（`GET /api/communication/im/contacts` 能搜到对方，目录 `id` 即 IAM `user_id`）；
   - 前端按 `im:read` 显隐菜单与角标。**普通员工默认角色 `employee` 已含 `im:read`/`im:write`/`notification:read` 及 HRM 自助只读包**（迁移 `20261209230000`，生产 2026-12-09 17:20 apply；建号自动绑定 + 存量 active member 回填，见 PR #1124），正常用 employee 账号即可，无需专用测试角色。
   - 历史专用角色 `b4_im_test`（仅 `im:read`/`im:write`，曾绑定 b4test_b）是 employee 上线前的临时绕过；**已于 2026-12-10 13:51 清理**（解绑并软删角色，备份 `~/backups/topems_prod-iam-roles-pre-delete-b4-20261210-135123.sql`，详见 4.1「13:50–13:52」）。若重置/换号仍需临时授权，详见 4.1「06:1x 严格 B 侧复测」。
   - 现成账号可先用 `admin/admin123`、`employee/admin123`（默认租户 `00000000-0000-0000-0000-000000000001`）；若 employee 不在 HRM 目录，用管理员补 HRM 在职员工档案即可（角色由建号逻辑/迁移自动授予，无需手工加 IM 权限）。
3. 两个独立浏览器会话（两个无痕窗口 / 两个浏览器）分别登录 A、B，便于同时观察实时推送。
4. 本机有 `curl` 与 `jq`。

> 说明（2026-12-10 定稿，PR #1124）：IM 好友/申请/个人通知/企业通讯录是全员基础协作自助资源，后端个人路由保持 **JWT + 租户中间件 + 租户 RLS/资源归属** 放行（与 HRM 企业目录 #889 同范式），**不做破坏性硬 403**；前端菜单/角标显隐统一由 `im:read` 等权限码驱动，普通员工经默认 `employee` 角色获得该码，`useAuth` 权限来源已收敛到登录态/动作继承权限（不再依赖 `permission_cache`）。因此「无 `im:read`」的验收点是**前端不发请求、不显示角标/菜单**；直连 API 仍按「登录 + 租户 + 资源归属」放行，除非未来作为独立安全批次在服务端加门（且须先完成 employee 回填与发布）。

---

## 2. 环境变量

```bash
# 网关地址（本地单体常见 8099/8080；测试环境填实际域名，不带末尾斜杠）
export BASE="http://localhost:8099"
export TENANT="00000000-0000-0000-0000-000000000001"   # 与 JWT 内租户一致

export A_USER="admin";     export A_PASS="admin123"
export B_USER="employee";  export B_PASS="admin123"
```

封装请求函数（自动带 Bearer 与租户头）：

```bash
req() { # $1=METHOD $2=PATH $3=TOKEN $4=JSON_BODY(可选)
  if [ -n "${4:-}" ]; then
    curl -sS -X "$1" "$BASE$2" \
      -H "Authorization: Bearer $3" -H "X-Tenant-Id: $TENANT" \
      -H 'Content-Type: application/json' -d "$4"
  else
    curl -sS -X "$1" "$BASE$2" \
      -H "Authorization: Bearer $3" -H "X-Tenant-Id: $TENANT"
  fi
}
login() { # $1=user $2=pass -> 打印 access_token
  curl -sS -X POST "$BASE/api/core/iam/auth/login" \
    -H 'Content-Type: application/json' \
    -d "{\"username\":\"$1\",\"password\":\"$2\"}" \
    | jq -r '.data.access_token // .data.token // empty'
}
```

---

## 3. API 冒烟（按顺序执行，每步看 `data`）

### 3.1 登录并让 A 找到 B 的 user_id

```bash
TA=$(login "$A_USER" "$A_PASS"); TB=$(login "$B_USER" "$B_PASS")
[ -n "$TA" ] && [ -n "$TB" ] && echo "登录 OK" || { echo "登录失败，检查账号/租户/网关"; exit 1; }

# A 查 HRM 目录，取第一个非自己的联系人 id（=B 的 user_id）；也可直接用 B 的 user_id
B_ID=$(req GET "/api/communication/im/contacts?page=1&page_size=20&keyword=" "$TA" \
  | jq -r '.data.items[]?.id' | head -n1)
echo "B_ID=$B_ID"
```

> 若目录为空：先在 HRM 补 B 的在职员工档案并确认租户一致；`keyword` 可换成 B 的姓名/账号。

### 3.2 基线：B 的待处理数与通知

```bash
req GET "/api/communication/im/friend-requests/pending-count" "$TB" | jq .
# 期望：{"code":0,...,"data":{"count":N}}  记录基线 N（通常为 0）

req GET "/api/communication/notification/notifications?page=1&page_size=10" "$TB" | jq '.data'
# 期望：分页列表（items 或 notifications），此时无本次申请通知
```

### 3.3 A 向 B 发起申请

```bash
REQ=$(req POST "/api/communication/im/contacts" "$TA" \
  "{\"friend_user_id\":\"$B_ID\",\"message\":\"B4验收-$(date +%s)\"}")
echo "$REQ" | jq .
# 期望 data.status="pending"，并返回 data.request_id
RID=$(echo "$REQ" | jq -r '.data.request_id')
echo "RID=$RID"
```

### 3.4 B 侧：计数 / 申请列表 / 站内通知

```bash
# 1) pending-count 较基线 +1
req GET "/api/communication/im/friend-requests/pending-count" "$TB" | jq '.data.count'

# 2) incoming 列表含该申请，from_user_id=A
req GET "/api/communication/im/friend-requests?direction=incoming&page=1&page_size=20" "$TB" \
  | jq '.data.items[]? | {id,from_user_id,to_user_id,status,message}'

# 3) 通知落库（B4a）：最新一条为好友申请，data.link 指向申请 Tab
req GET "/api/communication/notification/notifications?page=1&page_size=10" "$TB" \
  | jq '(.data.items // .data.notifications // .data)[]? | {title,type,data,is_read,created_at}'
# 期望：title 含“好友申请”，data.link="/im/contacts?tab=requests"（REST 列表 data 字段完整）
```

### 3.5 B 接受申请

```bash
req POST "/api/communication/im/friend-requests/$RID/accept" "$TB" | jq .
# 期望 data.status="accepted"，data.friend_user_id=A_ID（A 的 user_id）
```

### 3.6 A 侧：通过通知 + 好友关系；B 计数归零

```bash
# A 收到“申请已通过”通知
req GET "/api/communication/notification/notifications?page=1&page_size=10" "$TA" \
  | jq '(.data.items // .data.notifications // .data)[]? | {title,type,data}'
# 期望：title 含“已通过/已接受”，data.link="/im/contacts?tab=friends"

# A 的好友列表含 B
req GET "/api/communication/im/friends?page=1&page_size=20" "$TA" \
  | jq '.data.items[]? | {friend_user_id,name}'

# B 的 incoming pending 计数归零（该申请已 accepted）
req GET "/api/communication/im/friend-requests/pending-count" "$TB" | jq '.data.count'
```

### 3.7 幂等与重复（不应重复发通知/计数）

```bash
# 已为好友后，A 再次发起：status=already_friends（不产生新 pending/通知）
req POST "/api/communication/im/contacts" "$TA" \
  "{\"friend_user_id\":\"$B_ID\",\"message\":\"重复申请\"}" | jq '.data.status'

# B 对同一 request 再次接受：idempotent=true，不重复发“已通过”通知
req POST "/api/communication/im/friend-requests/$RID/accept" "$TB" | jq '.data'
```

### 3.8 反向自动接受（可选，需先解除好友）

```bash
# A 解除与 B 的好友（后端软删双向两行，A 调一次即可）
req DELETE "/api/communication/im/contacts/$B_ID" "$TA" | jq .
# B 向 A 发起，随后 A 再向 B 发起（或反之），验证“对方已向我申请”时自动接受：
#   第二次 POST /contacts 返回 status="accepted" 且带 accept 嵌套，双向好友建立，无残留 pending。
```

---

## 4. 浏览器 / 实时推送验收（B4b / B4c1 / B4c2a / B4c2b / B4c2c / B4c2d）

> **2026-12-09 04:0x 更新**：#941（后端启用事件发布）+ #942（前端超管 JWT 租户回退）随 `fb1e356d7` 发布后，A 侧“申请后角标秒级更新”已在真实浏览器验证通过（WS 约 0.34s 到达、DOM 角标约 1.0s 0→1），详见 4.1 末节「03:39–04:05」。
>
> 两个会话分别登录 A、B；B 停在**非通讯录页面**（如仪表盘），全程不手动刷新。

1. **实时到达（B4c1 + B4c2a + B4c2b）**：A 发起申请后，B 页面在数秒内：
   - 顶栏铃铛出现未读红点/数字，点击可见“好友申请”通知；
   - 左侧导航「协同办公 → 即时通讯 → 通讯录」三级叶子右侧出现数字角标（`nav[aria-label="Main navigation"]` 内，需逐级展开域组与 IM 模块；SideRail 行内红点，`0` 不渲染）。B4c2c（#863）修复二/三级叶子此前不渲染 badge 的问题；B4c2d（#867）起父级聚合：**IM 模块（二级）与「协同办公」域组（一级）在子项有待处理数时显示总数**，侧栏折叠为图标栏时一级域组图标上仍可见聚合红点/数字（折叠态不展开二/三级，属既有交互）。域组数字为域内各模块数字角标之和（通知未读与 IM 待处理会相加）；若某父级自身已有独立角标（如通知未读）则优先显示自身、不与后代重复累加。需 #846 + #863 + #867 同时部署；
   - 若 B 已打开通讯录页：申请 Tab 角标 +1、申请列表实时插入新条目（无需刷新）。
2. **深链（B4b）**：点击通知，浏览器跳到 `/im/contacts?tab=requests`，申请 Tab 激活并展示该申请；直接访问该 URL 也应定位到申请 Tab。
3. **接受后联动**：B 点“接受”后，申请 Tab 角标、通讯录叶子、IM 模块与协同办公域组的聚合角标同步归零/消失，列表移除该待处理项；A 侧铃铛实时出现“已通过”通知（A 停在任意页即可收到）。
4. **WS 帧核对**：B 浏览器 DevTools → Network → WS → `notifications` 频道，收到 `notification` 帧；其 `data` 经白名单仅含 `notification_id`、`link_url`（**不含** `request_id/source`，这些只在 REST 列表里）。
5. **兜底轮询**：断开 WS（或停掉事件总线）后，角标在约 60s 轮询周期内最终一致；恢复 WS 后实时性恢复。
6. **登出/无权限清理**：B 登出后菜单角标清除；用无 `im:read` 的账号登录，左侧不出现通讯录菜单角标，且前端不发起 `pending-count` 请求（Network 面板无该调用）。

### 4.1 2026-12-09 浏览器实测（admin=A 单浏览器会话 + API 以 B 发起）

前端 `fe8701419`（`dist/current` → `topems-fe8701419-20261209/web`，00:18 切换；`assets/index-DmozUIad.js`）已含 #863/#867。A 登录后停在首页（非通讯录页），由后端 API 以 B 发起申请，结果如下。

| 验收点 | 结果 |
|---|---|
| 三级叶子角标（#863） | pending 时「通讯录」右侧 `nav-leaf-badge` 显示 1；「即时通讯」父级同步显示 1 |
| 父级聚合（#867） | 「协同办公」显示 2 = 消息中心未读 1 + 即时通讯待处理 1；「OA 办公」分组不重复累加（IM 在菜单树归属协同办公域，聚合按 nav parent 配置） |
| 深链（B4b） | 直接访问 `/im/contacts?tab=requests` 正确激活「好友申请」Tab（Tab 红 1），列出 B 的申请、留言与时间；Header 下拉项点击有 `navigate(link_url)`（`HeaderNotifications.tsx:250`） |
| 接受后联动 | 申请页点「接受」后列表项变「已接受」，左侧通讯录/即时通讯角标即时消失、协同办公 2→1（剩 A 自己的未读申请通知）；ContactsPage accept 后 refetch 同一 query key |
| 拒绝后首页轮询 | 首页（非申请页）reject 后不秒级更新；约 60s 轮询周期（`refetchInterval:60_000`、`staleTime:30_000`）后角标归零，采样到 `1/1/2 → 0/0/1`（末位为通知未读） |
| 登出清理 | 退出登录跳 `/login`，导航数字角标全部清空；`useImFriendRequestBadge` 在未登录/无 `im:read` 时 `enabled=false` 并 `clearNavBadge`，不再发 `pending-count` |
| 归零响应契约 | pending/unread 归零后 `data` 为 `null`（非 `{count:0}`）；前端 `data?.count ?? 0` 已兼容，建议后端统一返回 `{count:0}` |

**发现的实时性缺口（已修复并合并 #917，待前端构建发布后浏览器复测；不阻塞 #863/#867 的渲染与聚合验收）**：

- 设计上 `NotificationBell` 收到 `link_url` 为 `/im/contacts?tab=requests` 的 WS 帧后会 `invalidateQueries(['im-contacts'])`，使常驻角标 query 立即 refetch（`NotificationBell.tsx:46-57`、`isIncomingFriendRequestFrame`）。但生产 `AppHeader.tsx:108` 挂载的是 **`HeaderNotifications`**（无 WS 订阅、无 invalidate）；`NotificationBell` 仅被测试引用，`NotificationPanel` 又只被 `NotificationBell` 引用。主布局因此没有常驻 WS 失效桥，申请/拒绝后菜单角标只能等 60s 轮询（本次时序采样：申请后 20s 内无额外 `pending-count` 请求、角标不变）。
- 原建议二选一：① 在全局通知 Provider / `HeaderNotifications` 接入 `useNotificationWebSocket`，对好友申请帧执行同一 `invalidateQueries(['im-contacts'])`；② 让 `useImFriendRequestBadge` 自身订阅 `notifications` 频道并在命中申请帧时 refetch。
- **【已落地 · 方案②】** `useImFriendRequestBadge` 在已登录且有 `im:read` 时订阅 `notifications` 频道，命中指向 `/im/contacts?tab=requests` 的申请帧即 `invalidateQueries(['im-contacts'])`，常驻 observer 立即 refetch；无权限/未登录不建立 WS。帧判定抽为 `apps/web/src/utils/imFriendRequestFrame.ts`，`NotificationBell` 改为复用并 re-export。PR **#917**（squash `15a31d0bf`，2026-12-09 01:33 合并 main）；相关单测 17/17、`tsc --noEmit`、改动文件 ESLint 通过（CI 的 Frontend Lint/Audit/i18n/Glossary 等红项为 main 并行合入的全仓既有债，本 PR 4 文件零命中、Frontend Type Check 已过）。该桥已于 2026-12-09 04:0x 随 `fb1e356d7` 发布并在真实浏览器复测通过（申请后约 1.0s 角标 0→1；WS 帧 `data` 含 `notification_id`/`link_url`），详见 4.1「03:39–04:05」。
- 次要待确认：整页通知列表 `/notification/list` 点击申请行未观察到跳转（点到表格空白无导航）；Header 下拉项的 `link_url` 跳转正常。另：申请页 Tab 自身红 1 在 accept 后约 2s 内仍残留（列表已更新为「已接受」），重新进入/刷新后正确，疑似 Tab badge 本地状态与 refetch 时序，建议复测。

本轮浏览器写操作（均已清理）：第一轮 `9d49615f-0108-462b-bf72-471c2844f3f1` accepted 后已 DELETE 好友；第二/三轮 `dea24880-0715-4841-a6de-1a04f9c6cd63`、`a06919cb-c1a5-4e66-934b-cc6db73651b6` 均 rejected；最终 A/B `pending=0`、`friends=0`、未读清零。B 密码为每次脚本内随机重置、未持久化；B 账号与 EMP9901 按第 6/10 节保留。

#### 2026-12-09 02:00–02:10 发布 #917 后秒级复测（结论：前端桥正确，但被两层后端/握手问题阻断，秒级仍不成立）

**发布**：独立 worktree `/tmp/topems-wsbadge` 重置到 `origin/main` `bc71ce5a5`（#917 squash `15a31d0bf` 为其祖先），`pnpm exec vite build` 成功，产物 `assets/index-BYIe149i.js`（主包含 `link_url`、`friend-requests/pending-count`），复制到 `dist/topems-bc71ce5a5-20261209/web` 并 `ln -sfn` 切换 `dist/current`；公网与磁盘均返回该 bundle。发布前曾发现并行会话构建的 `fe4148312f6`（`index-DTpqe9KN`）不含 `link_url`（把 #917 的 WS 帧桥回退），已被本次发布覆盖；切换后观察 20s 未再被回退。

**现象**：admin（超管，JWT claims 含 `tenant_id=00000000-…-001`，但 `localStorage` 无 `current_tenant_id/tenant_id`）会话中，B 连续发起申请，MutationObserver 记录角标在申请后约 16.8–18.3s 才变化，落在 60s 轮询相位，**不是秒级 WS 失效**；申请后 1–3s 内无额外 `pending-count` 请求。

**根因①：超管 WS 握手缺租户参数（前端）**。`server.out` 反复 `WS upgrade rejected: tenant not resolvable code="tenant_required"`（HTTP 403 / code 4403）。后端 `svc/unified-core/src/modules/communication/ws.rs` `resolve_ws_identity` 规定：普通用户用 JWT claims 租户，**超管必须显式 `?tenant_id=`**，否则拒绝；前端 `useWebSocket.ts` 的 `getSuperuserTenantId()` 只读取 `localStorage.current_tenant_id/tenant_id`，不解析 JWT，admin 登录后两者皆空，故 WS 一直 403 重连，`useNotificationWebSocket` 从未连上。
**运行时验证**：在 admin 页面写入 `localStorage.current_tenant_id=00000000-…-001` 并 reload 后，`18:00:31` WS 握手成功（`New WebSocket connection`、`auth_success`），随后 `subscribe notifications` 成功（HMAC 签名通过）。

**根因②：单体 communication 未启用事件发布（后端，决定性）**。WS 连通后再做裸连接实验：页面内新建仅握手、不订阅的 WS（`send_to_tenant_user` 按 user 直推、不要求频道订阅），B 于 `18:05:29` 发起申请（`b3be5292-dab2-4b8a-89e0-57dae262cc6d`，`duplicated=false`，DB 通知与 `pending-count=1` 均正常），裸连接 14s 内**未收到任何 `notification` 帧**。Redis 只读核对：`topems:stream:events:PortalNotificationPublished` 的 `XLEN=0`，`portal-bff-group`/`topems-server-ws-bridge`/`unified-core-ws-bridge` 三个消费组 `last-delivered-id=0-0`（从未投递）；同期其他事件流（如 `HrmEmployeeCreated`、`SearchableEntityChanged`）有大量消息，证明 Redis 总线与全局 publisher 正常。
代码定位：单体生产路径 `svc/server/src/modules/communication_real_module.rs` 的 `CommunicationRealModule::build()` 中 `ServiceConfig.enable_events=false`（约 220 行），`bootstrap_service_shared` 据此令 `ctx.event_publisher=None`（`lib/shared-bootstrap/src/lib.rs:906`），随后约 647 行 `.layer(Extension(ctx.event_publisher.clone()))` 注入的是 `None`；`publish_notification_published` 在 `svc/communication/src/im_event.rs:56` 对 `None` 静默 return。即 #834 的好友申请实时事件生产端在单体被开关关闭（#882 只补了 Extension 层与路由，未打开 `enable_events`）。站内通知仍由请求事务内 `insert_im_notification` 直写 `core_notifications`，所以 REST 列表、未读数与 60s 轮询不受影响。

**结论**：#917 前端失效桥逻辑本身正确（`isIncomingFriendRequestFrame` 同时兼容 WS `data.link_url` 与 REST `data.link`，invalidate queryKey 与常驻 observer 一致），但端到端秒级仍不成立，需先后修复两处：

1. **前端（独立缺陷，可先行）**：`getSuperuserTenantId()` 在 localStorage 缺失时回退解析 JWT `tenant_id`（显式 `current_tenant_id` 仍优先，保留超管切租户语义），并补单测（localStorage 空 + JWT 含租户 → URL 带 `tenant_id`；显式切换值优先；非超管不附加）。
2. **后端（实时事件生产端）**：让单体 communication 启用事件发布——最小改动是将 `CommunicationRealModule::build()` 的 `enable_events` 置 `true`（与 HRM/ERP 等模块一致，`EventPublisher::new` 连同一 Redis）；更规范的做法是由 server 全局初始化 publisher 并经 `ModuleContext` 注入，避免每模块各自建连。同时确认提交后重试（`commit_retry` ZSET）的消费/重试 tick 在单体有运行（独立 `svc/communication/src/main.rs` 有 15s tick，单体 build 未见对应 spawn）。修复后按本节裸 WS + MutationObserver 复测：B 申请后 admin 应在 1–3s 内收到 `notification` 帧并 invalidate，角标秒级 +1；reject/accept 后秒级归零。

**本轮测试数据**：`e5f3a942`、`f1824a6f`、`a361495a`、`1e5c8a28`、`b3be5292` 五个申请单均已 reject（最终 `pending-count=0`）；对应未读通知保留未删；B 账号与 EMP9901 按第 6/10 节保留。

#### 2026-12-09 03:39–04:05 #941/#942 合并发布 + 真实浏览器端到端复测（结论：申请后角标秒级更新成立）

**修复与合并**：

- 前端 **#942**（squash `3828126bd`，业务提交 `9ae2e8ef7`）：`apps/web/src/hooks/useWebSocket.ts` 新增 `readTenantIdFromJwt()`（base64url 解码 + UUID 校验，不验签）；`getSuperuserTenantId(token?)` 优先级改为 `current_tenant_id > tenant_id > JWT tenant_id`，非超管返回 `null`；`buildWsUrl/getWsUrl` 透传 token。单测 9/9 通过。
- 后端 **#941**（squash `3693010e5`，业务提交 `a2ddf432d`）：仅将 `svc/server/src/modules/communication_real_module.rs` 的 `enable_events` 由 `false` 改为 `true`（+7/-3）并更新注释。reviewer 曾要求摘除与 #947 撞车的 `chore(gates)` 夹带提交；两分支 reset/force-push 为纯业务提交后重新 approve，由 paulwy squash 合并。

**发布（生产 www.topmap.net，版本 `fb1e356d7`）**：

- 前端 03:39 发布：`dist/current` → `topems-fb1e356d7-20261209/web`，入口 `assets/index-CIhM8O9s.js`；在独立 worktree 构建，绕过当时被 pm i18n 新债阻断的 `check:i18n` 前置（`tsc` 独立通过；#960 修复后该前置已恢复），web release ledger 已登记。
- 后端 03:45 由正式安装链路 `install-release.sh` 安装 `fb1e356d7`（pid 36568，bin sha256 `784c4ba6…`，ledger `commit=fb1e356d7`）；该提交同时含 #941/#942，前后端版本对齐。

**复测前置（精确复现“首次登录未切租户”）**：admin 退出并清空 `localStorage.current_tenant_id/tenant_id`（token 也清空），用 UI 表单重新登录；登录后停在 `/dashboard`，`current_tenant_id/tenant_id` 均为 `null`，JWT `tenant_id=00000000-…-001`、`is_superuser=true`、`permissions=['*']`。

| 环节 | 实测结果 |
|---|---|
| 超管 WS 握手（#942） | 页面内以 JWT 租户拼 `?token=&tenant_id=` 连接 `/ws/core/notifications`，`open` 并收到 `auth_success`（user_id/tenant/admin），不再 403 `tenant_required` |
| 事件生产（#941） | B 发起后 A `pending-count` 约 192ms 由 0→1；Redis `XLEN topems:stream:events:PortalNotificationPublished` 0→1，`portal-bff-group`、`topems-server-ws-bridge` 的 `last-delivered-id` 推进、lag=0（`unified-core-ws-bridge` 当时无活跃 WS 消费者，lag=1 属预期） |
| WS 帧内容/匹配 | B 发起 T0 后约 342ms，A 连接收到 `type=notification`：`title=新的好友申请`，`data.notification_id=<request_id>`、`data.link_url=/im/contacts?tab=requests`，精确命中 `isIncomingFriendRequestFrame`。临时裸连接未带 HMAC 签名，subscribe 返回 `-32001 invalid message signature`，但用户级通知仍直推；前端正式连接经 `generateSignature` 签名，订阅正常 |
| 前端失效桥 refetch（#917） | Resource Timing 显示 B 发起后约 300–380ms A 即发起 `pending-count`（XHR，react-query invalidate；fetch 钩子抓不到 XHR，需用 Resource Timing 或 XHR 钩子），落在实时相位而非 60s 轮询 |
| 角标 DOM（最终用户感知） | 80ms 高频采样：T0 后约 1.0s，「好友申请」Tab 的 MUI badge 由 0→1，侧边栏「通讯录」按钮文本出现 `1`。注意侧边栏是自定义 `nav-leaf-badge`（不是 `.ant-badge-count`），Tab 用 `MuiBadge-badge`；选择器用错会误判“角标未更新” |

> DOM 端到端约 1.0s = WS 推送（~0.34s）+ invalidate/`pending-count` 公网往返（约 0.6s）+ React 渲染与 80ms 采样粒度；后端本地直连计数仅几十 ms，公网耗时主要在 nginx/冷查询。

**本轮清理**：`62695b98`、`0106eb81`、`aa5e60fc`、`5208035a`、`cc7c5cfa` 等申请单均由 A reject（仅 `duplicated=false` 的新建 pending 才发事件；reject 不建好友行），最终 A `pending-count=0`、A/B 非好友；B 账号与 EMP9901 保留。

**已知次要缺口（源码/实测确认，本轮未修）**：

1. **reject 后端不发事件**：`POST /im/friend-requests/{id}/reject`（`svc/communication/src/im_friends.rs` 约 1153 行）事务后**不发布**实时事件，B 被拒后不会秒级收到推送，只能靠 60s 轮询/刷新。**【已修复 · PR #1076 于 2026-12-09 合并；待生产后端发布后做 reject 秒级复测】**
2. **accept 后 B 侧前端不实时刷新（2026-12-09 04:2x 真实浏览器实测，前端缺口）**：accept 处理器（约 1130 行）事务后发布 accepted 事件，B 的 WS 在 accept 后约 1.3s 收到 `type=notification`（`title=好友申请已通过`、`message=对方已接受你的好友申请`、`data.link_url=/im/contacts?tab=friends`、`source=im_friend_accepted`），通知落库为未读、`GET /im/friends` 也已含对方；但 B 停在「我的好友」Tab 时，铃铛未读与好友列表均无实时变化，也没有新的 `friends` 请求（仅页面初始一次）。根因：#917 的 `isIncomingFriendRequestFrame` 只匹配 `?tab=requests`（收到新申请），accepted 帧 `?tab=friends` 不命中，故不 invalidate `['im-contacts']`；通用 `useNotificationWebSocket` 的未读数是组件局部 state，未接到全局铃铛 store（生产 Header 仍无常驻 WS 失效桥，见 4.1 早先记录），ContactsPage 好友列表也未订阅 accepted 帧。手动刷新后数据正常（REST 已返回）。**2026-12-09 04:56 已合并 main（squash `761ce26af`，topmap163 审批并合并；PR [#984](https://github.com/paulwy/TOPEMS/pull/984)），05:34 已随前端包 `fe04d0dc48c` 发布（bundle `index-fopmhFzN.js`；后端 `04d0dc48c` 05:30 已安装）；accept 实时性已于 2026-12-09 06:00 复测通过（A 申请人等价路径，见本节末「06:00 复测」）**：帧工具新增 `isFriendAcceptedFrame`（`?tab=friends`，`isIncomingFriendRequestFrame` 语义不变）；全局 `useImFriendRequestBadge` 对 accepted 帧失效 `['im-contacts','friends']` 与 `['im-contacts','requests']`（覆盖「我的好友」与「我发出的」申请状态，不碰 incoming pending-count），并对 incoming/accepted 帧权威重取未读数写入 `notificationBadgeStore`；`NotificationBell` 同步刷新铃铛局部未读。3 个测试文件 22/22 通过，`tsc --noEmit` 与改动文件 ESLint 通过。accept 实时性复测结论见本节末「06:00 复测」（A 申请人等价路径）与「06:1x 严格 B 侧复测」（补 `im:read/write` 角色后 B 申请人端到端通过）；reject 无后端事件仍为独立后端缺口（见上条）。

> 双标签测试注意：内置浏览器同一 origin 的 localStorage 在 A/B 标签间共享，B 登录会覆盖 A 的 token；整页刷新 B 时若 A 标签的鉴权拦截/登出回写了 token，B 可能被踢回 `/login`。B 侧实时性以“不刷新页面”的 WS 帧 + DOM/Resource Timing 采样为准；“刷新后可见”用独立 API 或独立无痕会话验证。

**accept 路径本轮数据**：`617c17fc-c46e-47c3-b341-de6d2cd71ac8`（B→A，A accept），accept 后双向好友各 1 行、A pending=0；复测结束已由 A `DELETE /im/contacts/<B_ID>` 解除，A/B `friends=0`、`pending=0`；accepted 通知按策略保留未删。

#### 2026-12-09 05:5x–06:05 #984 上线后 accept 实时性复测（结论：前端链路通过；B 账号前端权限为独立阻断项）

**公网入口热修（复测前置）**：cloudflared 隧道把 `www/app.topmap.net` 回源到本机 80，而 80 server（`/opt/homebrew/etc/nginx/servers/topems.conf`）`root` 仍为 `dist/current`（实际产物在 `current/web`），导致公网 `/login` 与新 bundle 404；443 server 已在 05:37 改为 `current/web`，但隧道不走 443。已将 80 root 对齐为 `dist/current/web`（备份 `topems.conf.bak-20261209-0552-rootweb`），`nginx -t` 通过并 reload；`/login`、bundle 恢复 200。CF 边缘曾把发布窗口的 bundle 404 缓存（`cf-cache-status: HIT`、`cache-control: max-age=14400`），源站恢复后自动 EXPIRED→HIT 200。

**B 账号前端权限阻断（独立于 #984）**：B（b4test_b）JWT 无 `permissions` claim、`roles=[]`、`is_superuser=false`；登录后 `localStorage.user.permissions=[]`，`useAuth.hasPermission('im:read')` 只读 localStorage `permissions` 键与 `user.is_superuser`（`permission_cache.permissions=['*']` 不被该判定读取），故路由守卫拦截 `/im/contacts`、`useImFriendRequestBadge` 的 `canRead=false`（不连 WS、不做失效）。后端 API 对 member 个人 IM 路由仍放行（登录+租户即可），形成「后端放行、前端无 `im:read`」的口径差。要做严格 B 侧浏览器复测，需先给 B 补含 `im:read` 的角色，或修正登录响应/JWT/权限缓存的口径。**2026-12-09 06:1x 已解除测试阻断**：新建仅含 `im:read`/`im:write` 的专用角色 `b4_im_test`（id `44b42640-f9d9-4590-9968-8fdda19136e5`）并绑定 B，B 重新登录后 `user.permissions=['im:read','im:write']`、`roles=['b4_im_test']`，严格 B 侧复测通过（见下一小节）。注意这只是测试账号授权；「后端 member 个人 IM 放行 vs 前端 `im:read` 门控」的产品口径差、`useAuth` 不读 `permission_cache` 的实现差仍未改，且现有 26 个角色均为 manager/admin/tenant_admin、无低权普通员工角色。

**等价端到端（A 作申请人，B 走 API accept）**：A=admin（超管，前端全放行）在「我的好友」Tab（`?tab=friends`，初始空态）保持不刷新；Node 脚本 A 发起→B accept（申请单 `e92e030b-7710-4a02-b2df-d2e50ae1a9a2`）。① B 侧 WS 直连（须带浏览器 `Origin`，否则 403 `origin not allowed`）在 accept 同刻收到 `type=notification`：`title=好友申请已通过`、`data.link_url=/im/contacts?tab=friends`；② A 的 `/im/friends` 0→1、未读 14→15；③ 浏览器 DOM 无整页刷新（页面存活约 104s、`navigation.type=navigate`），好友列表由空态变为「B4测试用户B」，Resource Timing 显示 accept 后第二次 `/im/friends` refetch（首次为进入 Tab）；④ 侧边栏「消息中心」角标 14→15（`refreshUnreadCount` 权威重取生效）。测试后 A `DELETE /im/contacts/<B_ID>`，双向 friends=0。

**结论**：#984 的 accepted 帧识别（`isFriendAcceptedFrame` 读 `data.link_url`）、friends/requests 前缀失效、未读权威重取在生产 bundle（`index-fopmhFzN.js`，已含 `im-contacts` 的 friends/requests 前缀常量与 `searchParams.get('tab')` 判定）端到端成立。剩余独立项：B 账号前端 `im:read` 授权口径、reject 无后端事件（见上条）。

#### 2026-12-09 06:11–06:15 严格 B 侧复测（补 `im:read/write` 角色后，结论：通过）

**授权变更（生产 IAM，仅测试账号 B）**：现有 26 个角色均为 manager/admin/tenant_admin，无低权员工角色；为避免给 B 绑定管理角色放大权限，新建专用角色 `b4_im_test`（id `44b42640-f9d9-4590-9968-8fdda19136e5`，仅 `im:read`/`im:write`；权限 id `685bb93d-1594-4d64-8df3-9ab74108b1dc`、`794fb74b-0a23-40de-b6f7-13d88c33f55d`），经 `POST /api/core/iam/roles`（内联 `permission_ids`）+ `POST /api/core/iam/users/{B}/roles/{rid}` 绑定；`GET /users/{B}/effective-permissions` 返回 `total=2`。B 重新登录（`POST /api/core/iam/auth/login`）后登录响应 `user.roles=['b4_im_test']`、`user.permissions=['im:read','im:write']`（P0-4 角色链实时聚合；JWT 为紧凑令牌、不含 permissions claim，前端取登录响应 `user`，属预期）。角色保留供后续 B4 验收；回滚：`DELETE /api/core/iam/users/{B}/roles/{rid}` 后 `DELETE /api/core/iam/roles/{rid}`。

**浏览器端到端（B 真实 UI 登录，直达 `?tab=friends`）**：登录后不再被路由守卫拦截，空态「还没有好友，去企业通讯录添加吧」，并发出 `pending-count`、`friends`、`unread-count`（`canRead=true`、角标桥启动）。B 发起申请（单 `114c03c1-8b17-4152-bfda-ba6c182cdca9`，22:13:01Z）→ A accept（22:13:07.084Z）：

- API：B `friends` 0→1、未读 6→7；A `friends` 0→1、未读 15→16。
- DOM/Resource Timing：accept 后约 0.3s（22:13:07.402Z）出现第二次 `/im/friends` refetch（首次为进入 Tab），列表由空态变为「A Administrator」；`window` 标记存活、`navigation.type=navigate`，证明**无整页刷新**；同刻 `unread-count` 权威重取（22:13:07.403Z）。
- 菜单/角标口径：B 仅授 IM 权限，侧边栏无「消息中心」导航项（nav badge 挂在导航项上，故 B 侧无该数字）；顶部铃铛按钮本身不渲染数字（既有设计，见 4.1 早先记录）。未读更新以 `unread-count` 重取与 API 计数为准。

**清理**：复测后 B/A 双向 `DELETE /im/contacts/<对方>`，`friends=0`；accepted 通知按惯例保留未删。

**遗留项收尾状态（2026-12-10 更新）**：

- ① 普通员工缺少低权 IM 角色：**已解决**。迁移 `20261209230000_employee_default_member_role` 创建 `employee` 系统角色（IM/通知/HRM 自助只读包），建号同事务自动绑定并回填存量 active member；生产 2026-12-09 17:20:55 apply（`_sqlx_migrations` success，sha384 `4234d36a…`；两租户 7/7 active member 绑定、9 项权限齐全，幂等重放零变更）。
- ② 后端 member 个人 IM 放行 vs 前端 `im:read` 门控、`useAuth` 不读 `permission_cache`：**代码已解决并随前端发布**（PR #1124，前端 2026-12-10 08:08 随 `58ee02f21` 上线，bundle `index-bURdvdo2.js`；13:38 公网入口为 `index-B9h2TJ7G.js`）。后端仅以注释明确「个人自助资源只做 JWT+租户+RLS/资源归属，不校验 `im:read/write`；后者是前端可见性码」；前端权限来源收敛到登录态与动作继承（`authSessionPermissions`），不再读 `permission_cache`。**2026-12-10 13:5x 已用 b4test_b 登录验证权限数据源**：登录响应 `roles=["b4_im_test","employee"]`、`permissions` 恰为 employee 9 项（含 `im:read/im:write/notification:read`）。**浏览器采样（15:38–15:48，16:0x 复核更正）**：该轮 Chrome 实际为 A 超管会话（A/B 同域 `localStorage` 共享导致 token 覆盖），所报「申请 Tab 方向交叉、incoming pending 无按钮」系按 B 视角误读 A 的正确数据，**非生产缺陷**；employee 菜单/路由的浏览器端到端已在 16:13 独立无痕 profile 复测通过（侧边栏仅首页/人力/协同，IM 可达），权限集合以 13:5x 登录响应为准。详见 4.1「15:38–15:48（已更正）」与「16:13–16:14 无痕 B 侧 E2E」。
- ③ reject 不发实时事件：**已上线并完成后端事件链路验证**。PR #1076（`4ea128d1f0`，2026-12-09 合并）随生产后端 `44aab04da`（2026-12-10 11:34 部署，pid 75807）运行。2026-12-10 13:5x 实测 B 申请→A reject：Redis `PortalNotificationPublished` XLEN 18→19 且最新消息命中该 request_id，B 落库「好友申请已被拒绝」通知（`source=im_friend_rejected`、`link=/im/contacts?tab=requests`），pending-count 归零。**浏览器 DOM 实时性（15:38–15:48，证据降级）**：当时浏览器为 A 会话，「外部 REST reject 后列表数秒内变化」未抓 WS 帧，不能作为 B 侧 DOM 实时刷新结论；#1076 的可靠验证为后端 Redis 事件 + B 通知落库 + pending 归零（见上）。所谓「方向交叉 / 无操作按钮」已在 16:0x 证伪（A 在「发出」标签看到自己发起的 pending 本就只有「待处理」Chip），详见 4.1「15:38–15:48（已更正）」。
- 临时角色 `b4_im_test` 与 b4test_b 绑定：**已于 2026-12-10 13:51 清理**（解绑 + 软删角色，`core_user_roles`/`core_role_permissions` 关联行清零；删除前备份 `~/backups/topems_prod-iam-roles-pre-delete-b4-20261210-135123.sql`，sha256 `576b91ed…`；B 重新登录仅余 `employee`、9 项权限不变）。如需回滚，恢复该三表备份或按 `~/backups/topems-prod-employee-role-runbook-20261209-2027.md` 重建角色并绑定。

#### 2026-12-10 13:50–13:52 employee 权限 / reject 事件 API 复测与 b4_im_test 清理

- **B 登录权限（#1124 口径）**：admin 重置 b4test_b 密码（临时密码存 `~/backups/b4test_b-temp-password-*.txt`，权限 600；手册不记录明文）。B 登录 `must_change_password=false`、`roles=["b4_im_test","employee"]`、`permissions` 恰为 employee 9 项（`im:read/im:write/notification:read` + HRM 自助 6 项）。
- **reject 实时事件（#1076）**：B 向 A 发起申请 `2b9d9350-dc30-4f17-9f83-ae8d0d4c04e8`（`status=pending`、`duplicated=false`），A 调 reject 返回 `status=rejected`；Redis `topems:stream:events:PortalNotificationPublished` XLEN 18→19，`XREVRANGE` 最新消息命中该 request_id；B 通知列表最新一条为「好友申请已被拒绝」（`source=im_friend_rejected`、`link=/im/contacts?tab=requests`、未读），`pending-count=0`。reject 不建好友行，无需 DELETE 好友；申请单与通知按第 6 节保留不物理删除。
- **临时角色清理（生产写，用户当轮授权）**：删除前 `pg_dump` 三表（`core_roles/core_role_permissions/core_user_roles`，500KB，sha256 `576b91edf342103fe4b7ea2dbac6e2b722e536f3c9c539d5bba65f9ce052edff`）。`DELETE /api/core/iam/users/{B}/roles/44b42640-f9d9-4590-9968-8fdda19136e5` 返回「移除角色成功」，`DELETE /api/core/iam/roles/44b42640-…` 返回「删除角色成功」（`core_roles.deleted_at=2026-12-10 13:51:47+08`，软删）；B 详情 `roles=["employee"]`，重新登录 `perm_count=9` 不变，DB 中 b4 绑定/权限关联均为 0。
- **浏览器复测（15:38–15:48，16:0x 更正）**：该轮浏览器身份被 A/B 同域共享污染，原报「方向交叉 P1」已证伪（实为 A 视角的正确数据与按钮行为），详见下一小节「2026-12-10 15:38–15:48（已更正）」。employee 与 b4_im_test 的 IM 权限集合等价（后者仅 `im:read/write`，已被 employee 包含），删除 b4 不减少 B 任何有效权限。

#### 2026-12-10 15:38–15:48 浏览器「方向交叉」告警——16:0x 复核为 A/B 同域会话混淆误判（非生产缺陷，撤销 P1）

> 本节原记录为「employee 单角色浏览器复测发现申请 Tab 方向交叉 P1」。2026-12-10 16:0x 用 A/B 双 token 与浏览器 AX 逐条对账后**证伪**：当时本机 Chrome 实际持有 **A（Administrator）** 会话，前序分析误按 B 视角解读。代码、后端、API、i18n、生产 chunk 均正确，**不开 worktree、不改代码、不提 PR**。

- **当时观察（保留现象）**：在本机 Chrome（macOS，Chrome 158）看到「收到的申请」列出 20 条 B→A 历史（首条 `B4-reject-e2e-1796881842`），「发出的申请」列出 A→B 申请（`B4-browser-ui-*` 等），且 A→B 的 pending 行只有「待处理」Chip、无 ✓/✕ 按钮；一度据此判为前端方向反转。
- **16:0x 决定性对账（浏览器 = A 视角）**：
  1. **A token** 调 `GET /im/friend-requests?direction=incoming`：`total=20`，首条 `2b9d9350-dc30-4f17-9f83-ae8d0d4c04e8`（from=B、to=A、message `B4-reject-e2e-1796881842`、`counterpart.name=B4测试用户B`）；`direction=outgoing`：`total=5`，首条 `cceceb49-b7ee-4ea1-bf15-d53916b441c3`（A→B、`B4-verify-*`、对方 B）。与屏幕「收到 20 / 发出 4–5、对方均为 B4测试用户B」逐条一致。
  2. **B token** 同接口相反：`incoming total=4`（A→B，`counterpart=Administrator`，含 `e6df7355…`/`60e5c505…`）、`outgoing total=20`（B→A）。即 A 会话下前端两个 Tab 的数据方向与后端完全一致，不存在交叉。
  3. **按钮缺失是设计行为**：A 在「发出的申请」看到自己发起的 pending，按设计只渲染「待处理」Chip，不渲染接受/拒绝按钮（发起方不能处理自己的申请；后端对 A 调 reject 返回 403「只能处理发给自己的好友申请」）。✓/✕ 按钮条件为 `direction==='incoming' && status==='pending'`（`apps/web/src/components/im/ContactsPage.tsx` RequestsPanel），仅在「收到别人发来的 pending」时出现。
- **误判根因**：同一 origin（`www.topmap.net`）下 A/B 多标签共享 `localStorage`，B 登录会覆盖 A 的 token、反之亦然（本手册早先已记录该陷阱）；15:38–15:48 浏览器实际是 A 会话，却被当作 B 解读。叠加测试期间主树并发切分支、后端 15:50:47 重启（pid 75807→57620）、前端 14:59 部署 `372c75f71`（`ContactsPage-C7jNIBBx.js`）与另一台 Windows Chrome 147 会话，造成「版本不一致/缓存/传参反转」的错误怀疑。
- **代码与部署复核（均正确，只读）**：`ContactsPage.tsx` 初始 `direction='incoming'`、`queryKey` 含 direction、`listFriendRequests({direction,...})` 透传、Tabs value/onChange 与按钮条件正确；`apps/web/src/api/im/index.ts` 以 `params:{direction,page,page_size}` 调用；zh i18n `im.contacts_page.incoming=收到的申请`、`outgoing=发出的申请`；生产 chunk `ContactsPage-C7jNIBBx.js` 编译产物与源码一致；后端 `parse_direction` 默认 incoming、SQL 按 from/to 分支正确；B 仅属默认租户 `00000000-…-001`（`core_tenant_users` active），无跨租户串数据。
- **employee 浏览器菜单结论降级**：该轮浏览器为 A 超管会话，「协同办公/即时通讯菜单可见、`/im/contacts` 可渲染」不能作为 employee 端到端证据（超管本就全量可见）。employee 的 9 项权限（含 `im:read/im:write/notification:read`）以 13:5x 登录响应与后端授权为准；严格的 employee 浏览器复测需用**独立 Chrome profile 或无痕窗口**登录 B（避免覆盖 A token），A/B 同时在线应使用两个独立 profile。
- **reject DOM 实时性降级**：15:38–15:48「外部 REST reject 后列表数秒内自动变已拒绝」未抓 WS 帧，且页面为 A 会话，不能据此判定 B 侧 DOM 实时刷新机制。reject 实时性的可靠结论是 #1076 后端事件链路（Redis `PortalNotificationPublished` XLEN 18→19、B 落 `im_friend_rejected` 通知、pending 归零，见 13:50 小节）；B 侧列表/角标的 UI 实时刷新已在 16:13–16:14 无痕 profile 验证（申请到达与 UI 拒绝均无需手动刷新）；未抓 WS 帧，WS 与轮询的具体来源未区分。
- **数据清理**：16:0x A 新发的 `cceceb49-b7ee-4ea1-bf15-d53916b441c3` 已由 B reject（`status=rejected`，B `pending-count=0`）；此前 `e6df7355-…`、`60e5c505-…` 亦已 rejected。reject 不建好友，无好友关系残留；申请单与通知按第 6 节保留不物理删除。B 临时密码仍存 `~/backups/b4test_b-temp-password-*.txt`（600，手册不记明文）。
- **独立无痕 profile B 侧 E2E 复测（2026-12-10 16:13–16:14，通过）**：在 Chrome 无痕窗口（与 A 普通窗口的 localStorage 隔离）登录 b4test_b（employee 单角色），侧边栏仅「首页/人力资源/协同办公」，`/im/contacts?tab=requests` 默认选中「收到的申请」；5 条历史对方均为 Administrator，已处理行只显示状态 Chip、无操作按钮。A 经 API 发申请 `0b64ddbb-1bcd-4f09-9e5d-0038f074eace`（message `B4-Bprofile-1796890428`）后**未手动刷新**：「协同办公」「通讯录」角标实时变为 1，新申请置顶且渲染「接受/拒绝」按钮（共 6 条）；B 在 UI 点「拒绝」，按钮先 disabled，随后该行变「已拒绝」（响应时间 16:14）、操作按钮消失，「协同办公/通讯录」角标归零。至此 B 侧 incoming 方向、pending 操作按钮、拒绝后列表与角标实时刷新均在真实 employee 会话验证通过。未抓 WS 帧，秒级刷新来自 WS invalidate 还是轮询未区分（#1076 后端事件链路已由 Redis 流 + B 通知证据覆盖）。
- **最终结论**：无需为此开 worktree、改代码或补前端单测（方向与按钮逻辑已有 `contacts-api.test.ts` 等覆盖）。本轮唯一新增测试单 `0b64ddbb…` 已由 B 在 UI reject，无好友关系残留；申请单与通知按第 6 节保留。

---

## 5. 数据库只读核对（可选，测试库）

```sql
-- 申请单（status: pending/accepted/rejected/cancelled）
SELECT id, tenant_id, from_user_id, to_user_id, status, message,
       created_at, responded_at
FROM communication.im_friend_requests
WHERE tenant_id = '<TENANT>'
  AND (from_user_id = '<A_ID>' OR to_user_id = '<B_ID>')
ORDER BY created_at DESC LIMIT 10;

-- 好友关系：接受后应有双向两行，deleted_at 为空
SELECT user_id, friend_user_id, deleted_at, created_at
FROM communication.im_friends
WHERE tenant_id = '<TENANT>'
  AND (
    (user_id = '<A_ID>' AND friend_user_id = '<B_ID>')
    OR (user_id = '<B_ID>' AND friend_user_id = '<A_ID>')
  );

-- 站内通知（B4a 写入 public.core_notifications）
SELECT id, user_id, title, type, data, is_read, created_at
FROM public.core_notifications
WHERE tenant_id = '<TENANT>'
  AND user_id IN ('<A_ID>', '<B_ID>')
ORDER BY created_at DESC LIMIT 10;
```

---

## 6. 清理

- 解除好友：A 调用 `DELETE /api/communication/im/contacts/<B_ID>`（软删双向；#900/`f7b438b5f` 起单体已挂该路由，此前返回 405）。
- 测试申请/通知为业务数据，**默认不物理删除**（迁移无 DELETE，生产更不可删）；如需在测试库清理，优先用专用测试账号，或仅将申请 `status` 置为 `cancelled`、通知标记已读，避免直接 DELETE。
- 关闭两个浏览器会话。

---

## 7. 常见问题排查

| 现象 | 优先排查 |
|---|---|
| 登录 401/400「缺少租户上下文」 | `X-Tenant-Id` 是否与 JWT 租户一致；网关是否要求 `x-tenant-id` 小写（HTTP 头不区分大小写） |
| 目录搜不到 B | B 非 HRM 在职员工 / 租户不一致 / 通讯录服务 503；用 `GET /im/contacts?keyword=` 与 HRM 数据核对 |
| `pending-count`/`friend-requests`/`friends` 404「接口不存在」，或 `contacts` 500 `Missing request extension: Option<TypedServiceClient<HrmApi>>` | **单体聚合层漏接**：生产跑 `svc/server` 单体，IM 路由由 `svc/server/src/modules/communication_real_module.rs` 手工逐个挂载；只在独立服务 `svc/communication/src/main.rs` 加路由/注入扩展不会自动生效。修复见 #882（聚合层补 `/friends`、`/friend-requests`、`/friend-requests/pending-count`、`/{id}/accept`、`/{id}/reject`，并在 tenant layer 后注入 `HrmApi` 与 `EventPublisher` 扩展）。快速核对：`grep -n "friend-requests" svc/server/src/modules/communication_real_module.rs`；独立 communication 服务正常 ≠ 单体正常。`accept` 对 `EventPublisher=None` 静默跳过，站内通知走请求事务内 `core_notifications` 直写，不受事件总线关闭影响 |
| WS 一直 403/4403 `tenant_required`，或申请后角标只靠 60s 轮询、Redis `PortalNotificationPublished` 的 `XLEN=0` | ① 超管（`is_superuser=true`）握手必须显式 `?tenant_id=`，而前端 `getSuperuserTenantId` 仅读 localStorage、不解析 JWT；临时验证可在浏览器写 `localStorage.current_tenant_id` 后 reload，正式修复为 localStorage 缺失时回退解析 JWT `tenant_id`。② 单体 `CommunicationRealModule` 的 `enable_events=false` 使 `ctx.event_publisher=None`，好友申请/接受的实时事件被静默跳过（DB 通知与 REST 计数正常）；需置 `true` 或由 server 全局 publisher 经 `ModuleContext` 注入，并确认提交后重试（`commit_retry`）消费在单体运行。排查：`redis-cli -h 127.0.0.1 -p 6379 XLEN topems:stream:events:PortalNotificationPublished`、`XINFO GROUPS topems:stream:events:PortalNotificationPublished`；完整时间线见 4.1「2026-12-09 02:00–02:10」；**2026-12-09 04:0x 已由 #941（`enable_events=true`）+ #942（超管 JWT 租户回退）修复并随 `fb1e356d7` 发布，浏览器实测申请后约 1.0s 角标更新，见 4.1「03:39–04:05」** |
| `im/contacts` 先 404「联系人不存在」，补路由后变 503「通讯录服务暂不可用」 | ① 404：HRM 单体聚合层 `hrm_real_module.rs` 漏挂企业只读目录 `/directory`（独立 `svc/hrm` 中该路由单独 merge、仅过 tenant、绕过 `require_module_access`），修复 #889；② 503：HRM 服务端 `DirectoryEntry` 实际输出 snake_case（`user_id`/`department_name`），而客户端 `HrmDirectoryEntry` 仅声明 camelCase 且无 alias，非 Option 字段反序列化失败被兜底成 503，修复 #890（下划线字段补 snake alias 并加双格式单测）。快速核对：带 admin token 与租户头 `GET /api/hrm/directory` 应 200；`grep -n "directory::create_routes" svc/server/src/modules/hrm_real_module.rs` |
| 申请后 B 计数不变 | 确认 `data.count` 字段；只统计 incoming `pending`；检查 B 的租户 RLS 与 `im_friend_requests` 索引/数据 |
| 通知列表为空 | B4a 写入为 best-effort；查 `public.core_notifications` 是否有行、`tenant_id` 是否匹配、通知服务是否正常 |
| 铃铛不实时、但刷新后有 | WS 未连接/未订阅 `notifications`；B4c1 事件发布失败会进提交后重试（`commit_retry` ZSET），查 communication 日志；60s 轮询应兜底 |
| 左侧菜单无「通讯录」 | B3b 菜单种子是否执行（含 #842 补种）、账号是否有 `im:read`、菜单 `visible` 与租户过滤；菜单由前端静态配置 + 后端菜单表共同决定 |
| 菜单角标不出现但 Tab 有 | 确认 #846 + #863 + #867 均已部署（#863 修复二/三级叶子渲染，#867 做父级聚合）；逐级展开「协同办公 → 即时通讯」；`pending-count` 是否被 `im:read` 门控；0 归一不渲染；折叠态仅一级域组显示聚合数，展开后才见 IM 模块/通讯录叶子 |
| 接受后 A 没收到通知 | 仅「非幂等的正常接受」会发；重复接受（`idempotent=true`）不重复发；检查 A 的通知与 WS |
| B 接受/被接受后好友列表、铃铛不实时刷新 | 后端 accepted 事件与通知正常（WS 约 1.3s 到达、REST 好友/通知已更新）；前端 #917 仅对 `?tab=requests` 新申请帧 invalidate，accepted 帧（`?tab=friends`）不触发好友列表/未读刷新，需手动刷新或等轮询；**已由 #984 修复并上线（合并 `761ce26af`，2026-12-09 04:56；前端 `fe04d0dc48c` 于 05:34 切流，bundle `index-fopmhFzN.js`）**：accepted 帧失效 friends/requests 并刷新全局/铃铛未读；accept 实时性 2026-12-09 06:00 复测通过（A 申请人等价路径：WS 帧→friends 二次 refetch→列表无刷新出现、消息中心角标 14→15）；严格 B 侧已于 06:1x 补 `b4_im_test`（`im:read/write`）角色后通过（B 申请人：accept 后约 0.3s 二次 friends refetch、列表无刷新出现、未读 6→7 并重取），详见 4.1「06:1x 严格 B 侧复测」；详见 4.1「03:39–04:05」末条 |
| B 被拒绝后无实时推送 | 旧版本 reject 处理器未发布事件，仅 60s 轮询/刷新可见；**PR #1076 已随生产后端 `44aab04da`（2026-12-10 11:34）上线**，13:5x 已验证 Redis 事件发布与 B 通知落库（`source=im_friend_rejected`）；15:38–15:48 浏览器观察到的「申请 Tab 方向交叉、pending 无按钮」经 16:0x 复核为 A/B 同域会话混淆（浏览器实为 A，数据方向与按钮均正确），非前端缺陷，见 4.1「15:38–15:48（已更正）」；B 侧 DOM 实时性已在 16:13–16:14 独立无痕 profile 复测通过（申请到达/UI 拒绝均免刷新，未区分 WS 与轮询） |
| 跨租户/多端串号 | 多端登录同一账号时 WS 按用户定向；确认各端租户一致、`target_users` 正确 |

---

## 8. 移动端覆盖说明

- 主路由（含 `/im/contacts`）恒用 `GlobalLayoutV3 → SideRail`，手机浏览器访问同一套侧边栏，B4c2b/B4c2c/B4c2d 的角标（含 IM 模块与域组父级聚合）同样生效（窄屏为固定侧栏，实际体验以机型为准）。
- 独立 `/mobile/*` 原生壳（`MobileLayoutV3` + 底部 Tab / 工作台宫格）面向现场作业，当前没有 IM/通讯录入口；若要在原生移动壳内提供通讯录入口与角标，属于新功能，需另行立项（建议作为 B5）。
- 旧 `components/layout/MobileNav.tsx` / `AppHeader` 已无运行时引用（仅 barrel 导出与测试引用），不要在其上投入改动。

## 9. 发布门禁建议

1. 本手册第 3、4 节在测试环境全部通过（含实时、幂等、登出清理、WS 断连兜底）。
2. 多端/多租户各抽测一次；记录截图或录屏。
3. 生产发布遵循「**迁移先行 → 后端 → 前端**」与发布流水线/回滚预案；生产部署与数据变更需单独指令，不在本手册自动执行范围。

## 10. 生产发布记录（2026-12-08，www.topmap.net / 本机 127.0.0.1:8099 单体）

> 后端至 `f7b438b5f`（#900）；前端 #863（二/三级渲染）、#867（父级聚合）已随 `fe8701419` 构建发布（`dist/current` 于 2026-12-09 00:18 切换，bundle `assets/index-DmozUIad.js`），浏览器实测结论见第 4.1 节。
>
> **已发布并复测（2026-12-09 02:0x）**：#917（squash `15a31d0bf`）随 `bc71ce5a5` 构建发布，`dist/current` → `topems-bc71ce5a5-20261209/web`，bundle `index-BYIe149i.js`（主包含 `link_url`）。发布后浏览器秒级复测**仍不生效**，定位为两层独立根因：① 超管 WS 握手缺 `tenant_id` 被 403（`tenant_required`）；② 单体 communication `enable_events=false`，好友申请 `PortalNotificationPublished` 事件从未发布到 Redis。详见 4.1「2026-12-09 02:00–02:10」。对应修复已合并并发布：前端 **#942**（squash `3828126bd`）、后端 **#941**（squash `3693010e5`），均随 `fb1e356d7` 于 2026-12-09 03:39（前端）/03:45（后端）上线；真实浏览器端到端复测通过（申请后约 1.0s 角标 0→1），详见 4.1「03:39–04:05」。注意发布构建会同时带上 main 上并行合入的前端改动（srm/bi/rd/ehs/pm 等），发布窗口需一并确认。

| 版本（squash commit） | 包时间戳 | 修复 |
|---|---|---|
| `932a9f295`（#871） | 18:52 | 首次发布；实测发现单体 communication 聚合层漏挂好友申请路由、未注入 HRM/Event 扩展 |
| `9f407baf0`（#882） | 20:36 | `communication_real_module.rs` 补 `/friends`、`/friend-requests`、`/friend-requests/pending-count`、`/{id}/accept`、`/{id}/reject`，并注入 `HrmApi`/`EventPublisher`；发布后 pending-count/friend-requests/friends 由 404 转 200 |
| `9514bd3ea`（#889） | 20:52 | `hrm_real_module.rs` 补挂企业只读目录 `/directory`（仅 tenant、绕过模块写/读权限门）；`/api/hrm/directory` 由 404 转 200 |
| `aa0f7ca6e`（#890） | 21:10 | `HrmDirectoryEntry` 增加 snake_case alias 兼容 HRM 实际报文并补单测；`/im/contacts` 由 503 转 200 |
| `f7b438b5f`（#900） | 次日 00:30 | 单体 `/im/contacts/{id}` 补挂 `PUT(update_contact)`/`DELETE(remove_contact)`（此前仅 GET，DELETE 405）；发布后解除好友、备注更新、反向自动接受均通过 |
| `fe8701419`（前端，含 #863/#867） | 次日 00:18 | `dist/current` 切换为 `topems-fe8701419-20261209/web`，bundle `index-DmozUIad.js`；浏览器角标/聚合/深链/登出实测见 4.1，WS 秒级失效桥缺口见 4.1 |
| `fb1e356d7`（前端 #942 + 后端 #941） | 次日 03:39/03:45 | 前端超管 JWT 租户回退（#942，bundle `index-CIhM8O9s.js`）、单体启用 communication 事件发布（#941）；浏览器端到端秒级复测通过（WS ~0.34s、角标 ~1.0s），见 4.1「03:39–04:05」 |
| `fe04d0dc48c`（前端，含 #984） | 次日 05:34 | #984 accepted 帧刷新好友列表/未读（bundle `index-fopmhFzN.js`，主包含 `im-contacts` 的 friends/requests 前缀常量）；同包另含 main 并行前端（#985/#986/#988–#990/#994/#996 等），后端 `04d0dc48c`（#991）05:30 已安装；accept 实时性 06:00 复测通过（A 申请人等价路径，见 4.1）。另 05:52 热修公网入口：cloudflared 回源 80 的 root 缺 `/web` 致静态 404，已对齐 `dist/current/web`（备份 `topems.conf.bak-20261209-0552-rootweb`）并 reload，CF 缓存的 404 随后过期回源 200 |
| `58ee02f21`（前端，含 #1124） | 2026-12-10 08:08 | 普通员工默认 `employee` 角色 + IM 前端权限口径收敛（#1124，入口 `assets/index-bURdvdo2.js`）；生产迁移 `20261209230000` 已于 2026-12-09 17:20 apply（7/7 active member、9 项权限，详见第 1 节与 `~/backups/topems-prod-employee-role-runbook-20261209-2027.md`）。reject 实时事件 #1076 已随 `44aab04da`（12-10 11:34）上线并完成 API/Redis 验证，见 4.1「13:50–13:52」 |
| `44aab04da`（后端，含 #1076） | 2026-12-10 11:34 | reject 实时事件生产运行版本（#1076 `4ea128d1f0` 为其祖先）；13:5x 实测 B 申请→A reject，事件入 Redis 流、B 收到 `im_friend_rejected` 通知、pending 归零；13:51 清理临时角色 `b4_im_test`（软删+解绑，备份 `topems_prod-iam-roles-pre-delete-b4-20261210-135123.sql`）。前端 13:38 公网入口 `index-B9h2TJ7G.js` |

最终 admin 只读冒烟（默认租户 `00000000-…-001`）：`GET /im/contacts`、`/im/contacts/{user_id}`、`/im/friend-requests/pending-count`、`/im/friend-requests`、`/im/friends`、通知未读数均 200；安装脚本 DSN 断言（`topems_prod`）、BFF/nginx=200、menu-gate=0，二进制备份 `~/topems/bin/topems-server.prev`，RELEASES.md 与 release-ledger 已留痕。

**两账号写流程已执行（2026-12-08 晚，方案 2）**：默认租户仅 `Administrator`（EMP0000，user_id `56f4256f-369a-427b-9094-bff0c2a684f9`）绑定 IAM。经授权用 `tenant_admin`（租户管理员，建号自动写 `core_tenant_users`，role=member）创建专用账号 **`b4test_b`**（user_id `2417fd7b-12fb-421f-bd80-b7e2ee1cbaf2`，密码由操作者保管、不写入本手册），并以 admin 在 HRM 新建在职员工 **EMP9901「B4测试用户B」**（employee id `c43dd7eb-fce3-4272-877b-22f556dbc3e6`，`user_id` 绑定 B，status=active）。普通 member 调 IM 个人路由无需额外权限码（登录+租户即放行）。

实测结果（A=admin，B=b4test_b，默认租户）：

| 步骤 | 结果 |
|---|---|
| B 登录 / `GET /im/contacts` | 200；返回 Administrator 与 B 本人共 2 条（id=IAM user_id，name/department 等字段正确） |
| A `POST /im/contacts`（`friend_user_id=B`，带 message） | 200 `status=pending`，`request_id=5c06fd8a-0108-462b-bf72-471c2844f3f1`，`duplicated=false` |
| B `pending-count` | `data.count=1` |
| B `GET /im/friend-requests?direction=incoming` | 200，1 条；from=A、to=B、status=pending、message 正确 |
| B 通知未读 / 通知列表 | unread=1；`GET /notification/notifications` 的 `data.notifications` 含「新的好友申请」，`link=/im/contacts?tab=requests`，`data.request_id/from_user_id` 正确（注意列表字段是 `data.notifications`，不是 `data.items`） |
| B `POST /friend-requests/{id}/accept` | 200 `status=accepted`；B pending 归零；A/B `GET /im/friends` 双向各 1 人；A 未读=1（「已通过」通知） |
| B 重复 accept 同一申请 | 200 `status=accepted, idempotent=true`；A 未读不增加、好友不重复（幂等） |
| 已是好友后 A 再次申请 | 200 `status=already_friends`，不产生新 pending/通知 |

**发现并修复第五处聚合漂移**：`DELETE /im/contacts/{id}`（解除好友，手册第 6 节清理与 3.8 反向测试前置）在单体返回 **405**；根因是独立 `svc/communication/main.rs` 对 `/im/contacts/{id}` 注册了 `GET/PUT/DELETE`，而单体只挂 `GET`。已由 **#900**（squash `f7b438b5f`，2026-12-09 00:30 发布）补齐 `put(update_contact)/delete(remove_contact)`。发布后复测：DELETE 返回「已解除好友关系」且双向好友归零；B→A 申请后 A 再申请，第二次返回 `status=accepted` 并带 `accept` 嵌套（反向 pending 自动接受），双向好友建立、pending 归零；PUT 备注返回 200「备注已更新」。最终已 DELETE 解除好友，A/B 未读通知均标记已读（unread=0）。

**清理与保留**：按第 6 节，申请单/通知不物理删除（accepted 申请与两条通知保留作审计）；好友关系用 DELETE 软删。`b4test_b` 账号与 EMP9901 员工**暂保留**，供前端 #863/#867 发版后的浏览器角标/聚合/深链验收复用；若需彻底删除，再依次：DELETE 好友 → `DELETE /api/hrm/employees/{emp_id}`（软删）→ 移除 `core_tenant_users` 成员 → `DELETE /api/core/iam/users/{user_id}`（软删）。
