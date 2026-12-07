use axum::routing::{delete, get, post, put};
use axum::Router;

use crate::middleware::permission::require_permission;
use crate::modules;
use crate::AppState;

pub fn file_routes(state: &AppState) -> Router<AppState> {
    let read = Router::new()
        .route(
            "/download/{id}",
            get(modules::file::download::download_file),
        )
        .route("/preview/{id}", get(modules::file::download::preview_file))
        .route(
            "/thumbnail/{id}",
            get(modules::file::download::get_thumbnail),
        )
        .route(
            "/thumbnail/{id}/{size}",
            get(modules::file::download::thumbnail_compat),
        )
        .route("/files", get(modules::file::manage::list_files))
        .route("/files/{id}", get(modules::file::manage::get_file))
        .route(
            "/files/{id}/permissions",
            get(modules::file::manage::get_file_permissions),
        )
        .route(
            "/files/shared",
            get(modules::file::manage::get_shared_files),
        )
        .route("/files/search", get(modules::file::manage::search_files))
        // 后端既有统计路由为 /stats；前端 fileApi.getStats 调用 /files/stats。
        // 二者同源（get_file_stats），补一条静态别名对齐前端契约（静态段优先于 {id}）。
        .route("/files/stats", get(modules::file::manage::get_file_stats))
        .route("/stats", get(modules::file::manage::get_file_stats))
        // 业务附件（前端 attachmentApi）
        .route(
            "/attachments",
            get(modules::file::attachment::list_attachments),
        )
        .route(
            "/attachments/{id}",
            get(modules::file::attachment::get_attachment),
        )
        .route(
            "/attachments/{id}/download",
            get(modules::file::attachment::download_attachment),
        )
        .layer(axum::middleware::from_fn_with_state(
            state.clone(),
            require_permission("file:read"),
        ));

    let write = Router::new()
        .route("/upload", post(modules::file::upload::upload_file))
        .route(
            "/upload/multiple",
            post(modules::file::upload::upload_multiple),
        )
        .route("/files/{id}", put(modules::file::manage::update_file))
        .route("/files/{id}/move", post(modules::file::manage::move_file))
        .route("/files/{id}/copy", post(modules::file::manage::copy_file))
        .route(
            "/files/{id}/permissions",
            post(modules::file::manage::set_file_permissions),
        )
        .route("/files/export", post(modules::file::manage::export_files))
        .route(
            "/attachments",
            post(modules::file::attachment::create_attachment),
        )
        .route(
            "/attachments/{id}",
            delete(modules::file::attachment::delete_attachment),
        )
        .layer(axum::middleware::from_fn_with_state(
            state.clone(),
            require_permission("file:write"),
        ));

    let delete_routes = Router::new()
        .route("/files/{id}", delete(modules::file::manage::delete_file))
        .layer(axum::middleware::from_fn_with_state(
            state.clone(),
            require_permission("file:delete"),
        ));

    // 批 B（4.2）：单数 /files/{id}/permission 与复数 /permissions 合并——
    // 统一保留复数 /permissions（set_file_permissions），删除单数 admin 别名路由。

    // 前端契约兜底桩已于 2026-12-06 全量下线（原 38 条 file 子域 stub 清理，未实现端点不再挂载）。

    read.merge(write).merge(delete_routes)
}
