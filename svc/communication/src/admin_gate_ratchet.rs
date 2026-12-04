//! communication 的管理类写门棘轮（B2-1b 第十九批）。
//!
//! ## 为什么这个服务不用子域写门
//!
//! 其它 18 个服务的写门回答「谁能写哪个资源域」。communication 的权限模型不同：
//! 绝大多数写操作是**用户操作自己的数据**（标记自己的通知已读、发自己的邮件、
//! 发自己所在房间的消息、改自己的通知偏好），跨用户/全局的操作才是管理类。
//! 因此它只有一条码 `communication:admin`，以 `admin_only(...)` 挂在
//! MethodRouter 粒度上——同一路径的读/写可分别归类（如 `/notifications` 的 GET
//! 是个人、POST 是管理）。
//!
//! 若强行套 `require_scope_write`，普通用户会在「标记自己的通知已读」上被 403，
//! 属于实质性功能削减。所以本服务保留 `admin_only` 模型，改用本棘轮锁住
//! **管理类写动词不许漏挂门**。
//!
//! ## 什么会被这条棘轮拦下
//!
//! 下表任一 (动词, 路径) 出现在 `main.rs` 却没被 `admin_only(...)` 包住，
//! 说明「跨用户/全局写」被降级成「登录即可」，测试直接失败。
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

/// 必须挂 `communication:admin` 的 (动词, 路径)。
///
/// 判定口径：该操作会写到「不是当前调用者」或「全租户共享」的数据。
/// 同一路径上的个人类动词（如 DELETE `/notification/notifications` 删自己的
/// 全部通知）不在此列。
const ADMIN_ONLY_ROUTES: &[(&str, &str)] = &[
    // 主动推送 / 群发 / 代他人建通知
    ("post", "/notify/send"),
    ("post", "/notify/broadcast"),
    ("post", "/notification/notifications"),
    // 模板（全租户共享）
    ("post", "/notification/notification-templates"),
    ("put", "/notification/notification-templates/{id}"),
    ("delete", "/notification/notification-templates/{id}"),
    // 渠道（全租户共享，含凭据）
    ("post", "/notification/channels"),
    ("put", "/notification/channels/{id}"),
    ("delete", "/notification/channels/{id}"),
    ("post", "/notification/channels/{id}/test"),
    // 归档策略与归档任务（全租户）
    ("put", "/notification/notifications/archive/config"),
    ("post", "/notification/notifications/archive/run"),
    // 批量重发历史邮件（可能覆盖他人邮件）
    ("post", "/mail/emails/resend"),
    // 地理围栏（全租户配置）
    ("post", "/im/locations/geofences"),
    ("put", "/im/locations/geofences/{id}"),
    ("delete", "/im/locations/geofences/{id}"),
];

fn main_rs() -> &'static str {
    include_str!("main.rs")
}

fn match_paren(src: &str, open: usize) -> usize {
    let mut depth = 0usize;
    for (offset, ch) in src[open..].char_indices() {
        match ch {
            '(' => depth += 1,
            ')' => {
                depth -= 1;
                if depth == 0 {
                    return open + offset;
                }
            }
            _ => {}
        }
    }
    src.len() - 1
}

/// 把 `.route(...)` 调用切成 (path, 调用体相对起点, 调用体)。
fn route_calls(src: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut idx = 0usize;
    while let Some(pos) = src[idx..].find(".route(") {
        let open = idx + pos + ".route".len();
        let close = match_paren(src, open);
        let call = &src[open..=close];
        if let Some(q1) = call.find('"') {
            if let Some(q2) = call[q1 + 1..].find('"') {
                out.push((call[q1 + 1..q1 + 1 + q2].to_string(), call.to_string()));
            }
        }
        idx = close + 1;
    }
    out
}

/// 调用体里被 `admin_only(...)` 包住的字节区间。
fn gated_ranges(call: &str) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    let mut idx = 0usize;
    while let Some(pos) = call[idx..].find("admin_only(") {
        let open = idx + pos + "admin_only".len();
        let close = match_paren(call, open);
        out.push((open, close));
        idx = close + 1;
    }
    out
}

/// 调用体里所有 `<verb>(` 的字节位置。
fn verb_positions(call: &str) -> Vec<(&'static str, usize)> {
    let mut out = Vec::new();
    for verb in ["post", "put", "patch", "delete"] {
        let needle = format!("{verb}(");
        let mut idx = 0usize;
        while let Some(pos) = call[idx..].find(&needle) {
            let at = idx + pos;
            // 避免把 `.post(` 之外的 `xxx_post(` 当作动词：要求前一个字符不是标识符
            let prev = call[..at].chars().last();
            let boundary = prev
                .map(|c| !c.is_alphanumeric() && c != '_')
                .unwrap_or(true);
            if boundary {
                out.push((verb, at));
            }
            idx = at + needle.len();
        }
    }
    out
}

#[test]
fn admin_only_routes_are_gated() {
    let src = main_rs();
    let calls = route_calls(src);
    assert!(!calls.is_empty(), "未解析到任何 .route(...)");

    let mut missing = Vec::new();
    for (verb, path) in ADMIN_ONLY_ROUTES {
        let mut found = false;
        for (call_path, body) in &calls {
            if call_path != path {
                continue;
            }
            let gated = gated_ranges(body);
            for (v, at) in verb_positions(body) {
                if v != *verb {
                    continue;
                }
                found = true;
                let inside = gated.iter().any(|(s, e)| at > *s && at < *e);
                if !inside {
                    missing.push(format!("{verb} {path}"));
                }
            }
        }
        if !found {
            missing.push(format!("{verb} {path}（路由不存在，需同步本表）"));
        }
    }
    missing.sort();
    missing.dedup();
    assert!(
        missing.is_empty(),
        "以下管理类写路由未挂 communication:admin：{missing:?}"
    );
}

#[test]
fn admin_only_uses_the_real_permission_code() {
    assert!(
        main_rs().contains(r#""communication:admin""#),
        "admin_only 必须校验 communication:admin（权限字典唯一的管理码）"
    );
}
