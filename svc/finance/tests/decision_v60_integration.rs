#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]
mod common;

use common::TestContext;
use serde_json::json;

#[tokio::test]
#[ignore = "需要本地服务运行（HTTP 集成测试；服务不可用则 skip）"]
async fn test_health_check() {
    if !common::service_available().await {
        return;
    }
    let ctx = TestContext::new().await;
    let url = format!("{}/health", ctx.base_url());
    let status = ctx
        .client
        .get(&url)
        .send()
        .await
        .map(|r| r.status().as_u16())
        .unwrap_or(0);
    assert_eq!(status, 200, "健康检查端点应该返回 200");
}

#[tokio::test]
#[ignore = "需要本地服务运行（HTTP 集成测试；服务不可用则 skip）"]
async fn test_create_scenario() {
    if !common::service_available().await {
        return;
    }
    let ctx = TestContext::new().await;

    let body = json!({
        "name": "测试投资决策场景",
        "scenario_type": "investment",
        "parameters": {
            "budget": 500000.0,
            "time_horizon": "3 years"
        },
        "objectives": [
            {
                "id": "obj_001",
                "name": "最大化收益",
                "weight": 0.6,
                "objective_type": "maximize"
            }
        ],
        "constraints": [
            {
                "type": "risk_limit",
                "value": 0.2
            }
        ]
    });

    let (status, resp) = ctx
        .request("POST", "/finance-v60/decision/scenario", Some(body))
        .await;

    assert_eq!(status, 200, "创建场景应该返回 200");
    assert!(
        resp["success"].as_bool().unwrap_or(false),
        "响应 success 应为 true"
    );
}

#[tokio::test]
#[ignore = "需要本地服务运行（HTTP 集成测试；服务不可用则 skip）"]
async fn test_list_scenarios() {
    if !common::service_available().await {
        return;
    }
    let ctx = TestContext::new().await;

    let (status, resp) = ctx
        .request("GET", "/finance-v60/decision/scenarios", None)
        .await;

    assert_eq!(status, 200, "列出场景应该返回 200");
    assert!(
        resp["success"].as_bool().unwrap_or(false),
        "响应 success 应为 true"
    );
    assert!(resp["data"].is_array(), "data 应该是数组");
}

#[tokio::test]
#[ignore = "需要本地服务运行（HTTP 集成测试；服务不可用则 skip）"]
async fn test_evaluate_scenario() {
    if !common::service_available().await {
        return;
    }
    let ctx = TestContext::new().await;

    let create_body = json!({
        "name": "评估测试场景",
        "scenario_type": "financing",
        "parameters": {
            "amount": 1000000.0
        }
    });

    let (create_status, create_resp) = ctx
        .request("POST", "/finance-v60/decision/scenario", Some(create_body))
        .await;

    assert_eq!(create_status, 200, "创建场景应该返回 200");
    assert!(
        create_resp["success"].as_bool().unwrap_or(false),
        "创建场景应成功"
    );

    let scenario_id = create_resp["data"]["id"]
        .as_str()
        .expect("创建的场景应该有 id");

    let eval_body = json!({
        "parameters": {
            "market_condition": "stable"
        }
    });

    let (eval_status, eval_resp) = ctx
        .request(
            "POST",
            &format!("/finance-v60/decision/evaluate/{}", scenario_id),
            Some(eval_body),
        )
        .await;

    assert_eq!(eval_status, 200, "评估场景应该返回 200");
    assert!(
        eval_resp["success"].as_bool().unwrap_or(false),
        "响应 success 应为 true"
    );
    assert!(
        eval_resp["data"]["recommended_action"].is_string(),
        "应该有推荐行动"
    );
    assert!(eval_resp["data"]["confidence"].is_number(), "应该有置信度");
}

