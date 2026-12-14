# IM 通讯录接入 HRM 企业目录设计（2026-12-08）

> 状态：已定稿（方案 A）。关联 #62（OpenAPI 空 security 收口）、台账 `config/openapi-security-exemptions.json`。
> 适用服务：`svc/hrm`（目录提供方）、`svc/communication`（IM 通讯录消费方）。

## 1. 背景与现状（取证结论）

communication 的 IM 联系人/分组共 9 个 handler 已挂路由（`svc/communication/src/main.rs:284-298`），但全部返回 `501`，文案为“待连通 HRM 通讯录服务”：

| 方法/路径 | handler | 位置 |
|---|---|---|
| GET `/im/contacts` | `list_contacts` | `im.rs:490` |
| POST `/im/contacts` | `add_contact` | `im.rs:507` |
| GET `/im/contacts/{id}` | `get_contact` | `im.rs:1189` |
| PUT `/im/contacts/{id}` | `update_contact` | `im.rs:1209` |
| DELETE `/im/contacts/{id}` | `remove_contact` | `im.rs:1199` |
| GET `/im/contact-groups` | `list_contact_groups` | `im.rs:986` |
| POST `/im/contact-groups` | `create_contact_group` | `im.rs:993` |
| PUT `/im/contact-groups/{id}` | `update_contact_group` | `im.rs:1003` |
| DELETE `/im/contact-groups/{id}` | `delete_contact_group` | `im.rs:1014` |

补充事实：

- **无本地联系人表**：`im.contact_groups`、`im.friends` 等在 `database/migrations/20260908000012_dead_tables_cleanup.sql:42` 作为死表删除；现存 `crm.contacts`、`erp.addressbook_*` 是客户/地址簿，与 IM 好友无关。
- **communication 无出站 HRM 客户端**：`reqwest` 仅用于 web_push/webhook；`Cargo.toml` 未依赖 `topems-shared-service-client`。
- **HRM 现有员工接口不适合直接给 IM**：`GET /api/hrm/employees`（`svc/hrm/src/modules/employee.rs:29`）要求 `hrm:employee:read`，走租户 RLS，且服务端会解密手机号/邮箱/身份证（`employee_service.rs:98-102`、`models/employee.rs:104-157`），返回全字段。
- `hrm.employees.user_id` 为 `Option<Uuid>`（`models/employee.rs:91`）：未开通系统账号的员工不能作为 IM 会话方（IM 消息/在线状态以 IAM `user_id` 为准）。
- **前端零调用**：`apps/web` 仅 `module-configs/im/config.ts:72-75` 注释说明“聊天界面未做”，无 `api/im` contacts 请求；移动端命中的 `listContacts` 是 CRM 客户联系人（已删）。coverage 基线将这些路径登记为 `stub-compat`（历史兜底、非对外契约）。

## 2. 目标与非目标

### 目标

1. IM“通讯录”以 **HRM 企业员工目录为唯一数据源**，支持按姓名/工号搜索、按部门过滤、分页、查看单人详情。
2. 仅返回 IM 发起会话所需的**最小非敏感字段**，复用 HRM 租户隔离与认证，不新增跨租户提权通道。
3. 明确个人好友/分组写能力的状态：当前不实现，契约层诚实标注 `501`/`deprecated`，不物理删除路由（兼容旧端与历史契约）。
4. 无数据库迁移、无新表；可按服务独立部署、独立回滚。

### 非目标（本期不做）

- 不做个人好友关系、好友申请（accept/reject）、自定义分组、分组成员管理（方案 B，见第 8 节）。
- 不做 IM 聊天前端页面（当前前端未立项，见 `module-configs/im/config.ts`）。
- 不做通讯录的实时在线状态聚合（在线状态沿用既有 `GET /im/online-status/{user_id}`，由前端按需查询，避免 N+1）。
- 不做员工头像上传/存储（HRM 无头像列时返回 `null`，前端用姓名首字占位）。

## 3. 方案选型

