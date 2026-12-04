# B2-1b 第二十六批：portal 写门与 GraphQL 授权

日期：2026-12-04
服务：`portal`（100 条 REST 路由 / 1 个权限码 / 109 个 GraphQL mutation）

## 一、portal 的真实形态：四个面，不是一张表

portal 是 BFF，路由没法按「路径前缀 → 资源域」切：同一个 `/api/portal` 前缀下混着
个人自服务、管理后台、运维控制台和 GraphQL 聚合入口。切门只能按**面**切：

| 面 | Router | 挂什么 | 内容 |
| --- | --- | --- | --- |
| 个人自助 | `personal_routes` | 仅 auth（无码） | 待办、通知、设置、快捷访问、导航置顶、公告/帮助的读 |
| 管理面 | `admin_routes` | `portal:admin` | 公告增删改置顶 |
| 运维面 | `admin_ops_routes` | `portal:admin` | 监控、告警、部署、网关、schema 版本等 17 个运维模块 |
| GraphQL | `graphql_ops_routes`（本批新增）+ `/api/portal/graphql` | `portal:admin`（本批新增） | 安全开关、黑白名单、字段权限、掩码、审计、查询治理 |

个人面不挂码是**正确的**：那一组要 `portal:admin` 会让所有普通用户 403（2026-10-24 P2-4 已修过一次）。
它的隔离靠 `claims.sub`，不靠权限码。

## 二、本批修的三件事

### 1. 12 条运维写端点重新裸奔（主链，仅 auth）

V59/V60 往后加的 GraphQL 安全/运维端点直接链在 `app` 主链上，只有最外层
`auth_middleware` 兜底 —— 任意已登录用户可以：

- `POST /api/portal/graphql/whitelist/add`：把任意查询哈希加进白名单（放开 APQ 限制）；
- `POST /api/portal/graphql/security/blacklist/remove`、`/add`：操控 IP 黑名单；
- `POST|DELETE /api/portal/graphql/security/field-permissions`：给自己放行字段；
- `POST|DELETE /api/portal/graphql/security/masking-rules`：去掉脱敏；
- `PUT /api/portal/graphql/security/config`：关掉字段权限 / 掩码 / 审计总开关；
- `POST /api/portal/graphql/ops/discovered-queries/{hash}/approve`：批准自己发现的查询。

处理：整段（25 条 route，含同组的读端点）从 `app` 主链摘出为 `graphql_ops_routes`，
在 `admin_ops_routes` 挂 layer **之前** merge，两层一起套
`portal:admin → tenant → auth`。URL 零变更。

### 2. GraphQL 109 个 mutation 完全没有授权

`POST /api/portal/graphql` 是单一入口，外层只有认证；`MutationRoot` 上 109 个字段里
除 3 个个人待办外全是管理动作，而且 `createEntity / updateEntity / deleteEntity` 会以
`portal-service` 身份携带 `FEDERATION_WRITE_PERMS`（`erp:admin` / `crm:admin` / …）打到下游 ——
**任意已登录用户可以借 GraphQL 提权执行下游管理员写**，下游所有写门在这条路径上全部失效。

处理：新增 `svc/portal/src/graphql_authz.rs`，用 async-graphql 的 `Extension::resolve`
做**单点、默认拒绝**的拦截：

- `parent_type == "MutationRoot"` 的字段，除 `PERSONAL_MUTATIONS`
  （`createTodo` / `completeTodo` / `deleteTodo`）外一律要求 `portal:admin`；
- 新增 mutation 无需登记，默认落到「要 portal:admin」，漏配即关闭而不是漏配即开洞；
- handler 里把 `Claims` 注入 GraphQL data（`inner.data(claims)`），缺身份时 mutation 一律拒绝。

**踩到的坑**：`ResolveInfo::parent_type` 是 Rust 类型名 `"MutationRoot"`，不是 GraphQL 的
`"Mutation"`。第一版按 `"Mutation"` 写，guard 编译通过、单测全绿、运行时静默不生效 ——
是端到端用例（构造空 schema 跑 `mutation { resetGraphqlMetrics }`，断言错误里出现
`portal:admin`）抓出来的。该常量已单列 + 单独断言。

### 3. GraphQL 待办不认人

`createTodo(userId)` 直接采信客户端传入的 `user_id`（缺省落 `"system"`），
`completeTodo` / `deleteTodo` 只按 `id + 租户` 更新 —— 同租户任意成员可替别人建、完成、
删除待办。REST 侧（`modules/todos.rs`）早就按 `claims.sub` + `AND user_id = $2` 做了，
是 GraphQL 另起一套实现漏掉。

处理：抽出 `actor_id(ctx)`，`createTodo` 忽略客户端 `user_id`、恒用 `claims.sub`；
complete / delete 补 `AND user_id = $2`。存量数据无需迁移（user_id 一直有值，只是没校验）。

## 三、棘轮（`svc/portal/src/gate_ratchet.rs`，6 条）

1. 每个 REST 写方法必须落在 admin 组；落在 personal 组的必须在该组个人路径白名单内；
   落在主链的只允许 `/api/portal/graphql`。
2. personal 组不得出现运维前缀（`/monitoring`、`/deploy`、`/gateway`、`/audit`、
   `/governance`、`/federation`、`/cdn`、`/schema-version`）。
3. GraphQL 授权扩展必须注册进 schema、`claims` 必须注入、`graphql_ops_routes`
   必须真的 merge 回 admin 栈（三条缺一条就退回裸奔/全员拒绝）。
4. `PERSONAL_MUTATIONS` 每个名字必须真实存在于 `MutationRoot`（防改名后留死条目），
   且除白名单外不得再出现 `*Todo` 字段（新增个人 mutation 必须显式登记）。
5. `admin_ops_routes` 与 `graphql_ops_routes` 不得有同 path 同 method（merge 会 panic）。
6. `MUTATION_PARENT_TYPE == "MutationRoot"`。

## 四、口径与遗留

- **个人面注解漂移（未修）**：`personal_routes` 里大量端点注解仍写着
  `portal:notification:read` / `portal:quick-action:write` 这类码，运行时并不校验
  （个人组只有 auth）。属「注解谎报」，不是越权；改动会牵动 openapi 契约，单独批处理。
- **`service_token` 降级匿名（未修）**：`graphql_helpers::service_request` 在签发失败时
  退回匿名调用。写路径更该 fail-closed，但影响面覆盖联邦读写两条链，需先确认
  `SERVICE_JWT_SECRET` 的初始化时机（嵌入 / 独立部署两条路径），单独立项。
- `notifications` / `quick_actions` 是纯 BFF 代理，按 `headers` 透传 bearer 到下游，
  隔离由下游负责，本批未改。