#[tokio::test]
#[ignore = "需要本地服务运行（HTTP 集成测试；服务不可用则 skip）"]
async fn test_get_decision_result() {
    if !common::service_available().await {
        return;
    }
    let ctx = TestContext::new().await;

    let create_body = json!({
        "name": "决策结果测试场景",
        "scenario_type": "operational"
    });

    let (create_status, create_resp) = ctx
        .request("POST", "/finance-v60/decision/scenario", Some(create_body))
        .await;

    assert_eq!(create_status, 200, "创建场景应该返回 200");
    let scenario_id = create_resp["data"]["id"]
        .as_str()
        .expect("创建的场景应该有 id");

    let (eval_status, _) = ctx
        .request(
            "POST",
            &format!("/finance-v60/decision/evaluate/{}", scenario_id),
            Some(json!({})),
        )
        .await;

    assert_eq!(eval_status, 200, "评估场景应该返回 200");

    let (get_status, get_resp) = ctx
        .request(
            "GET",
            &format!("/finance-v60/decision/{}", scenario_id),
            None,
        )
        .await;

    assert_eq!(get_status, 200, "获取决策结果应该返回 200");
    assert!(
        get_resp["success"].as_bool().unwrap_or(false),
        "响应 success 应为 true"
    );
}

#[tokio::test]
#[ignore = "需要本地服务运行（HTTP 集成测试；服务不可用则 skip）"]
async fn test_decision_history() {
    if !common::service_available().await {
        return;
    }
    let ctx = TestContext::new().await;

    let (status, resp) = ctx
        .request("GET", "/finance-v60/decision/history", None)
        .await;

    assert_eq!(status, 200, "获取决策历史应该返回 200");
    assert!(
        resp["success"].as_bool().unwrap_or(false),
        "响应 success 应为 true"
    );
    assert!(resp["data"].is_array(), "data 应该是数组");
}

#[tokio::test]
#[ignore = "需要本地服务运行（HTTP 集成测试；服务不可用则 skip）"]
async fn test_create_alert_rule_accepts_standard_severity_and_defaults() {
    if !common::service_available().await {
        return;
    }
    let ctx = TestContext::new().await;

    // 前端表单已对齐后端四态词表；显式 medium 应创建成功并原样回写。
    let body = json!({
        "name": "severity 合法级别规则",
        "metric_name": "cash_ratio",
        "threshold": 1.0,
        "severity": "medium"
    });
    let (status, resp) = ctx
        .request("POST", "/finance-v60/alert/rule", Some(body))
        .await;
    assert_eq!(status, 200, "合法 severity 应创建成功: {resp}");
    assert_eq!(
        resp["success"].as_bool(),
        Some(true),
        "响应 success 应为 true: {resp}"
    );
    assert_eq!(
        resp["data"]["severity"].as_str(),
        Some("medium"),
        "响应应回写落库 severity: {resp}"
    );

    // 缺省 severity 应归一化为 medium，并通过 INSERT ... RETURNING 回写，而非静默存成其它值。
    let body_default = json!({
        "name": "severity 缺省归一化规则",
        "metric_name": "cash_ratio",
        "threshold": 1.0
    });
    let (status2, resp2) = ctx
        .request("POST", "/finance-v60/alert/rule", Some(body_default))
        .await;
    assert_eq!(status2, 200, "缺省 severity 应创建成功: {resp2}");
    assert_eq!(
        resp2["data"]["severity"].as_str(),
        Some("medium"),
        "缺省 severity 应归一化为 medium 并回写: {resp2}"
    );
}

#[tokio::test]
#[ignore = "需要本地服务运行（HTTP 集成测试；服务不可用则 skip）"]
async fn test_create_alert_rule_rejects_unknown_severity_with_choices() {
    if !common::service_available().await {
        return;
    }
    let ctx = TestContext::new().await;

    // 后端契约仅 low/medium/high/critical；前端旧词表 warning/info 与未知值应在触库前返回 400，
    // 且错误文案列出全部可选值，便于前端直接展示。
    let body = json!({
        "name": "severity 非法级别规则",
        "metric_name": "cash_ratio",
        "severity": "warning"
    });
    let (status, resp) = ctx
        .request("POST", "/finance-v60/alert/rule", Some(body))
        .await;
    assert_eq!(status, 400, "非契约 severity 应返回 400: {resp}");
    assert_eq!(resp["success"].as_bool(), Some(false));
    let message = resp["message"].as_str().unwrap_or("");
    assert!(
        message.contains("low/medium/high/critical"),
        "错误文案应包含可选值清单: {message}"
    );
    assert!(
        message.contains("warning"),
        "错误文案应回显非法值 warning: {message}"
    );
}
