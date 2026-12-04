use axum::{
    extract::Extension, extract::Path, extract::Query, extract::State, http::HeaderMap, Json,
};
use serde::{Deserialize, Serialize};
use topems_shared_auth::auth::Claims;
use topems_shared_core::error::TopemsError;
use topems_shared_core::response::ApiResponse;
use utoipa::ToSchema;
use uuid::Uuid;

use crate::modules::models::*;
use crate::shared::AppState;
use topems_shared_auth::get_tenant_id_from_claims;

/// 取当前身份的真实用户 ID（`claims.sub`）。
///
/// 问答历史/反馈属个人数据，必须按用户隔离，不能只靠租户。`sub` 非 UUID 形态时
/// 退化为 nil，用户看不到也删不掉任何行——宁可不可见，不可越权可见。
fn actor_id_of(claims: &Claims) -> Uuid {
    claims.sub.parse::<Uuid>().unwrap_or_default()
}
use topems_shared_auth::middleware::tenant::RlsTxnCell;

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct AskStructuredRequest {
    pub question: String,
    pub document_ids: Option<Vec<Uuid>>,
    pub top_k: Option<usize>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AskStructuredResponse {
    pub answer: String,
    pub question_type: String,
    pub confidence: f64,
    pub sources: Vec<String>,
    pub follow_up_questions: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct AskWithConversationRequest {
    pub question: String,
    pub history: Vec<HistoryItem>,
    pub document_ids: Option<Vec<Uuid>>,
    pub top_k: Option<usize>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct HistoryItem {
    pub question: String,
    pub answer: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct ClassifyRequest {
    pub question: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClassifyResponse {
    pub question_type: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct QaHistoryQuery {
    pub page: Option<usize>,
    pub page_size: Option<usize>,
    pub query: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct BatchDeleteRequest {
    pub ids: Vec<Uuid>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BatchDeleteResponse {
    pub deleted_count: i32,
    pub message: String,
}

pub struct QaApi;

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]
mod tests {
    use super::*;
    use topems_shared_auth::auth::Claims;

    fn any_uuid() -> Uuid {
        Uuid::parse_str("00000000-0000-0000-0000-000000000001").unwrap()
    }

    fn sample_claims(tenant_id: Option<String>) -> Claims {
        Claims {
            sub: "00000000-0000-0000-0000-000000000001".into(),
            username: "tester".into(),
            role: "user".into(),
            roles: vec![],
            permissions: vec![],
            is_superuser: false,
            exp: 0,
            iat: 0,
            email: None,
            department: None,
            tenant_id,
            department_id: None,
            position_id: None,
            position_code: None,
            must_change_password: false,
        }
    }

    // ── get_tenant_id ──

    #[test]
    fn test_get_tenant_id_with_valid_id() {
        let claims = sample_claims(Some(any_uuid().to_string()));
        let tid = get_tenant_id_from_claims(&claims);
        assert_eq!(tid, any_uuid());
    }

    #[test]
    fn test_get_tenant_id_with_none_returns_nil() {
        let claims = sample_claims(None);
        let tid = get_tenant_id_from_claims(&claims);
        assert_eq!(tid, Uuid::nil());
    }

    #[test]
    fn test_get_tenant_id_with_invalid_returns_nil() {
        let claims = sample_claims(Some("not-a-uuid".to_string()));
        let tid = get_tenant_id_from_claims(&claims);
        assert_eq!(tid, Uuid::nil());
    }

    // ── AskStructuredRequest ──

    #[test]
    fn test_ask_structured_request_serde_roundtrip() {
        let req = AskStructuredRequest {
            question: "什么是 RAG?".into(),
            document_ids: Some(vec![any_uuid(), any_uuid()]),
            top_k: Some(5),
        };
        let json = serde_json::to_string(&req).unwrap();
        let back: AskStructuredRequest = serde_json::from_str(&json).unwrap();
        assert_eq!(back.question, "什么是 RAG?");
        assert_eq!(back.top_k, Some(5));
        assert_eq!(back.document_ids.as_ref().unwrap().len(), 2);
    }

    #[test]
    fn test_ask_structured_request_minimal() {
        let req: AskStructuredRequest = serde_json::from_str("{\"question\":\"hello\"}").unwrap();
        assert_eq!(req.question, "hello");
        assert!(req.document_ids.is_none());
        assert!(req.top_k.is_none());
    }

    // ── AskStructuredResponse ──

    #[test]
    fn test_ask_structured_response_serde_roundtrip() {
        let resp = AskStructuredResponse {
            answer: "答案是…".into(),
            question_type: "Factual".into(),
            confidence: 0.88,
            sources: vec!["doc1".into(), "doc2".into()],
            follow_up_questions: vec!["后续1".into()],
        };
        let json = serde_json::to_string(&resp).unwrap();
        let back: AskStructuredResponse = serde_json::from_str(&json).unwrap();
        assert_eq!(back.answer, "答案是…");
        assert_eq!(back.question_type, "Factual");
        assert_eq!(back.sources.len(), 2);
        assert_eq!(back.follow_up_questions.len(), 1);
    }

    #[test]
    fn test_ask_structured_response_empty_collections() {
        let resp = AskStructuredResponse {
            answer: "n/a".into(),
            question_type: "Unknown".into(),
            confidence: 0.0,
            sources: vec![],
            follow_up_questions: vec![],
        };
        let json = serde_json::to_string(&resp).unwrap();
        let back: AskStructuredResponse = serde_json::from_str(&json).unwrap();
        assert!(back.sources.is_empty());
        assert!(back.follow_up_questions.is_empty());
    }

    // ── AskWithConversationRequest ──

    #[test]
    fn test_ask_with_conversation_request_serde_roundtrip() {
        let req = AskWithConversationRequest {
            question: "继续".into(),
            history: vec![
                HistoryItem {
                    question: "q1".into(),
                    answer: "a1".into(),
                },
                HistoryItem {
                    question: "q2".into(),
                    answer: "a2".into(),
                },
            ],
            document_ids: Some(vec![any_uuid()]),
            top_k: Some(3),
        };
        let json = serde_json::to_string(&req).unwrap();
        let back: AskWithConversationRequest = serde_json::from_str(&json).unwrap();
        assert_eq!(back.history.len(), 2);
        assert_eq!(back.history[0].question, "q1");
        assert_eq!(back.history[1].answer, "a2");
    }

    #[test]
    fn test_ask_with_conversation_request_empty_history() {
        let req: AskWithConversationRequest =
            serde_json::from_str("{\"question\":\"q\",\"history\":[]}").unwrap();
        assert!(req.history.is_empty());
        assert!(req.document_ids.is_none());
    }

    // ── HistoryItem ──

    #[test]
    fn test_history_item_serde_roundtrip() {
        let item = HistoryItem {
            question: "什么是 ERP?".into(),
            answer: "ERP 是企业资源计划".into(),
        };
        let json = serde_json::to_string(&item).unwrap();
        let back: HistoryItem = serde_json::from_str(&json).unwrap();
        assert_eq!(back.question, "什么是 ERP?");
        assert_eq!(back.answer, "ERP 是企业资源计划");
    }

    // ── ClassifyRequest ──

    #[test]
    fn test_classify_request_serde_roundtrip() {
        let req = ClassifyRequest {
            question: "如何安装?".into(),
        };
        let json = serde_json::to_string(&req).unwrap();
        let back: ClassifyRequest = serde_json::from_str(&json).unwrap();
        assert_eq!(back.question, "如何安装?");
    }

    // ── ClassifyResponse ──

    #[test]
    fn test_classify_response_serde_roundtrip() {
        let resp = ClassifyResponse {
            question_type: "Procedural".into(),
        };
        let json = serde_json::to_string(&resp).unwrap();
        let back: ClassifyResponse = serde_json::from_str(&json).unwrap();
        assert_eq!(back.question_type, "Procedural");
    }

    // ── QaHistoryQuery ──

    #[test]
    fn test_qa_history_query_deserialize_full() {
        let json = "{\"page\":2,\"page_size\":10,\"query\":\"search term\"}";
        let back: QaHistoryQuery = serde_json::from_str(json).unwrap();
        assert_eq!(back.page, Some(2));
        assert_eq!(back.page_size, Some(10));
        assert_eq!(back.query.as_deref(), Some("search term"));
    }

    #[test]
    fn test_qa_history_query_empty() {
        let q: QaHistoryQuery = serde_json::from_str("{}").unwrap();
        assert!(q.page.is_none());
        assert!(q.page_size.is_none());
        assert!(q.query.is_none());
    }

    #[test]
    fn test_qa_history_query_clone_debug() {
        let q = QaHistoryQuery {
            page: Some(1),
            page_size: None,
            query: Some("abc".into()),
        };
        let cloned = q.clone();
        assert_eq!(cloned.page, q.page);
        let debug_str = format!("{:?}", q);
        assert!(debug_str.contains("QaHistoryQuery"));
    }

    // ── BatchDeleteRequest ──

    #[test]
    fn test_batch_delete_request_serde_roundtrip() {
        let req = BatchDeleteRequest {
            ids: vec![any_uuid(), any_uuid(), any_uuid()],
        };
        let json = serde_json::to_string(&req).unwrap();
        let back: BatchDeleteRequest = serde_json::from_str(&json).unwrap();
        assert_eq!(back.ids.len(), 3);
    }

    #[test]
    fn test_batch_delete_request_empty() {
        let req: BatchDeleteRequest = serde_json::from_str("{\"ids\":[]}").unwrap();
        assert!(req.ids.is_empty());
    }

    // ── BatchDeleteResponse ──

    #[test]
    fn test_batch_delete_response_serde_roundtrip() {
        let resp = BatchDeleteResponse {
            deleted_count: 5,
            message: "成功删除 5 条记录".into(),
        };
        let json = serde_json::to_string(&resp).unwrap();
        let back: BatchDeleteResponse = serde_json::from_str(&json).unwrap();
        assert_eq!(back.deleted_count, 5);
        assert_eq!(back.message, "成功删除 5 条记录");
    }
}

/// POST /api/qa/ask - 提问并获取答案
#[utoipa::path(
    post,
    security(("BearerAuth" = ["ai:write"])),
    path = "/qa/ask",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "ai"
)]
pub async fn ask(
    Extension(txn_arc): Extension<RlsTxnCell>,
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    headers: HeaderMap,
    Json(req): Json<AskRequest>,
) -> Json<ApiResponse<AskResponse>> {
    let tenant_id = get_tenant_id_from_claims(&claims);
    // user_id 优先取 x-username（显示名/调用方标识），缺失回退 token sub（真实身份）
    let user_id = headers
        .get("x-username")
        .and_then(|v| v.to_str().ok())
        .or(Some(claims.sub.as_str()));
    let top_k = req.top_k.unwrap_or(5);
    let details = Some(serde_json::json!({"question": req.question, "top_k": top_k}));

    // 先进行向量搜索获取上下文
    // 注意：这里需要生成查询向量
    let query_embedding: Vec<f32> = vec![0.0; 768]; // 示例向量

    let context_chunks = state
        .vector_service
        .search_similar(&query_embedding, top_k, tenant_id, &txn_arc)
        .await
        .unwrap_or_default();

    // 构建上下文
    let context = if !context_chunks.is_empty() {
        Some(
            context_chunks
                .iter()
                .map(|chunk| chunk.content.as_str())
                .collect::<Vec<_>>()
                .join("\n\n"),
        )
    } else {
        None
    };

    // 调用 QA 服务
    match state
        .qa_service
        .ask(
            &req.question,
            context.as_deref(),
            top_k,
            tenant_id,
            actor_id_of(&claims),
            user_id,
            &txn_arc,
        )
        .await
    {
        Ok((answer, sources, qa_id, confidence)) => {
            if let Err(e) = state
                .audit
                .log_qa_operation(
                    "ask_question",
                    Some(qa_id),
                    user_id,
                    details.clone(),
                    "success",
                    None,
                )
                .await
            {
                tracing::warn!("ai audit failed: {e}");
            }
            Json(ApiResponse::success(
                AskResponse {
                    answer,
                    sources,
                    qa_id,
                    confidence,
                },
                "Success",
            ))
        }
        Err(e) => {
            let err_msg = e.to_string();
            if let Err(audit_err) = state
                .audit
                .log_qa_operation(
                    "ask_question",
                    None,
                    user_id,
                    details,
                    "failed",
                    Some(&err_msg),
                )
                .await
            {
                tracing::warn!("ai audit failed: {audit_err}");
            }
            Json(ApiResponse::<AskResponse>::from(TopemsError::internal(
                "问答失败",
                e,
            )))
        }
    }
}

/// POST /api/qa/ask-with-context - 基于文档上下文提问
#[utoipa::path(
    post,
    security(("BearerAuth" = ["ai:write"])),
    path = "/qa/ask-with-context",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "ai"
)]
pub async fn ask_with_context(
    Extension(txn_arc): Extension<RlsTxnCell>,
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    headers: HeaderMap,
    Json(req): Json<AskWithContextRequest>,
) -> Json<ApiResponse<AskResponse>> {
    let tenant_id = get_tenant_id_from_claims(&claims);
    // user_id 优先取 x-username（显示名/调用方标识），缺失回退 token sub（真实身份）
    let user_id = headers
        .get("x-username")
        .and_then(|v| v.to_str().ok())
        .or(Some(claims.sub.as_str()));
    let top_k = req.top_k.unwrap_or(5);

    // 获取指定文档的上下文
    let mut context_chunks: Vec<crate::services::vector::SearchResult> = vec![];
    for doc_id in &req.document_ids {
        if let Ok(chunks) = state
            .vector_service
            .get_document_chunks(*doc_id, tenant_id, &txn_arc)
            .await
        {
            for chunk in chunks {
                context_chunks.push(crate::services::vector::SearchResult {
                    document_id: chunk.document_id,
                    chunk_id: chunk.id,
                    content: chunk.content,
                    similarity: 1.0,
                    document_title: None,
                });
            }
        }
    }

    // 限制数量
    context_chunks.truncate(top_k);

    // 调用 QA 服务
    match state
        .qa_service
        .ask_with_context(
            &req.question,
            &req.document_ids,
            &context_chunks,
            tenant_id,
            actor_id_of(&claims),
            user_id,
            &txn_arc,
        )
        .await
    {
        Ok((answer, sources, qa_id, confidence)) => Json(ApiResponse::success(
            AskResponse {
                answer,
                sources,
                qa_id,
                confidence,
            },
            "Success",
        )),
        Err(e) => Json(ApiResponse::<AskResponse>::from(TopemsError::internal(
            "上下文问答失败",
            e,
        ))),
    }
}

/// POST /api/qa/ask-structured - 获取结构化回答
#[utoipa::path(
    post,
    security(("BearerAuth" = ["ai:write"])),
    path = "/qa/ask-structured",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "ai"
)]
pub async fn ask_structured(
    Extension(txn_arc): Extension<RlsTxnCell>,
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Json(req): Json<AskStructuredRequest>,
) -> Json<ApiResponse<AskStructuredResponse>> {
    let tenant_id = get_tenant_id_from_claims(&claims);
    let top_k = req.top_k.unwrap_or(5);

    // 获取指定文档的上下文
    let mut context_chunks: Vec<crate::services::vector::SearchResult> = vec![];
    if let Some(doc_ids) = &req.document_ids {
        for doc_id in doc_ids {
            if let Ok(chunks) = state
                .vector_service
                .get_document_chunks(*doc_id, tenant_id, &txn_arc)
                .await
            {
                for chunk in chunks {
                    context_chunks.push(crate::services::vector::SearchResult {
                        document_id: chunk.document_id,
                        chunk_id: chunk.id,
                        content: chunk.content,
                        similarity: 1.0,
                        document_title: None,
                    });
                }
            }
        }
    }

    // 限制数量
    context_chunks.truncate(top_k);

    // 调用结构化问答服务
    match state
        .qa_service
        .ask_structured(&req.question, &context_chunks, tenant_id)
        .await
    {
        Ok(result) => Json(ApiResponse::success(
            AskStructuredResponse {
                answer: result.answer,
                question_type: format!("{:?}", result.question_type),
                confidence: result.confidence,
                sources: result.sources,
                follow_up_questions: result.follow_up_questions,
            },
            "Success",
        )),
        Err(e) => Json(ApiResponse::<AskStructuredResponse>::from(
            TopemsError::internal("结构化问答失败", e),
        )),
    }
}

/// POST /api/qa/ask-conversation - 多轮对话
#[utoipa::path(
    post,
    security(("BearerAuth" = ["ai:write"])),
    path = "/qa/ask-conversation",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "ai"
)]
pub async fn ask_conversation(
    Extension(txn_arc): Extension<RlsTxnCell>,
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Json(req): Json<AskWithConversationRequest>,
) -> Json<ApiResponse<AskResponse>> {
    let tenant_id = get_tenant_id_from_claims(&claims);
    let top_k = req.top_k.unwrap_or(5);

    // 获取指定文档的上下文
    let mut context_chunks: Vec<crate::services::vector::SearchResult> = vec![];
    if let Some(doc_ids) = &req.document_ids {
        for doc_id in doc_ids {
            if let Ok(chunks) = state
                .vector_service
                .get_document_chunks(*doc_id, tenant_id, &txn_arc)
                .await
            {
                for chunk in chunks {
                    context_chunks.push(crate::services::vector::SearchResult {
                        document_id: chunk.document_id,
                        chunk_id: chunk.id,
                        content: chunk.content,
                        similarity: 1.0,
                        document_title: None,
                    });
                }
            }
        }
    }

    // 限制数量
    context_chunks.truncate(top_k);

    // 转换对话历史格式
    let history: Vec<(String, String)> = req
        .history
        .into_iter()
        .map(|item| (item.question, item.answer))
        .collect();

    // 调用多轮对话服务
    match state
        .qa_service
        .ask_with_conversation(
            &req.question,
            &history,
            &context_chunks,
            tenant_id,
            actor_id_of(&claims),
            &txn_arc,
        )
        .await
    {
        Ok((answer, sources, qa_id, confidence)) => Json(ApiResponse::success(
            AskResponse {
                answer,
                sources,
                qa_id,
                confidence,
            },
            "Success",
        )),
        Err(e) => Json(ApiResponse::<AskResponse>::from(TopemsError::internal(
            "对话问答失败",
            e,
        ))),
    }
}

