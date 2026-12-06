use topems_shared_boundary::only_own_schema_query;
use uuid::Uuid;

use super::super::super::models::*;
use topems_shared_core::error::TopemsError;

use super::FinanceService;

impl FinanceService {
    pub async fn list_approval_configs(
        &self,
        tenant_id: Uuid,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
    ) -> Result<Vec<ApprovalConfigResponse>, TopemsError> {
        let tenant_id = super::require_tenant(tenant_id)?;
        let mut scope = self.read_scope(txn).await?;

        let configs: Vec<PaymentApprovalConfig> = sqlx::query_as(
            only_own_schema_query!("finance", "SELECT id, tenant_id, name, description, amount_threshold, max_amount, workflow_id, approval_levels, node_config, priority, is_active, created_by, created_at, updated_at FROM finance.core_finance_payment_approval_config WHERE deleted_at IS NULL AND (tenant_id = $1::uuid) ORDER BY priority DESC, amount_threshold ASC"),
        )
        .bind(tenant_id)
        .fetch_all(&mut scope)
        .await?;
        // 释放读作用域借用，后续逐条读取审批节点复用同一请求事务。
        scope.commit().await?;

        let mut results = Vec::new();
        for config in configs {
            let nodes = self.get_approval_nodes(config.id, txn).await?;
            results.push(ApprovalConfigResponse {
                id: config.id,
                name: config.name,
                description: config.description,
                amount_threshold: config.amount_threshold,
                max_amount: config.max_amount,
                workflow_id: config.workflow_id,
                approval_levels: config.approval_levels,
                priority: config.priority,
                is_active: config.is_active,
                nodes,
                created_at: config.created_at,
                updated_at: config.updated_at,
            });
        }

        Ok(results)
    }

    pub async fn get_approval_config(
        &self,
        tenant_id: Uuid,
        config_id: Uuid,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
    ) -> Result<ApprovalConfigResponse, TopemsError> {
        let tenant_id = super::require_tenant(tenant_id)?;
        let mut scope = self.read_scope(txn).await?;

        let config: PaymentApprovalConfig = sqlx::query_as(
            only_own_schema_query!("finance", "SELECT id, tenant_id, name, description, amount_threshold, max_amount, workflow_id, approval_levels, node_config, priority, is_active, created_by, created_at, updated_at FROM finance.core_finance_payment_approval_config WHERE deleted_at IS NULL AND (tenant_id = $1::uuid) AND id = $2"),
        )
        .bind(tenant_id)
        .bind(config_id)
        .fetch_one(&mut scope)
        .await?;
        // 释放读作用域借用，读取审批节点复用同一请求事务。
        scope.commit().await?;

        let nodes = self.get_approval_nodes(config.id, txn).await?;

        Ok(ApprovalConfigResponse {
            id: config.id,
            name: config.name,
            description: config.description,
            amount_threshold: config.amount_threshold,
            max_amount: config.max_amount,
            workflow_id: config.workflow_id,
            approval_levels: config.approval_levels,
            priority: config.priority,
            is_active: config.is_active,
            nodes,
            created_at: config.created_at,
            updated_at: config.updated_at,
        })
    }

