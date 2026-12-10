//! OpenAPI 文档路由
//!
//! 提供 OpenAPI JSON 规范和交互式 API 文档查看器：
//! - `/swagger-ui`：Swagger UI（自托管资源，不依赖 CDN，utoipa-swagger-ui）
//! - `/api-docs`：Redoc 渲染页（CDN）
//! - `/api-docs/openapi.json`：OpenAPI 3.0 JSON 规范

use axum::http::StatusCode;
use axum::response::{Html, IntoResponse, Json, Response};
use axum::routing::get;
use axum::Router;
use utoipa::OpenApi;
#[cfg(feature = "swagger-ui")]
use utoipa_swagger_ui::SwaggerUi;

use crate::modules::openapi::IamApiDoc;
use crate::AppState;

/// OpenAPI JSON 规范端点
///
/// 返回完整的 OpenAPI 3.0 JSON 规范，可用于：
/// - Swagger UI / Redoc / Postman 等工具导入
/// - 前端代码生成
/// - API 文档自动化
async fn openapi_json() -> Response {
    let spec = IamApiDoc::openapi();
    // 序列化失败不能回一个空 `{}` 冒充「规范就长这样」
    match serde_json::to_value(&spec) {
        Ok(v) => Json(v).into_response(),
        Err(e) => {
            tracing::error!("序列化 OpenAPI 规范失败: {}", e);
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(serde_json::json!({
                    "code": 500,
                    "success": false,
                    "message": "序列化 OpenAPI 规范失败"
                })),
            )
                .into_response()
        }
    }
}

/// 交互式 API 文档查看器（Redoc）
///
/// 使用 Redoc CDN 渲染 OpenAPI 文档，提供：
/// - 美观的三栏布局
/// - 实时搜索
/// - 请求/响应示例
/// - 代码示例生成
async fn api_docs() -> Html<String> {
    let html = r#"<!DOCTYPE html>
<html lang="zh-CN">
<head>
    <meta charset="UTF-8">
    <meta name="viewport" content="width=device-width, initial-scale=1.0">
    <title>TOPEMS API 文档</title>
    <link rel="icon" href="data:image/svg+xml,<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 100 100'><text y='.9em' font-size='90'>📚</text></svg>">
    <style>
        * { margin: 0; padding: 0; box-sizing: border-box; }
        body { font-family: -apple-system, BlinkMacSystemFont, 'Segoe UI', Roboto, sans-serif; }
        .header {
            background: linear-gradient(135deg, #667eea 0%, #764ba2 100%);
            color: white;
            padding: 20px 30px;
            display: flex;
            justify-content: space-between;
            align-items: center;
            box-shadow: 0 2px 10px rgba(0,0,0,0.1);
        }
        .header h1 { font-size: 24px; font-weight: 600; }
        .header .info { font-size: 14px; opacity: 0.9; }
        .header .links a {
            color: white;
            text-decoration: none;
            margin-left: 20px;
            padding: 6px 12px;
            background: rgba(255,255,255,0.2);
            border-radius: 4px;
            font-size: 13px;
            transition: background 0.2s;
        }
        .header .links a:hover { background: rgba(255,255,255,0.3); }
        #redoc-container { height: calc(100vh - 70px); }
    </style>
</head>
<body>
    <div class="header">
        <div>
            <h1>📚 TOPEMS API 文档</h1>
            <div class="info">统一核心服务 API · v1.0.0</div>
        </div>
        <div class="links">
            <a href="/api-docs/openapi.json" target="_blank">📄 OpenAPI JSON</a>
            <a href="/health" target="_blank">❤️ 健康检查</a>
        </div>
    </div>
    <div id="redoc-container"></div>
    <script src="https://cdn.jsdelivr.net/npm/redoc@latest/bundles/redoc.standalone.js"></script>
    <script>
        Redoc.init(
            '/api-docs/openapi.json',
            {
                scrollYOffset: 70,
                theme: {
                    colors: {
                        primary: { main: '#667eea' },
                        http: {
                            get: '#61affe',
                            post: '#49cc90',
                            put: '#fca130',
                            delete: '#f93e3e',
                        }
                    },
                    typography: {
                        fontSize: '14px',
                        headings: { fontFamily: 'inherit' }
                    }
                }
            },
            document.getElementById('redoc-container')
        );
    </script>
</body>
</html>"#;
    Html(html.to_string())
}

/// 注册 OpenAPI 文档路由
///
/// `swagger-ui` feature 关闭时（`topems-server` 聚合层即以 `default-features = false`
/// 引用本 crate，避免构建期联网下载资源）不注册 `/swagger-ui`，其余文档端点不变。
pub fn openapi_routes() -> Router<AppState> {
    let router = Router::new()
        .route("/api-docs", get(api_docs))
        .route("/api-docs/openapi.json", get(openapi_json))
        // 兼容常见路径
        .route("/docs", get(api_docs))
        .route("/docs/openapi.json", get(openapi_json))
        .route("/swagger", get(api_docs))
        .route("/swagger.json", get(openapi_json));

    // Swagger UI：自托管交互式调试页（utoipa-swagger-ui，无需外网 CDN）。
    // utoipa-swagger-ui 10 的 .url() 第二参数为 OpenApi 实例（SwaggerUi 自行托管 spec），
    // spec 路径放在 SwaggerUi 前缀下，避免与现有 /api-docs/openapi.json（Redoc 用）路由冲突。
    #[cfg(feature = "swagger-ui")]
    let router = router.merge(
        SwaggerUi::new("/swagger-ui")
            .url("/swagger-ui/api-docs/openapi.json", IamApiDoc::openapi()),
    );

    router
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]
mod tests {
    use super::*;

    #[test]
    fn test_openapi_spec_generation() {
        let spec = IamApiDoc::openapi();
        let json = serde_json::to_string_pretty(&spec).expect("Failed to serialize");
        assert!(json.contains("openapi"));
        assert!(json.contains("TOPEMS"));
        assert!(json.contains("paths"));
    }
}
