//! AI 代码助手（真调模型）
//!
//! 2026-12-15 接真：此前五个端点返回的是硬编码文案（"修复了潜在的空值问题"、
//! 固定评分 80、"Optimized code" 前缀拼接），不看输入也不接模型——前端页面在此之上
//! 又叠了一层 setTimeout 伪造。现改为调用 `UnifiedAIClient`（配置来自环境变量
//! `AI_PROVIDER` / `AI_BASE_URL` / `AI_API_KEY` / `AI_MODEL`，默认本地 Ollama）。
//!
//! 模型不可用时返回 503，并说明缺什么配置；不再用模板/固定话术冒充模型输出。

use axum::{extract::Extension, Json};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use topems_shared_ai::ai_client::config::load_config_from_env;
use topems_shared_ai::ai_client::providers::create_client;
use topems_shared_ai::ai_client::{ChatMessage, UnifiedAIClient};
use topems_shared_auth::auth::Claims;
use topems_shared_core::response::ApiResponse;
use utoipa::ToSchema;

#[derive(Debug, Deserialize, ToSchema)]
pub struct CodeGenerateRequest {
    pub prompt: String,
    pub language: Option<String>,
    pub framework: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct CodeGenerateResponse {
    pub code: String,
    pub language: String,
    pub framework: String,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct CodeExplainRequest {
    pub code: String,
    pub language: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct CodeExplainResponse {
    pub explanation: String,
    pub language: String,
    pub key_points: Vec<String>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct CodeFixRequest {
    pub code: String,
    pub language: Option<String>,
    pub issue_description: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct CodeFixResponse {
    pub fixed_code: String,
    pub fixes: Vec<String>,
    pub explanation: String,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct CodeOptimizeRequest {
    pub code: String,
    pub language: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct CodeOptimizeResponse {
    pub optimized_code: String,
    pub optimizations: Vec<String>,
    pub before_size: Option<usize>,
    pub after_size: Option<usize>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct CodeReviewRequest {
    pub code: String,
    pub language: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct CodeReviewResponse {
    pub score: i32,
    pub issues: Vec<CodeReviewIssue>,
    pub suggestions: Vec<String>,
}

#[derive(Debug, Serialize)]
pub struct CodeReviewIssue {
    pub severity: String,
    pub line: i32,
    pub description: String,
    pub suggestion: String,
}

const SYSTEM_PROMPT: &str = "你是资深软件工程师助手。回答必须严谨、可执行，不要编造 API。\
需要结构化输出时，只输出 JSON，不要包裹解释文字或 Markdown 围栏。";

/// 单次模型调用。
fn ai_client() -> UnifiedAIClient {
    create_client(load_config_from_env().chat_model)
}

fn unavailable(detail: &str) -> ApiResponse<Value> {
    ApiResponse::unavailable(&format!(
        "AI 代码助手不可用：请配置模型服务（AI_PROVIDER / AI_BASE_URL / AI_API_KEY / AI_MODEL，\
         或本地 Ollama 的 OLLAMA_URL）；{detail}"
    ))
}

async fn complete(user_prompt: String) -> Result<String, ApiResponse<Value>> {
    let client = ai_client();
    let messages = vec![
        ChatMessage::system(SYSTEM_PROMPT),
        ChatMessage::user(&user_prompt),
    ];
    match client.chat(messages).await {
        Ok(text) if !text.trim().is_empty() => Ok(text),
        Ok(_) => {
            tracing::error!("[code-assistant] 模型返回空内容");
            Err(unavailable("模型返回空内容"))
        }
        Err(e) => {
            tracing::error!("[code-assistant] 模型调用失败: {}", e);
            Err(unavailable(&format!("模型调用失败：{e}")))
        }
    }
}

/// 去掉 ```lang ... ``` 围栏；没有围栏时原样返回。
fn strip_code_fence(text: &str) -> String {
    let trimmed = text.trim();
    if !trimmed.starts_with("```") {
        return trimmed.to_string();
    }
    let mut body: Vec<&str> = Vec::new();
    for (idx, line) in trimmed.lines().enumerate() {
        if idx == 0 {
            continue;
        }
        if line.trim_start().starts_with("```") {
            break;
        }
        body.push(line);
    }
    body.join("\n").trim().to_string()
}

/// 从模型输出里取 JSON 对象：容忍 Markdown 围栏和前后解释文字。
/// 空对象等于没给结构化内容，按缺失处理。
fn extract_json(text: &str) -> Option<Value> {
    let start = text.find('{')?;
    let end = text.rfind('}')?;
    if end <= start {
        return None;
    }
    let value = serde_json::from_str::<Value>(&text[start..=end]).ok()?;
    match value.as_object() {
        Some(map) if map.is_empty() => None,
        _ => Some(value),
    }
}

/// 把模型返回的 JSON 数组字段读成 Vec<String>，兼容缺字段与类型漂移。
fn string_list(value: Option<&Value>) -> Vec<String> {
    value
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|item| match item {
                    Value::String(s) => Some(s.clone()),
                    Value::Object(_) | Value::Array(_) => Some(item.to_string()),
                    Value::Number(n) => Some(n.to_string()),
                    Value::Bool(b) => Some(b.to_string()),
                    Value::Null => None,
                })
                .collect()
        })
        .unwrap_or_default()
}

#[utoipa::path(
    security(("BearerAuth" = ["ai:write"])),
    post,
    path = "/api/ai/code/generate",
    tag = "ai",
    request_body = CodeGenerateRequest,
    responses(
        (status = 200, description = "生成成功", body = serde_json::Value),
        (status = 503, description = "模型服务未配置或不可用"),
    )
)]
pub async fn generate(
    Extension(_claims): Extension<Claims>,
    Json(req): Json<CodeGenerateRequest>,
) -> ApiResponse<CodeGenerateResponse> {
    let language = req.language.unwrap_or_else(|| "text".to_string());
    let framework = req.framework.unwrap_or_else(|| "none".to_string());

    let mut prompt = format!("请用 {language} 语言");
    if framework != "none" {
        prompt.push_str(&format!("（框架：{framework}）"));
    }
    prompt.push_str(&format!(
        "编写满足以下需求的完整代码。只输出代码，不要解释、不要 Markdown 围栏。\n需求：{}",
        req.prompt
    ));

    let text = match complete(prompt).await {
        Ok(text) => text,
        Err(resp) => return ApiResponse::error(resp.code, &resp.message),
    };
    let code = strip_code_fence(&text);
    if code.is_empty() {
        return ApiResponse::bad_gateway("模型未返回代码内容");
    }
    ApiResponse::success(
        CodeGenerateResponse {
            code,
            language,
            framework,
        },
        "代码生成成功",
    )
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["ai:write"])),
    path = "/api/ai/code/explain",
    tag = "ai",
    request_body = CodeExplainRequest,
    responses(
        (status = 200, description = "解释成功", body = serde_json::Value),
        (status = 503, description = "模型服务未配置或不可用"),
    )
)]
pub async fn explain(
    Extension(_claims): Extension<Claims>,
    Json(req): Json<CodeExplainRequest>,
) -> ApiResponse<CodeExplainResponse> {
    let language = req.language.unwrap_or_else(|| "unknown".to_string());
    let prompt = format!(
        "解释下面这段 {language} 代码的作用与关键实现。\
         只输出 JSON：{{\"explanation\": \"中文解释\", \"key_points\": [\"要点1\", \"要点2\"]}}。\n\n```\n{}\n```",
        req.code
    );

    let text = match complete(prompt).await {
        Ok(text) => text,
        Err(resp) => return ApiResponse::error(resp.code, &resp.message),
    };
    let (explanation, key_points) = match extract_json(&text) {
        Some(value) => (
            value
                .get("explanation")
                .and_then(|v| v.as_str())
                .map(str::to_string)
                .unwrap_or_else(|| text.clone()),
            string_list(value.get("key_points")),
        ),
        // 模型没给结构化输出时，整段文本就是解释，不编造要点。
        None => (text.clone(), Vec::new()),
    };
    if explanation.trim().is_empty() {
        return ApiResponse::bad_gateway("模型未返回解释内容");
    }
    ApiResponse::success(
        CodeExplainResponse {
            explanation,
            language,
            key_points,
        },
        "Success",
    )
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["ai:write"])),
    path = "/api/ai/code/fix",
    tag = "ai",
    request_body = CodeFixRequest,
    responses(
        (status = 200, description = "修复成功", body = serde_json::Value),
        (status = 502, description = "模型返回内容无法解析"),
        (status = 503, description = "模型服务未配置或不可用"),
    )
)]
pub async fn fix(
    Extension(_claims): Extension<Claims>,
    Json(req): Json<CodeFixRequest>,
) -> ApiResponse<CodeFixResponse> {
    let language = req.language.unwrap_or_else(|| "unknown".to_string());
    let issue = req
        .issue_description
        .unwrap_or_else(|| "请自行定位缺陷".to_string());
    let prompt = format!(
        "修复下面这段 {language} 代码。问题描述：{issue}。\
         只输出 JSON：{{\"fixed_code\": \"修复后的完整代码\", \"fixes\": [\"改了什么\"], \"explanation\": \"原因说明\"}}。\n\n```\n{}\n```",
        req.code
    );

    let text = match complete(prompt).await {
        Ok(text) => text,
        Err(resp) => return ApiResponse::error(resp.code, &resp.message),
    };
    let Some(value) = extract_json(&text) else {
        return ApiResponse::bad_gateway("模型返回内容不是合法 JSON，无法给出修复结果");
    };
    let fixed_code = value
        .get("fixed_code")
        .and_then(|v| v.as_str())
        .map(str::to_string)
        .unwrap_or_default();
    if fixed_code.trim().is_empty() {
        return ApiResponse::bad_gateway("模型未返回修复后的代码");
    }
    ApiResponse::success(
        CodeFixResponse {
            fixed_code,
            fixes: string_list(value.get("fixes")),
            explanation: value
                .get("explanation")
                .and_then(|v| v.as_str())
                .unwrap_or_default()
                .to_string(),
        },
        "Success",
    )
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["ai:write"])),
    path = "/api/ai/code/optimize",
    tag = "ai",
    request_body = CodeOptimizeRequest,
    responses(
        (status = 200, description = "优化成功", body = serde_json::Value),
        (status = 502, description = "模型返回内容无法解析"),
        (status = 503, description = "模型服务未配置或不可用"),
    )
)]
pub async fn optimize(
    Extension(_claims): Extension<Claims>,
    Json(req): Json<CodeOptimizeRequest>,
) -> ApiResponse<CodeOptimizeResponse> {
    let language = req.language.unwrap_or_else(|| "unknown".to_string());
    let before_size = req.code.len();
    let prompt = format!(
        "优化下面这段 {language} 代码（性能、可读性、健壮性）。保持行为不变。\
         只输出 JSON：{{\"optimized_code\": \"优化后完整代码\", \"optimizations\": [\"优化点\"]}}。\n\n```\n{}\n```",
        req.code
    );

    let text = match complete(prompt).await {
        Ok(text) => text,
        Err(resp) => return ApiResponse::error(resp.code, &resp.message),
    };
    let Some(value) = extract_json(&text) else {
        return ApiResponse::bad_gateway("模型返回内容不是合法 JSON，无法给出优化结果");
    };
    let optimized_code = value
        .get("optimized_code")
        .and_then(|v| v.as_str())
        .map(str::to_string)
        .unwrap_or_default();
    if optimized_code.trim().is_empty() {
        return ApiResponse::bad_gateway("模型未返回优化后的代码");
    }
    let after_size = optimized_code.len();
    ApiResponse::success(
        CodeOptimizeResponse {
            optimized_code,
            optimizations: string_list(value.get("optimizations")),
            before_size: Some(before_size),
            after_size: Some(after_size),
        },
        "Success",
    )
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["ai:write"])),
    path = "/api/ai/code/review",
    tag = "ai",
    request_body = CodeReviewRequest,
    responses(
        (status = 200, description = "评审完成", body = serde_json::Value),
        (status = 502, description = "模型返回内容无法解析"),
        (status = 503, description = "模型服务未配置或不可用"),
    )
)]
pub async fn review(
    Extension(_claims): Extension<Claims>,
    Json(req): Json<CodeReviewRequest>,
) -> ApiResponse<CodeReviewResponse> {
    let language = req.language.unwrap_or_else(|| "unknown".to_string());
    let prompt = format!(
        "评审下面这段 {language} 代码，给出 0-100 的分数。\
         只输出 JSON：{{\"score\": 0-100 的整数, \"issues\": [{{\"severity\": \"critical|warning|info\", \"line\": 行号, \"description\": \"问题\", \"suggestion\": \"建议\"}}], \"suggestions\": [\"整体建议\"]}}。\n\n```\n{}\n```",
        req.code
    );

    let text = match complete(prompt).await {
        Ok(text) => text,
        Err(resp) => return ApiResponse::error(resp.code, &resp.message),
    };
    let Some(value) = extract_json(&text) else {
        return ApiResponse::bad_gateway("模型返回内容不是合法 JSON，无法给出评审结果");
    };
    let score = value
        .get("score")
        .and_then(|v| v.as_i64())
        .map(|s| i32::try_from(s.clamp(0, 100)).unwrap_or(0))
        .unwrap_or(0);
    let issues: Vec<CodeReviewIssue> = value
        .get("issues")
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|item| {
                    let description = item.get("description").and_then(|v| v.as_str())?;
                    Some(CodeReviewIssue {
                        severity: item
                            .get("severity")
                            .and_then(|v| v.as_str())
                            .unwrap_or("info")
                            .to_string(),
                        line: item
                            .get("line")
                            .and_then(|v| v.as_i64())
                            .and_then(|v| i32::try_from(v).ok())
                            .unwrap_or(0),
                        description: description.to_string(),
                        suggestion: item
                            .get("suggestion")
                            .and_then(|v| v.as_str())
                            .unwrap_or_default()
                            .to_string(),
                    })
                })
                .collect()
        })
        .unwrap_or_default();

    ApiResponse::success(
        CodeReviewResponse {
            score,
            issues,
            suggestions: string_list(value.get("suggestions")),
        },
        "Success",
    )
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]
mod tests {
    use super::*;
    use serde_json::json;