- **方案 A（采用）：企业目录只读。** HRM 新增精简目录端点；communication 以**用户身份**（透传 JWT 与 `x-tenant-id`/`x-company-id`）调用，复用 HRM 认证、租户、RLS 与字段加密边界。
- 方案 B（预留）：个人好友/分组关系链。需在 communication 重建带 RLS 的 `im_contacts`/`im_contact_groups`/`im_contact_group_members`/`im_friend_requests` 等表，HRM 仅做资料补全。待产品明确“好友/分组”诉求后单独立项。

> 不采用“communication 直连 HRM 库 / 服务令牌提权”：前者绕过字段加密与 RLS 边界，后者会让 IM 用户获得跨租户读取能力，均不符合最小权限。

## 4. 详细设计

### 4.1 HRM：精简目录端点

新增 `GET /api/hrm/directory`（`svc/hrm/src/modules/directory.rs`，在 `modules/mod.rs` 注册并 merge）。

**权限与租户（确定性默认）**

- 复用 bootstrap 全局 JWT 认证与 `tenant_middleware`（注入 claims、租户上下文、RLS 事务）。
- **不挂** `require_module_access("hrm")` / `require_scope_write`：企业通讯录是所有登录用户的基础能力，不应要求 IM 角色额外拥有 `hrm` 模块权限；GET 本就不触发写 scope。
- 实现方式：在 `svc/hrm/src/main.rs` 现有 `protected_routes`（tenant+scope+module 三层）之外，新增 `directory_routes`（仅 tenant 层），与 `public_routes`、`protected_routes` 一并交给 `build_application`。实施时以 bootstrap 实际中间件顺序为准，并用 `cargo check` + 契约/鉴权测试确认未绕过 JWT。
- 若安全评审要求“仅 `hrm:employee:read` 可见”，在 handler 开头加 `check_permission(&state.db, &claims, ModulePermission::EmployeeRead)` 即可，DTO/SQL 不变（一行开关）。

**查询参数**

| 参数 | 类型 | 默认 | 说明 |
|---|---|---|---|
| `keyword` | string | 无 | 匹配 `name`（按 locale 取 `name_en`）/`employee_number`，ILIKE 模糊 |
| `department_id` | uuid | 无 | 部门过滤 |
| `page` / `page_size` | i64 | 1 / 20（上限 100） | 分页 |
| `include_inactive` | bool | false | 是否包含离职/停用员工；默认仅 `status='active'` |
| `user_id` | uuid | 无 | 精确按 IAM 用户过滤（供 `GET /im/contacts/{id}` 使用） |

**返回 DTO（字段白名单，禁止返回手机/邮箱/身份证/薪资/地址等）**

```json
{
  "items": [
    {
      "user_id": "uuid（非空，仅返回已开通账号的员工）",
      "employee_id": "uuid",
      "name": "张三",
      "department_id": "uuid|null",
      "department_name": "研发部",
      "position": "高级工程师",
      "avatar_url": null
    }
  ],
  "total": 123,
  "page": 1,
  "page_size": 20
}
```

**SQL（在 `employee_service.rs` 增加 `list_directory`，或在 directory 模块内用 `RlsTxnCell` 事务执行；沿用现有租户/超管口径）**

```sql
SELECT e.user_id, e.id AS employee_id,
       CASE WHEN $locale = 'en' THEN COALESCE(e.name_en, e.name) ELSE e.name END AS name,
       e.department_id, d.name AS department_name, e.position
FROM hrm.employees e
LEFT JOIN hrm.departments d ON e.department_id = d.id
WHERE e.deleted_at IS NULL
  AND e.user_id IS NOT NULL
  AND ($tenant = '00000000-0000-0000-0000-000000000000' OR e.tenant_id = $tenant)
  AND ($include_inactive OR e.status = 'active')
  AND ($keyword IS NULL OR e.name ILIKE $kw OR e.employee_number ILIKE $kw)
  AND ($department_id IS NULL OR e.department_id = $department_id)
  AND ($user_id IS NULL OR e.user_id = $user_id)
ORDER BY e.name ASC
LIMIT $page_size OFFSET $offset;
```