    pub async fn create_approval_config(
        &self,
        tenant_id: Uuid,
        req: CreateApprovalConfigRequest,
        created_by: &str,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
    ) -> Result<ApprovalConfigResponse, TopemsError> {
        let tenant_id = super::require_tenant(tenant_id)?;
        let created_by = Uuid::parse_str(created_by)
            .map_err(|_| TopemsError::ValidationFailed("无效的操作人ID".to_string()))?;
        let mut tx = self.write_scope(txn).await?;

        let config: PaymentApprovalConfig = sqlx::query_as(
            only_own_schema_query!("finance", "INSERT INTO finance.core_finance_payment_approval_config (tenant_id, name, description, amount_threshold, max_amount, workflow_id, approval_levels, priority, is_active, created_by)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10) RETURNING *"),
        )
        .bind(tenant_id)
        .bind(req.name)
        .bind(req.description)
        .bind(req.amount_threshold)
        .bind(req.max_amount)
        .bind(req.workflow_id)
        .bind(req.approval_levels.unwrap_or(1))
        .bind(req.priority.unwrap_or(0))
        .bind(req.is_active.unwrap_or(true))
        .bind(created_by)
        .fetch_one(&mut tx)
        .await?;

        if let Some(nodes) = req.nodes {
            for node in nodes {
                sqlx::query(
                    only_own_schema_query!("finance", "INSERT INTO finance.core_finance_approval_nodes (tenant_id, config_id, node_level, node_name, approver_type, approver_role, approver_users, approval_type, timeout_hours, notify_users, conditions, is_active)
                     VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12)"),
                )
                .bind(tenant_id)
                .bind(config.id)
                .bind(node.node_level)
                .bind(node.node_name)
                .bind(node.approver_type)
                .bind(node.approver_role)
                .bind(node.approver_users)
                .bind(node.approval_type.unwrap_or("single".to_string()))
                .bind(node.timeout_hours)
                .bind(node.notify_users)
                .bind(node.conditions)
                .bind(true)
                .execute(&mut tx)
                .await?;
            }
        }

        tx.commit().await?;

        let nodes = self.get_approval_nodes(config.id, txn).await?;

        Ok(ApprovalConfigResponse {
            id: config.id,
            name: config.name,
            description: config.description,
            amount_threshold: config.amount_threshold,
            max_amount: config.max_amount,
            workflow_id: config.workflow_id,
            approval_levels: config.approval_levels,
            priority: config.priority,
            is_active: config.is_active,
            nodes,
            created_at: config.created_at,
            updated_at: config.updated_at,
        })
    }