/// POST /api/qa/classify - 分类问题类型
#[utoipa::path(
    security(("BearerAuth" = ["ai:write"])),
    post,
    path = "/api/ai/qa/classify",
    tag = "Filled",
    responses((status = 200, description = "ok")),
)]
pub async fn classify(
    State(state): State<AppState>,
    Json(req): Json<ClassifyRequest>,
) -> Json<ApiResponse<ClassifyResponse>> {
    match state.qa_service.classify_question(&req.question).await {
        Ok(question_type) => Json(ApiResponse::success(
            ClassifyResponse {
                question_type: format!("{:?}", question_type),
            },
            "Success",
        )),
        Err(e) => Json(ApiResponse::<ClassifyResponse>::from(
            TopemsError::internal("问题分类失败", e),
        )),
    }
}

#[allow(clippy::as_conversions, clippy::cast_possible_truncation)]
/// GET /api/qa/history - 获取问答历史（支持分页和搜索）
#[utoipa::path(
    // 需要登录（路由组 auth 层保证），但不需要任何权限码：本人数据
    security(("BearerAuth" = [])),
    get,
    path = "/api/ai/qa/history",
    tag = "Filled",
    responses((status = 200, description = "ok")),
)]
pub async fn history(
    Extension(txn_arc): Extension<RlsTxnCell>,
    State(state): State<AppState>,
    Query(params): Query<QaHistoryQuery>,
    Extension(claims): Extension<Claims>,
) -> Json<ApiResponse<QAHistoryResponse>> {
    let tenant_id = get_tenant_id_from_claims(&claims);
    let actor_id = actor_id_of(&claims);
    let page = params.page.unwrap_or(1);
    let page_size = params.page_size.unwrap_or(20);
    let offset = (page - 1) * page_size;

    let (history, total) = if let Some(query) = params.query.as_deref() {
        match state
            .qa_service
            .search_qa_history(query, offset, page_size, tenant_id, actor_id, &txn_arc)
            .await
        {
            Ok(history) => match state
                .qa_service
                .search_qa_history_count(query, tenant_id, actor_id, &txn_arc)
                .await
            {
                Ok(total) => (history, total as i32),
                Err(e) => {
                    return Json(ApiResponse::<QAHistoryResponse>::from(
                        TopemsError::internal("获取问答历史失败", e),
                    ))
                }
            },
            Err(e) => {
                return Json(ApiResponse::<QAHistoryResponse>::from(
                    TopemsError::internal("获取问答历史失败", e),
                ))
            }
        }
    } else {
        match state
            .qa_service
            .get_qa_history_paged(offset, page_size, tenant_id, actor_id, &txn_arc)
            .await
        {
            Ok(history) => match state
                .qa_service
                .get_qa_history_count(tenant_id, actor_id, &txn_arc)
                .await
            {
                Ok(total) => (history, total as i32),
                Err(e) => {
                    return Json(ApiResponse::<QAHistoryResponse>::from(
                        TopemsError::internal("获取问答历史失败", e),
                    ))
                }
            },
            Err(e) => {
                return Json(ApiResponse::<QAHistoryResponse>::from(
                    TopemsError::internal("获取问答历史失败", e),
                ))
            }
        }
    };

    Json(ApiResponse::success(
        QAHistoryResponse { history, total },
        "Success",
    ))
}