`total` 用同条件 `COUNT(*)`。**不调用 `decrypt_fields`**（查询列不含任何加密字段）。超管（`claims.is_superuser`）沿用现有 `tenant_id=Nil` 跨租户口径；普通用户强制 claims 租户。

**OpenAPI**：在 HRM `openapi.rs` 注册 `DirectoryEntry`/`DirectoryPage` schema 与 `GET /directory`（`security(("BearerAuth" = []))`，与现有 JWT-only 口径一致；该端点是“认证即可”，无 OAuth scope，不硬造 `hrm:employee:read`）。同步 `docs/api/openapi.json`（紧凑单行写回，见第 6 节）。

### 4.2 communication：用户身份客户端接线

1. `svc/communication/Cargo.toml` 增加 `topems-shared-service-client = { workspace = true }`。
2. 在 `ApiState`（`main.rs`）注入 `TypedServiceClient<HrmApi>`：
   - `TypedServiceClient::<HrmApi>::from_env_default()`（读取 `HRM_SERVICE_URL`，默认 `http://localhost:8020`，定义见 `lib/shared-service-client/src/service_client/api/hrm_api.rs:9-15`）。
   - **不使用** `with_service_token` 提权；运行时按请求用 `user_scoped_client`（范式：`svc/mobile/src/modules/service_proxy.rs:17-47`）复制干净客户端并注入当前用户 Bearer 与 `x-tenant-id`/`x-company-id`。
3. 扩展 `HrmApi`（`hrm_api.rs`）：新增 `list_directory(query)` 与 `get_directory_by_user(user_id)`，请求 `/directory`，返回强类型 `DirectoryPage`（在 shared crate 定义，供 communication 反序列化）。
4. handler 改造（`im.rs`）：
   - `list_contacts`：提取 `Claims`/`HeaderMap`/分页与关键词参数 → 构造用户身份 client → 调 `list_directory` → 映射为 IM 联系人视图（`id=user_id`、`name`、`department`、`position`、`avatar_url`），包成统一 `ApiResponse`/`ok`。
   - `get_contact`：路径 `{id}` 解释为 **user_id**（当前无真实数据、无兼容负担），调 `user_id` 精确查询；未找到返回 404。
   - 错误映射：HRM `401/403` → 透传/映射为 403（“无通讯录访问权限”）；HRM 不可达/5xx/超时 → `503`（“通讯录服务暂不可用”），**不再返回 501 伪装“未实现”**。
   - 入参校验：`keyword` 长度、分页上限、`user_id` UUID 解析（复用 `svc::parse_uuid`）。
5. 在线状态不聚合：前端对每个联系人按需调既有 `/im/online-status/{user_id}`。

### 4.3 写端点处置（不物理删除）

`POST/PUT/DELETE /im/contacts`、`POST/PUT/DELETE /im/contact-groups` 及 `PUT/DELETE /im/contact-groups/{id}`：

- 运行时维持 `501`（handler 不变，避免旧端误删/误改）。
- OpenAPI 标注 `deprecated = true`，补 `501` 响应与描述：“企业通讯录为只读目录；个人好友/分组能力尚未开放，请勿调用。”
- 台账 `config/openapi-security-exemptions.json` 对应 5 条写桩 `note` 更新为“方案 A：只读企业目录；写端点 deprecated/501，待方案 B 个人好友关系链立项”。
- coverage `stub-compat` 登记保持不变（历史兜底路由，非对外契约）。

### 4.4 配置与部署

- 新增/确认环境变量：`HRM_SERVICE_URL`（communication → HRM，默认 `http://localhost:8020`）。
- 不新增服务令牌、不新增 DB 迁移、不新增密钥。用户 token 透传，因此不存在 #699 中 `BACKFILL_TOKEN` 类“普通 JWT 被服务门拒绝”的发布风险。
- 独立部署：确保 communication 与 HRM 共享同一 `JWT_SECRET`（用户 token 可被 HRM 校验）、网络可达 `HRM_SERVICE_URL`、租户头透传链路（网关/Ingress 保留 `x-tenant-id`）。