    pub async fn update_approval_config(
        &self,
        tenant_id: Uuid,
        config_id: Uuid,
        req: CreateApprovalConfigRequest,
        _updated_by: &str,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
    ) -> Result<ApprovalConfigResponse, TopemsError> {
        let mut tx = self.write_scope(txn).await?;

        let config: PaymentApprovalConfig = sqlx::query_as(
            only_own_schema_query!("finance", "UPDATE finance.core_finance_payment_approval_config SET name = $1, description = $2, amount_threshold = $3, max_amount = $4, workflow_id = $5, approval_levels = $6, priority = $7, is_active = $8, updated_at = CURRENT_TIMESTAMP
             WHERE tenant_id = $9 AND id = $10 RETURNING *"),
        )
        .bind(req.name)
        .bind(req.description)
        .bind(req.amount_threshold)
        .bind(req.max_amount)
        .bind(req.workflow_id)
        .bind(req.approval_levels.unwrap_or(1))
        .bind(req.priority.unwrap_or(0))
        .bind(req.is_active.unwrap_or(true))
        .bind(tenant_id)
        .bind(config_id)
        .fetch_one(&mut tx)
        .await?;

        if let Some(nodes) = req.nodes {
            sqlx::query(only_own_schema_query!(
                "finance",
                "DELETE FROM finance.core_finance_approval_nodes WHERE tenant_id = $1 AND config_id = $2"
            ))
            .bind(tenant_id)
            .bind(config_id)
            .execute(&mut tx)
            .await?;

            for node in nodes {
                sqlx::query(
                    only_own_schema_query!("finance", "INSERT INTO finance.core_finance_approval_nodes (tenant_id, config_id, node_level, node_name, approver_type, approver_role, approver_users, approval_type, timeout_hours, notify_users, conditions, is_active)
                     VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12)"),
                )
                .bind(tenant_id)
                .bind(config.id)
                .bind(node.node_level)
                .bind(node.node_name)
                .bind(node.approver_type)
                .bind(node.approver_role)
                .bind(node.approver_users)
                .bind(node.approval_type.unwrap_or("single".to_string()))
                .bind(node.timeout_hours)
                .bind(node.notify_users)
                .bind(node.conditions)
                .bind(true)
                .execute(&mut tx)
                .await?;
            }
        }

        tx.commit().await?;

        let nodes = self.get_approval_nodes(config.id, txn).await?;

        Ok(ApprovalConfigResponse {
            id: config.id,
            name: config.name,
            description: config.description,
            amount_threshold: config.amount_threshold,
            max_amount: config.max_amount,
            workflow_id: config.workflow_id,
            approval_levels: config.approval_levels,
            priority: config.priority,
            is_active: config.is_active,
            nodes,
            created_at: config.created_at,
            updated_at: config.updated_at,
        })
    }

    pub async fn delete_approval_config(
        &self,
        tenant_id: Uuid,
        config_id: Uuid,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
    ) -> Result<(), TopemsError> {
        let mut tx = self.write_scope(txn).await?;

        sqlx::query(only_own_schema_query!(
            "finance",
            "DELETE FROM finance.core_finance_approval_nodes WHERE tenant_id = $1 AND config_id = $2"
        ))
        .bind(tenant_id)
        .bind(config_id)
        .execute(&mut tx)
        .await?;

        sqlx::query(
            only_own_schema_query!("finance", "UPDATE finance.core_finance_payment_approval_config SET deleted_at = NOW() WHERE tenant_id = $1 AND id = $2"),
        )
        .bind(tenant_id)
        .bind(config_id)
        .execute(&mut tx)
        .await?;

        tx.commit().await?;

        Ok(())
    }

    pub(super) async fn get_approval_nodes(
        &self,
        config_id: Uuid,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
    ) -> Result<Vec<ApprovalNode>, TopemsError> {
        let mut scope = self.read_scope(txn).await?;

        let nodes: Vec<ApprovalNode> = sqlx::query_as(
            only_own_schema_query!("finance", "SELECT id, tenant_id, config_id, node_level, node_name, approver_type, approver_role, approver_users, approval_type, timeout_hours, notify_users, conditions, is_active, created_at, updated_at FROM finance.core_finance_approval_nodes WHERE config_id = $1 ORDER BY node_level ASC"),
        )
        .bind(config_id)
        .fetch_all(&mut scope)
        .await?;

        Ok(nodes)
    }
}

#[cfg(test)]
mod b3_approval_config_db_tests {
    use super::*;
    use rust_decimal::Decimal;
    use topems_shared_auth::middleware::tenant::{scope_request_tenant, RlsRequestTenant};
    use topems_shared_db::scope::Db;
    use topems_shared_service_client::service_client::{TypedServiceClient, WorkflowApi};
    use uuid::Uuid;

    topems_test_support::sqlx_dsn_guard!();

    async fn ensure_tables(pool: &sqlx::PgPool) {
        let _fixture_guard = topems_test_support::fixture_lock().lock().await;
        sqlx::query("CREATE SCHEMA IF NOT EXISTS finance")
            .execute(pool)
            .await
            .unwrap();
    }

    fn test_service(db: Db) -> FinanceService {
        let client = TypedServiceClient::new(WorkflowApi, "http://localhost:0")
            .expect("空壳 workflow 客户端");
        FinanceService::new(db, client)
    }

    fn node(level: i32, name: &str) -> CreateApprovalNodeRequest {
        CreateApprovalNodeRequest {
            node_level: level,
            node_name: name.to_string(),
            approver_type: "role".to_string(),
            approver_role: Some("manager".to_string()),
            approver_users: None,
            approval_type: Some("single".to_string()),
            timeout_hours: Some(48),
            notify_users: None,
            conditions: None,
        }
    }