/// DELETE /api/qa/history/{id} - 删除单条问答历史
#[utoipa::path(
    // 需要登录（路由组 auth 层保证），但不需要任何权限码：本人数据
    security(("BearerAuth" = [])),
    delete,
    path = "/qa/history/{id}",
    params(
        ("id" = String, Path, description = "id")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "ai"
)]
pub async fn delete_history(
    Extension(txn_arc): Extension<RlsTxnCell>,
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    Extension(claims): Extension<Claims>,
) -> Json<ApiResponse<String>> {
    let tenant_id = get_tenant_id_from_claims(&claims);
    let actor_id = actor_id_of(&claims);
    match state
        .qa_service
        .delete_qa_history(id, tenant_id, actor_id, &txn_arc)
        .await
    {
        Ok(true) => Json(ApiResponse::success("删除成功".to_string(), "Success")),
        Ok(false) => Json(ApiResponse::<String>::not_found("记录不存在")),
        Err(e) => Json(ApiResponse::<String>::from(TopemsError::internal(
            "删除问答历史失败",
            e,
        ))),
    }
}

/// POST /api/qa/history/batch-delete - 批量删除问答历史
#[utoipa::path(
    // 需要登录（路由组 auth 层保证），但不需要任何权限码：本人数据
    security(("BearerAuth" = [])),
    post,
    path = "/qa/history/batch-delete",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "ai"
)]
#[allow(clippy::as_conversions, clippy::cast_possible_truncation)]
pub async fn batch_delete_history(
    Extension(txn_arc): Extension<RlsTxnCell>,
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Json(req): Json<BatchDeleteRequest>,
) -> Json<ApiResponse<BatchDeleteResponse>> {
    let tenant_id = get_tenant_id_from_claims(&claims);
    let actor_id = actor_id_of(&claims);
    match state
        .qa_service
        .batch_delete_qa_history(&req.ids, tenant_id, actor_id, &txn_arc)
        .await
    {
        Ok(count) => Json(ApiResponse::success(
            BatchDeleteResponse {
                deleted_count: count as i32,
                message: format!("成功删除 {} 条记录", count),
            },
            "Success",
        )),
        Err(e) => Json(ApiResponse::<BatchDeleteResponse>::from(
            TopemsError::internal("批量删除问答历史失败", e),
        )),
    }
}

/// POST /api/qa/feedback - 提交答案反馈
#[utoipa::path(
    // 需要登录（路由组 auth 层保证），但不需要任何权限码：本人数据
    security(("BearerAuth" = [])),
    post,
    path = "/api/ai/qa/feedback",
    tag = "Filled",
    responses((status = 200, description = "ok")),
)]
pub async fn feedback(
    Extension(txn_arc): Extension<RlsTxnCell>,
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Json(req): Json<FeedbackRequest>,
) -> Json<ApiResponse<FeedbackResponse>> {
    let tenant_id = get_tenant_id_from_claims(&claims);
    let actor_id = actor_id_of(&claims);
    match state
        .qa_service
        .submit_feedback(
            req.qa_id,
            &req.feedback,
            req.rating,
            tenant_id,
            actor_id,
            &txn_arc,
        )
        .await
    {
        Ok(_) => Json(ApiResponse::success(
            FeedbackResponse {
                qa_id: req.qa_id,
                message: "反馈已提交".to_string(),
            },
            "Success",
        )),
        Err(e) => Json(ApiResponse::<FeedbackResponse>::from(
            TopemsError::internal("提交反馈失败", e),
        )),
    }
}
