# SCM 服务（svc/scm）

采购/供应商域服务。本目录的路由与 `docs/api/openapi.json` 之间存在**双向棘轮**：
新增端点若没进 spec，`cargo test -p topems-scm --test openapi_route_parity` 立刻失败。

## 新增端点必做三件事

1. **handler 用 `pub(crate) async fn`**
   utoipa 只收集对文档可见的函数；写成私有 `async fn` 时注解会被静默丢弃，
   表现为「代码里有注解、spec 里没有」。
2. **加 `#[utoipa::path(...)]`**
   `security` 必须写真实权限码：读端点 `scm:<域>:read`、写端点 `scm:<域>:write`、
   审批类 `scm:<域>:approve`。`operation_id` 全局唯一（建议 `scm_<模块>_<动作>`）。
3. **在 `src/modules/openapi.rs` 的 `paths(...)` 里注册**
   写成 `crate::modules::<模块>::<函数>,`，不要漏；漏了同样只有 live 没有 spec。

## 提交前自检（10 秒，不连库、不需要 DB）

```bash
cargo fmt -p topems-scm
cargo test -p topems-scm --test openapi_route_parity
```

棘轮扫描 `src/modules/*.rs` 里的 `.route("<path>")`，拼上 `/api/scm` 后要求全部出现在
`ScmApiDoc::openapi().paths` 中（`/api`、`/health` 豁免）。**不要靠 CI 兜**：CI 被并行推送
取消时看不出问题，本地 10 秒就能发现。

写门另有一层棘轮：`src/modules/scopes.rs` 的 `WRITE_SCOPES` 必须覆盖每个新路径前缀，
否则写门会按最长前缀匹配失败（测试同样在 `cargo test -p topems-scm` 内）。

## 改了注解才需要重生成契约

```bash
cargo run -q -p topems-server --bin openapi-gen     # 输出单行压缩 JSON
python3 -c "import json;d=json.load(open('docs/api/openapi.json'));open('docs/api/openapi.json','w').write(json.dumps(d,ensure_ascii=False,indent=2)+'\n')"
node scripts/ci/check-openapi-coverage.cjs          # 基线模式：待办必须为 0
node scripts/generate-inventory.mjs
```

## 三个坑

- **gen 是 prune 模式**：以代码声明集为准裁掉 spec 多余项。注解或注册缺失不会报错，
  而是直接把既有条目**删掉**。重生成后必须比对 before/after 的 `paths` 集合，
  `removed` 必须为空、`added` 符合预期。
- **spec 是 base 优先的手工基线**：修改已有条目的 `security`/描述不会自动生效，
  必须同步手改 `docs/api/openapi.json`（gen 会保留手工值）。
- **尾斜杠/嵌套 nest**：真实路由带尾斜杠（例如 `.nest("/connections/{id}")` 下挂 `"/"`）时，
  AST 归一后与 spec 对不上，需要补 doc 别名函数并在 `openapi.rs` 用**裸名**注册
  （加 `crate::openapi::` 前缀会编译失败）。先例见 `svc/integration/src/openapi.rs` 的
  `_doc_integration_external_erp_connections_id_{get,put,delete}`。