    fn config_req(
        name: &str,
        threshold: i64,
        nodes: Option<Vec<CreateApprovalNodeRequest>>,
    ) -> CreateApprovalConfigRequest {
        CreateApprovalConfigRequest {
            name: name.to_string(),
            description: None,
            amount_threshold: Decimal::new(threshold, 0),
            max_amount: None,
            workflow_id: None,
            approval_levels: Some(2),
            priority: Some(1),
            is_active: Some(true),
            nodes,
        }
    }

    async fn cleanup_configs(db: &Db, tenant: Uuid) {
        let mut sys = db.scope_system().await.expect("清理作用域开启");
        sqlx::query("DELETE FROM finance.core_finance_approval_nodes WHERE tenant_id = $1")
            .bind(tenant)
            .execute(&mut sys)
            .await
            .expect("清理审批节点");
        sqlx::query(
            "DELETE FROM finance.core_finance_payment_approval_config WHERE tenant_id = $1",
        )
        .bind(tenant)
        .execute(&mut sys)
        .await
        .expect("清理审批配置");
        sys.commit().await.expect("清理提交");
    }

    /// 新建配置连同两级节点落库，response 回带节点。
    #[tokio::test]
    async fn create_config_with_nodes_persists() {
        let pool = sqlx::PgPool::connect(
            &std::env::var("TEST_DATABASE_URL").expect("[test-dsn] 未设置 TEST_DATABASE_URL"),
        )
        .await
        .expect("测试库连接");
        ensure_tables(&pool).await;

        let tenant = Uuid::new_v4();
        let db = Db::new(pool.clone(), "finance, public, shared");
        let svc = test_service(db.clone());
        let ctx = RlsRequestTenant {
            tenant,
            system: false,
        };
        let actor = Uuid::new_v4().to_string();

        let req = config_req(
            "常规审批",
            1000,
            Some(vec![node(1, "部门主管"), node(2, "财务经理")]),
        );
        let out = scope_request_tenant(ctx, async {
            let mut txn = pool.begin().await.unwrap();
            let out = svc
                .create_approval_config(tenant, req, &actor, &mut txn)
                .await
                .expect("建审批配置应成功");
            txn.commit().await.unwrap();
            out
        })
        .await;

        assert_eq!(out.name, "常规审批");
        assert_eq!(out.approval_levels, 2);
        assert!(out.is_active);
        assert_eq!(out.nodes.len(), 2);
        let levels: Vec<i32> = out.nodes.iter().map(|n| n.node_level).collect();
        assert_eq!(levels, vec![1, 2]);
        cleanup_configs(&db, tenant).await;
    }

    /// 列表按 priority 降序返回，每条回带节点。
    #[tokio::test]
    async fn list_configs_includes_nodes_and_priority_order() {
        let pool = sqlx::PgPool::connect(
            &std::env::var("TEST_DATABASE_URL").expect("[test-dsn] 未设置 TEST_DATABASE_URL"),
        )
        .await
        .expect("测试库连接");
        ensure_tables(&pool).await;

        let tenant = Uuid::new_v4();
        let db = Db::new(pool.clone(), "finance, public, shared");
        let svc = test_service(db.clone());
        let ctx = RlsRequestTenant {
            tenant,
            system: false,
        };
        let actor = Uuid::new_v4().to_string();

        scope_request_tenant(ctx, async {
            let mut txn = pool.begin().await.unwrap();
            let mut low = config_req("低优先级", 500, Some(vec![node(1, "主管")]));
            low.priority = Some(0);
            svc.create_approval_config(tenant, low, &actor, &mut txn)
                .await
                .expect("建低优先级");
            let mut high = config_req("高优先级", 5000, Some(vec![node(1, "总监")]));
            high.priority = Some(5);
            svc.create_approval_config(tenant, high, &actor, &mut txn)
                .await
                .expect("建高优先级");
            txn.commit().await.unwrap();
        })
        .await;

        let list = scope_request_tenant(ctx, async {
            let mut txn = pool.begin().await.unwrap();
            let out = svc
                .list_approval_configs(tenant, &mut txn)
                .await
                .expect("列表");
            txn.rollback().await.unwrap();
            out
        })
        .await;

        assert_eq!(list.len(), 2);
        assert!(list[0].priority >= list[1].priority, "应按 priority 降序");
        assert_eq!(list[0].nodes.len(), 1);
        cleanup_configs(&db, tenant).await;
    }