    // ── 请求/响应序列化 ──

    #[test]
    fn test_code_generate_request_deserialize_full() {
        let json = r#"{"prompt":"write a fn","language":"rust","framework":"axum"}"#;
        let req: CodeGenerateRequest = serde_json::from_str(json).unwrap();
        assert_eq!(req.prompt, "write a fn");
        assert_eq!(req.language.as_deref(), Some("rust"));
        assert_eq!(req.framework.as_deref(), Some("axum"));
    }

    #[test]
    fn test_code_explain_response_serialize() {
        let resp = CodeExplainResponse {
            explanation: "this code...".into(),
            language: "rust".into(),
            key_points: vec!["point1".into()],
        };
        let json = serde_json::to_string(&resp).unwrap();
        assert!(json.contains("\"key_points\":[\"point1\"]"));
    }

    #[test]
    fn test_code_review_response_serialize() {
        let resp = CodeReviewResponse {
            score: 75,
            issues: vec![CodeReviewIssue {
                severity: "error".into(),
                line: 3,
                description: "missing semicolon".into(),
                suggestion: "add ;".into(),
            }],
            suggestions: vec!["test more".into()],
        };
        let json = serde_json::to_string(&resp).unwrap();
        assert!(json.contains("\"score\":75"));
        assert!(json.contains("\"severity\":\"error\""));
    }