### 4.5 数据模型

无迁移。只读 `hrm.employees` + `hrm.departments`（均已存在）。`user_id` 可空，目录查询显式过滤 `IS NOT NULL`。

## 5. API 契约（communication 对外）

`GET /api/communication/im/contacts?keyword=&department_id=&page=1&page_size=20`

```json
{
  "code": 0,
  "message": "success",
  "data": {
    "items": [
      { "id": "user-uuid", "name": "张三", "department": "研发部",
        "position": "高级工程师", "avatar_url": null }
    ],
    "total": 1, "page": 1, "page_size": 20
  }
}
```

`GET /api/communication/im/contacts/{user_id}`：返回单个联系人；不存在 `404`；HRM 故障 `503`。

## 6. 实施与验证

- 编译：`export PATH="$HOME/.cargo/bin:$PATH"`；`cargo check -p topems-hrm`、`cargo check -p topems-communication`；签名变更时 `cargo test -p <crate> --no-run`（本机无 DB，不跑集成测试）。
- 纯函数单测：目录 DTO 字段白名单映射、分页/关键词参数构造、HRM 错误到 HTTP 状态码映射、`user_id` 解析。
- OpenAPI：`docs/api/openapi.json` 为单行紧凑 JSON（无末尾换行），用 Python `json.dumps(..., ensure_ascii=False, separators=(",", ":"))` 结构化写回并先做 round-trip 字节校验；禁止 `indent=2`。openapi-gen 对已存在 operation 的 security/responses 为 base 优先，故新增/修改 operation 必须手动同步 JSON。
- 门禁：`python3 scripts/ci/check-openapi-security-ratchet.py --check`（预期仍 71=71 jwt_only / 0 blocked；新增 directory 为 JWT-only 需登记台账）、`--selftest`、`node scripts/ci/spec-doc-placeholder-check.mjs`、coverage 脚本无新增待办/extra。
- 集成验证（有 DB/预发环境）：普通用户（无 hrm 模块权限）可查目录且不含敏感字段；跨租户不可见；`user_id` 为空的员工不出现；分页/搜索/部门过滤正确；HRM 停服时 communication 返回 503。

## 7. PR 拆分（每批独立可合并）

1. **PR1 设计与契约诚实化**：本设计文档；5 个写端点 OpenAPI `deprecated`+`501`、台账 note 对齐。零运行时行为变化。
2. **PR2 HRM 目录端点**：`directory` 模块 + SQL/DTO/路由/OpenAPI/单测 + 台账新增 1 条 jwt_only（`GET /api/hrm/directory`）。向后兼容，先部署。
3. **PR3 communication 接线**：依赖、`HrmApi` 扩展、用户身份 client、`list/get_contacts` 落地、错误映射、OpenAPI/台账/coverage。HRM 部署后再发布 communication。
4. （可选，前端立项后）IM 通讯录页面与聊天界面。

## 8. 方案 B 预留（个人好友/分组，本期不做）

若产品确认需要“我的好友、自定义分组、好友申请”：在 communication 新建带 RLS 的 `im_contacts`（user_id、friend_user_id、备注、分组 id）、`im_contact_groups`（user_id、name、sort）、`im_contact_group_members`、`im_friend_requests`（from/to、status、消息）等表与迁移；HRM 目录仅用于资料补全与搜索。届时写端点由 501 转为真实实现，并重新评估 security scope（`communication:write` 等）。

## 9. 发布与回滚

- 发布顺序：HRM（新增端点，无副作用）→ communication（切换数据源）。
- 回滚：communication 回退到上一镜像即恢复 501；HRM 新增端点保留无副作用，无需回滚数据库（无迁移）。
- 安全评审点：directory 对所有登录用户开放“姓名/部门/职位”精简字段；若需收紧为 `hrm:employee:read`，按 4.1 一行切换并在发布说明标注。