    /// 按 id 查询回带同配置与节点。
    #[tokio::test]
    async fn get_config_fetches_nodes_by_id() {
        let pool = sqlx::PgPool::connect(
            &std::env::var("TEST_DATABASE_URL").expect("[test-dsn] 未设置 TEST_DATABASE_URL"),
        )
        .await
        .expect("测试库连接");
        ensure_tables(&pool).await;

        let tenant = Uuid::new_v4();
        let db = Db::new(pool.clone(), "finance, public, shared");
        let svc = test_service(db.clone());
        let ctx = RlsRequestTenant {
            tenant,
            system: false,
        };
        let actor = Uuid::new_v4().to_string();

        let created = scope_request_tenant(ctx, async {
            let mut txn = pool.begin().await.unwrap();
            let out = svc
                .create_approval_config(
                    tenant,
                    config_req("单笔审批", 2000, Some(vec![node(1, "财务")])),
                    &actor,
                    &mut txn,
                )
                .await
                .expect("建配置");
            txn.commit().await.unwrap();
            out
        })
        .await;

        let fetched = scope_request_tenant(ctx, async {
            let mut txn = pool.begin().await.unwrap();
            let out = svc
                .get_approval_config(tenant, created.id, &mut txn)
                .await
                .expect("按 id 查询");
            txn.rollback().await.unwrap();
            out
        })
        .await;

        assert_eq!(fetched.id, created.id);
        assert_eq!(fetched.name, "单笔审批");
        assert_eq!(fetched.nodes.len(), 1);
        cleanup_configs(&db, tenant).await;
    }

    /// 更新配置时节点整体替换：旧节点删除、新节点落库，阈值/名称回写。
    #[tokio::test]
    async fn update_config_replaces_nodes() {
        let pool = sqlx::PgPool::connect(
            &std::env::var("TEST_DATABASE_URL").expect("[test-dsn] 未设置 TEST_DATABASE_URL"),
        )
        .await
        .expect("测试库连接");
        ensure_tables(&pool).await;

        let tenant = Uuid::new_v4();
        let db = Db::new(pool.clone(), "finance, public, shared");
        let svc = test_service(db.clone());
        let ctx = RlsRequestTenant {
            tenant,
            system: false,
        };
        let actor = Uuid::new_v4().to_string();

        let created = scope_request_tenant(ctx, async {
            let mut txn = pool.begin().await.unwrap();
            let out = svc
                .create_approval_config(
                    tenant,
                    config_req("旧配置", 1000, Some(vec![node(1, "旧节点")])),
                    &actor,
                    &mut txn,
                )
                .await
                .expect("建配置");
            txn.commit().await.unwrap();
            out
        })
        .await;

        let updated_req = config_req(
            "新配置",
            3000,
            Some(vec![node(1, "新节点一"), node(2, "新节点二")]),
        );
        let updated = scope_request_tenant(ctx, async {
            let mut txn = pool.begin().await.unwrap();
            let out = svc
                .update_approval_config(tenant, created.id, updated_req, &actor, &mut txn)
                .await
                .expect("更新配置");
            txn.commit().await.unwrap();
            out
        })
        .await;

        assert_eq!(updated.name, "新配置");
        assert_eq!(updated.amount_threshold, Decimal::new(3000, 0));
        assert_eq!(updated.nodes.len(), 2);
        let names: Vec<&str> = updated.nodes.iter().map(|n| n.node_name.as_str()).collect();
        assert_eq!(names, vec!["新节点一", "新节点二"]);
        cleanup_configs(&db, tenant).await;
    }

