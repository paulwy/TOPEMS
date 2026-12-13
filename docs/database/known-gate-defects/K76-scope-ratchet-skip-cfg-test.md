# K76 `scopes::tests::every_route_maps_to_a_scope` 把测试桩里的路由当成真实路由 → 恒红 — 已修（2026-12-13 登记）

- **状态**：RESOLVED
- **登记日期**：2026-12-13
- **现象**：`#1719` 的 run `49167986741`（head `970d1dee1`）里 `Rust Tests` 只剩一条红：`topems-integration scopes::tests::every_route_maps_to_a_scope`，断言文案列出 `"/api/ehs/api/internal/ehs/alerts/integration"`、`"/api/ehs/api/internal/ehs/hazards/integration"` 两条「未映射到子域写门」。
- **根因**：`all_route_paths()` 递归扫 `src/*.rs` 全部文本，包括 `#[cfg(test)]` 模块；`qms_lims_ehs.rs` 的 mock EHS 桩服务为了模拟网关前缀，注册了 `.route("/api/ehs/api/internal/ehs/…/integration")`。那不是本服务的路由，却和真路由同形，于是被判定为漏映射。属棘轮误报，不是权限缺口。
- **判定法**：失败集合恰好是这两条 `/api/ehs/api/internal/ehs/*/integration`、且 `svc/integration/src/qms_lims_ehs.rs` 里它们只出现在 `#[cfg(test)]` 的 `start_mock_ehs()` 中 → 本条。
- **处置**：`all_route_paths()` 先按行截断到第一个独占一行的 `#[cfg(test)]`，再去扫 `.route/.nest`（路由装配点都在测试模块之前）。本地 `cargo nextest run -p topems-integration scopes::` 4/4 通过。
- **边界**：这是「按文本扫」的固有代价——`#[cfg(test)]` 之外的字符串常量（如错误信息里写路由）仍可能被当成路由。彻底做法是扫 AST（syn）；本轮先按行截断，够用且可回退。