    // ── 模型输出解析 ──

    #[test]
    fn test_strip_code_fence_removes_language_tag() {
        let raw = "```rust\nfn main() {}\n```";
        assert_eq!(strip_code_fence(raw), "fn main() {}");
    }

    #[test]
    fn test_strip_code_fence_keeps_plain_code() {
        let raw = "fn main() { println!(\"hi\"); }";
        assert_eq!(strip_code_fence(raw), raw);
    }

    #[test]
    fn test_extract_json_tolerates_surrounding_prose() {
        let raw = "好的，结果如下：\n```json\n{\"score\": 88, \"issues\": []}\n```\n以上。";
        let value = extract_json(raw).expect("json");
        assert_eq!(value.get("score").and_then(|v| v.as_i64()), Some(88));
    }

    #[test]
    fn test_extract_json_returns_none_without_object() {
        assert!(extract_json("没有任何结构化内容").is_none());
        assert!(extract_json("{}").is_none()); // 空对象没有可解析字段，视为缺失
    }

    #[test]
    fn test_string_list_tolerates_missing_and_mixed_types() {
        assert!(string_list(None).is_empty());
        let value = json!({"items": [1, "a", null, {"k": "v"}]});
        let list = string_list(value.get("items"));
        assert_eq!(list.len(), 3);
        assert!(list.iter().any(|s| s == "a"));
    }

    #[test]
    fn test_unavailable_message_names_required_config() {
        let resp = unavailable("模型调用失败");
        assert_eq!(resp.code, 503);
        assert!(resp.message.contains("AI_PROVIDER"));
        assert!(resp.message.contains("模型调用失败"));
    }
}