    /// 删除配置：软删配置行并清理关联节点，列表不再返回。
    #[tokio::test]
    async fn delete_config_soft_deletes_config_and_nodes() {
        let pool = sqlx::PgPool::connect(
            &std::env::var("TEST_DATABASE_URL").expect("[test-dsn] 未设置 TEST_DATABASE_URL"),
        )
        .await
        .expect("测试库连接");
        ensure_tables(&pool).await;

        let tenant = Uuid::new_v4();
        let db = Db::new(pool.clone(), "finance, public, shared");
        let svc = test_service(db.clone());
        let ctx = RlsRequestTenant {
            tenant,
            system: false,
        };
        let actor = Uuid::new_v4().to_string();

        let created = scope_request_tenant(ctx, async {
            let mut txn = pool.begin().await.unwrap();
            let out = svc
                .create_approval_config(
                    tenant,
                    config_req("待删配置", 1000, Some(vec![node(1, "待删节点")])),
                    &actor,
                    &mut txn,
                )
                .await
                .expect("建配置");
            txn.commit().await.unwrap();
            out
        })
        .await;

        scope_request_tenant(ctx, async {
            let mut txn = pool.begin().await.unwrap();
            svc.delete_approval_config(tenant, created.id, &mut txn)
                .await
                .expect("删除配置");
            txn.commit().await.unwrap();
        })
        .await;

        let list = scope_request_tenant(ctx, async {
            let mut txn = pool.begin().await.unwrap();
            let out = svc
                .list_approval_configs(tenant, &mut txn)
                .await
                .expect("列表");
            txn.rollback().await.unwrap();
            out
        })
        .await;
        assert!(list.is_empty(), "软删后列表不得返回");

        let mut sys = db.scope_system().await.expect("核查作用域开启");
        let node_count: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM finance.core_finance_approval_nodes WHERE config_id = $1",
        )
        .bind(created.id)
        .fetch_one(&mut sys)
        .await
        .expect("节点计数");
        let deleted: Option<chrono::DateTime<chrono::Utc>> = sqlx::query_scalar(
            "SELECT deleted_at FROM finance.core_finance_payment_approval_config WHERE id = $1",
        )
        .bind(created.id)
        .fetch_one(&mut sys)
        .await
        .expect("软删标记");
        sys.rollback().await.expect("查询回滚");
        assert_eq!(node_count, 0, "关联节点应一并清理");
        assert!(deleted.is_some(), "配置应软删");
        cleanup_configs(&db, tenant).await;
    }

    /// 非法操作人 UUID 拒绝，不落配置。
    #[tokio::test]
    async fn create_config_invalid_created_by_rejected() {
        let pool = sqlx::PgPool::connect(
            &std::env::var("TEST_DATABASE_URL").expect("[test-dsn] 未设置 TEST_DATABASE_URL"),
        )
        .await
        .expect("测试库连接");
        ensure_tables(&pool).await;

        let tenant = Uuid::new_v4();
        let db = Db::new(pool.clone(), "finance, public, shared");
        let svc = test_service(db.clone());
        let ctx = RlsRequestTenant {
            tenant,
            system: false,
        };

        let err = scope_request_tenant(ctx, async {
            let mut txn = pool.begin().await.unwrap();
            let r = svc
                .create_approval_config(
                    tenant,
                    config_req("非法", 1000, None),
                    "not-a-uuid",
                    &mut txn,
                )
                .await;
            txn.rollback().await.unwrap();
            r
        })
        .await;

        assert!(err.is_err(), "非法操作人应拒绝");
        let mut sys = db.scope_system().await.expect("核查作用域开启");
        let count: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM finance.core_finance_payment_approval_config WHERE tenant_id = $1",
        )
        .bind(tenant)
        .fetch_one(&mut sys)
        .await
        .expect("配置计数");
        sys.rollback().await.expect("查询回滚");
        assert_eq!(count, 0, "拒绝后不得落配置");
        cleanup_configs(&db, tenant).await;
    }
}
