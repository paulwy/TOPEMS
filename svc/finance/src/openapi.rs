use utoipa::OpenApi;

use crate::models::*;
use crate::modules::*;

#[derive(OpenApi)]
#[openapi(
    components(
        schemas(
            Account,
            AccountType,
            Voucher,
            VoucherType,
            VoucherStatus,
            VoucherLine,
            VoucherResponse,
            CreateAccountRequest,
            CreateVoucherRequest,
            VoucherLineRequest,
            LedgerEntry,
            TrialBalance,
            Period,
            PeriodStatus,
            BalanceSheet,
            BalanceItem,
            IncomeStatement,
            IncomeItem,
            CashFlowStatement,
            CashFlowItem,
            AuxType,
            AuxiliaryAccount,
            Payment,
            PaymentItem,
            PaymentResponse,
            CreatePaymentRequest,
            PaymentItemRequest,
            ExecutePaymentRequest,
            ExportPaymentRequest,
            ExportPaymentResponse,
            PaymentListResponse,
            PaymentApprovalConfig,
            ApprovalNode,
            CreateApprovalConfigRequest,
            CreateApprovalNodeRequest,
            ApprovalConfigResponse,
            FinanceDashboardStats,
            crate::modules::financial_reports::GenerateReportRequest,
            crate::modules::financial_reports::ApprovalRequest,
            crate::modules::BatchCreateVouchersRequest,
            crate::modules::BatchDeleteVouchersRequest,
            crate::modules::ReverseVoucherRequest,
            crate::modules::GenerateVoucherRequest,
            crate::modules::PeriodActionRequest,
            // === V286 B轨: C 类 8+ schema 补齐（account/报表/交易对手/凭证操作/发票） ===
            AccountOpeningBalance,
            AccountBalance,
            CounterpartyType,
            ReportQueryParams,
            VoucherOperationResult,
            VoucherOperationFailure,
            VoucherQueryParams,
            VoucherTemplateQueryParams,
            // === V286 B轨: 凭证模板系列 schema 补齐 ===
            crate::services::finance::voucher_template::VoucherTemplate,
            crate::services::finance::voucher_template::VoucherTemplateResponse,
            crate::services::finance::voucher_template::CreateVoucherTemplateRequest,
            crate::services::finance::voucher_template::CreateVoucherTemplateLineRequest,
            crate::services::finance::voucher_template::UpdateVoucherTemplateRequest,
            crate::services::finance::voucher_template::ApplyTemplateRequest,
            // === V286 B轨: 结算/收付款/发票 schema 补齐 ===
            crate::domain::entities::CollectionRecord,
            crate::domain::entities::PaymentRecord,
            crate::domain::value_objects::SettlementStatus,
            crate::modules::settlement_v55::Invoice,
            crate::modules::settlement_v55::InvoiceItem,
            crate::modules::settlement_v55::InvoiceWithItems,
            crate::modules::settlement_v55::InvoiceStatus,
            // === V286 B轨: settlement_center 27 schema 全量补齐 ===
            crate::modules::settlement_center::models::UnifiedReconciliation,
            crate::modules::settlement_center::models::ReconciliationDetail,
            crate::modules::settlement_center::models::LinkedSettlementSummary,
            crate::modules::settlement_center::models::CreateReconciliationRequest,
            crate::modules::settlement_center::models::ReconcileRequest,
            crate::modules::settlement_center::models::AutoReconcileRequest,
            crate::modules::settlement_center::models::ReconciliationListQuery,
            crate::modules::settlement_center::models::UnifiedSettlement,
            crate::modules::settlement_center::models::SettlementDetail,
            crate::modules::settlement_center::models::LinkedReconciliationSummary,
            crate::modules::settlement_center::models::CreateSettlementRequest,
            crate::modules::settlement_center::models::SettlementListQuery,
            crate::modules::settlement_center::models::ReconciliationSettlementLink,
            crate::modules::settlement_center::models::CreateLinkRequest,
            crate::modules::settlement_center::models::LinkListQuery,
            crate::modules::settlement_center::models::DifferenceAdjustment,
            crate::modules::settlement_center::models::CreateDifferenceRequest,
            crate::modules::settlement_center::models::DifferenceListQuery,
            crate::modules::settlement_center::models::SettlementCenterDashboard,
            crate::modules::settlement_center::models::CenterStatistics,
            crate::modules::settlement_center::models::ReconciliationStatistics,
            crate::modules::settlement_center::models::SettlementStatistics,
            crate::modules::settlement_center::models::DifferenceStatistics,
            crate::modules::settlement_center::models::LinkStatistics,
            crate::modules::settlement_center::models::DashboardSummary,
        ),
    ),
    paths(
        // backfill: 路由已挂、此前未登记
        crate::modules::accounting_subjects::create_accounting_subject,
        crate::modules::accounting_subjects::delete_accounting_subject,
        crate::modules::accounting_subjects::get_accounting_subject,
        crate::modules::accounting_subjects::list_accounting_subjects,
        crate::modules::accounting_subjects::update_accounting_subject,
        crate::modules::approve_payment_handler,
        crate::modules::approve_payment_record_handler,
        crate::modules::approve_voucher,
        crate::modules::audit_v52::configure_detection_handler,
        crate::modules::audit_v52::delete_audit_rule_handler,
        crate::modules::audit_v52::get_alerts_handler,
        crate::modules::audit_v52::get_anomaly_alerts_handler,
        crate::modules::audit_v52::get_audit_findings_handler,
        crate::modules::audit_v52::list_alert_configs_handler,
        crate::modules::audit_v52::list_audit_rules_handler,
        crate::modules::audit_v52::run_audit_handler,
        crate::modules::audit_v52::update_audit_rule_handler,
        crate::modules::batch_approve_vouchers,
        crate::modules::batch_create_account_children,
        crate::modules::batch_create_receivables_handler,
        crate::modules::batch_delete_vouchers,
        crate::modules::batch_post_vouchers,
        crate::modules::batch_submit_vouchers,
        crate::modules::batch_write_off_collections_handler,
        crate::modules::bootstrap::bootstrap_defaults,
        crate::modules::calculate_payable_aging_handler,
        crate::modules::calculate_receivable_aging_handler,
        crate::modules::cancel_approval,
        crate::modules::carry_forward_opening_balance,
        crate::modules::close_income_period,
        crate::modules::close_period,
        crate::modules::close_period_v2,
        crate::modules::compliance_v51::assess_risk_handler,
        crate::modules::compliance_v51::delete_control_point_handler,
        crate::modules::compliance_v51::export_compliance_report_handler,
        crate::modules::compliance_v51::get_compliance_report_handler,
        crate::modules::compliance_v51::get_control_matrix_handler,
        crate::modules::compliance_v51::get_control_point_handler,
        crate::modules::compliance_v51::get_risk_assessment_handler,
        crate::modules::compliance_v51::get_risk_summary_handler,
        crate::modules::compliance_v51::list_control_matrices_handler,
        crate::modules::compliance_v51::list_control_points_handler,
        crate::modules::compliance_v51::update_control_point_handler,
        crate::modules::cqrs_routes::get_stats,
        crate::modules::cqrs_routes::get_voucher_summary_by_id,
        crate::modules::cqrs_routes::handle_post_voucher,
        crate::modules::cqrs_routes::handle_reverse_voucher,
        crate::modules::cqrs_routes::list_events_paginated,
        crate::modules::cqrs_routes::list_receivable_aging,
        crate::modules::cqrs_routes::rebuild_views,
        crate::modules::cqrs_routes::replay_view,
        crate::modules::create_approval_config_handler,
        crate::modules::create_aux_account,
        crate::modules::create_collection_handler,
        crate::modules::create_generation_rule_handler,
        crate::modules::create_opening_balances,
        crate::modules::create_payment_handler,
        crate::modules::create_payment_record_handler,
        crate::modules::create_voucher,
        crate::modules::create_voucher_template_handler,
        crate::modules::currencies::create_currency,
        crate::modules::currencies::delete_currency,
        crate::modules::currencies::list_currencies,
        crate::modules::currencies::update_currency,
        crate::modules::decision_v60::configure_channel_handler,
        crate::modules::decision_v60::create_task_handler,
        crate::modules::decision_v60::evaluate_alerts_handler,
        crate::modules::decision_v60::evaluate_scenario_handler,
        crate::modules::decision_v60::execute_task_handler,
        crate::modules::decision_v60::get_alert_history_handler,
        crate::modules::decision_v60::get_alert_rules_handler,
        crate::modules::decision_v60::get_alternatives_handler,
        crate::modules::decision_v60::get_decision_handler,
        crate::modules::decision_v60::get_decision_history_handler,
        crate::modules::decision_v60::get_execution_handler,
        crate::modules::decision_v60::get_tasks_handler,
        crate::modules::decision_v60::list_executions_handler,
        crate::modules::decision_v60::pause_task_handler,
        crate::modules::decision_v60::resume_task_handler,
        crate::modules::decision_v60::sensitivity_analysis_handler,
        crate::modules::decision_v60::update_task_handler,
        crate::modules::delete_account,
        crate::modules::delete_approval_config_handler,
        crate::modules::delete_generation_rule_handler,
        crate::modules::delete_opening_balance,
        crate::modules::delete_payment_handler,
        crate::modules::delete_voucher,
        crate::modules::delete_voucher_template_handler,
        crate::modules::event_routes::compensate_saga,
        crate::modules::event_routes::list_handlers,
        crate::modules::event_routes::list_sagas,
        crate::modules::event_routes::process_events,
        crate::modules::event_routes::route_event,
        crate::modules::event_routes::saga_stats,
        crate::modules::event_routes::start_saga,
        crate::modules::execute_payment_handler,
        crate::modules::export_balance_sheet_report,
        crate::modules::export_cash_flow_report,
        crate::modules::financial_reports::add_intercompany_elimination,
        crate::modules::financial_reports::batch_export_reports,
        crate::modules::financial_reports::delete_consolidation_entity,
        crate::modules::financial_reports::delete_report_subscription,
        crate::modules::financial_reports::get_cash_flow_history,
        crate::modules::financial_reports::get_consolidated_report,
        crate::modules::financial_reports::get_expense_analysis,
        crate::modules::financial_reports::get_project_summary,
        crate::modules::financial_reports::get_report_item_vouchers,
        crate::modules::financial_reports::get_report_period_over_period,
        crate::modules::financial_reports::get_report_trend,
        crate::modules::financial_reports::get_subscription_history,
        crate::modules::financial_reports::get_voucher_statistics,
        crate::modules::financial_reports::send_report_now,
        crate::modules::financial_reports::update_consolidation_entity,
        crate::modules::financial_reports::update_report_subscription,
        crate::modules::forecast_v53::analyze_budget_handler,
        crate::modules::forecast_v53::get_predictions_handler,
        crate::modules::forecast_v53::get_variance_handler,
        crate::modules::forecast_v53::get_variance_trends_handler,
        crate::modules::forecast_v53::retrain_model_handler,
        crate::modules::forecasting::get_alert_summary_handler,
        crate::modules::forecasting::get_budget_variance_handler,
        crate::modules::forecasting::get_forecast_accuracy_handler,
        crate::modules::forecasting::get_forecast_scenarios_handler,
        crate::modules::forecasting::get_significant_variances_handler,
        crate::modules::generate_voucher_by_template,
        crate::modules::generate_vouchers_handler,
        crate::modules::get_account,
        crate::modules::get_account_balance_report,
        crate::modules::get_account_by_code,
        crate::modules::get_account_ledger_report,
        crate::modules::get_account_tree,
        crate::modules::get_aging_summary_handler,
        crate::modules::get_aging_trend_handler,
        crate::modules::get_approval_config_handler,
        crate::modules::get_ar_aging,
        crate::modules::get_aux_balance,
        crate::modules::get_counterparty_customer,
        crate::modules::get_counterparty_supplier,
        crate::modules::get_current_period,
        crate::modules::get_dashboard_handler,
        crate::modules::get_dimension_detail_report,
        crate::modules::get_generation_rule_handler,
        crate::modules::get_import_status_handler,
        crate::modules::get_ledger,
        crate::modules::get_next_voucher_no,
        crate::modules::get_opening_balance,
        crate::modules::get_opening_balances,
        crate::modules::get_payment_handler,
        crate::modules::get_payment_record_handler,
        crate::modules::get_voucher,
        crate::modules::get_voucher_entries,
        crate::modules::get_voucher_items,
        crate::modules::get_voucher_template_handler,
        crate::modules::import_opening_balances,
        crate::modules::import_vouchers_u8,
        crate::modules::list_accounts,
        crate::modules::list_approval_configs_handler,
        crate::modules::list_collections_handler,
        crate::modules::export_collections_handler,
        crate::modules::confirm_collection_handler,
        crate::modules::list_refunds_handler,
        crate::modules::create_refund_handler,
        crate::modules::get_refund_handler,
        crate::modules::approve_refund_handler,
        crate::modules::reject_refund_handler,
        crate::modules::execute_refund_handler,
        crate::modules::cancel_refund_handler,
        crate::modules::list_counterparty_customers,
        crate::modules::list_counterparty_suppliers,
        crate::modules::list_import_records_handler,
        crate::modules::list_periods,
        crate::modules::list_vouchers,
        crate::modules::operational::create_budget,
        crate::modules::operational::create_payable,
        crate::modules::operational::create_receivable,
        crate::modules::operational::update_budget,
        crate::modules::operational::update_payable,
        crate::modules::operational::update_receivable,
        crate::modules::post_voucher,
        crate::modules::reconcile_orders::create_reconcile_order,
        crate::modules::reconciliation::auto_match_handler,
        crate::modules::reconciliation::complete_session_handler,
        crate::modules::reconciliation::get_aging_handler,
        crate::modules::reconciliation::get_diff_statistics_handler,
        crate::modules::reconciliation::get_session_handler,
        crate::modules::reconciliation::get_summary_handler,
        crate::modules::reconciliation::list_sessions_handler,
        crate::modules::reject_approval,
        crate::modules::reject_payment_handler,
        crate::modules::reject_payment_record_handler,
        crate::modules::report_center::export_report_handler,
        crate::modules::report_center::get_enhanced_cash_flow_handler,
        crate::modules::report_center::get_enhanced_income_statement_handler,
        crate::modules::report_center::get_financial_analysis_handler,
        crate::modules::reports_v57::analyze_handler,
        crate::modules::reports_v57::create_template_handler,
        crate::modules::reports_v57::delete_report_handler,
        crate::modules::reports_v57::dice_handler,
        crate::modules::reports_v57::download_report_handler,
        crate::modules::reports_v57::drill_down_handler,
        crate::modules::reports_v57::generate_forecast_handler,
        crate::modules::reports_v57::generate_report_handler,
        crate::modules::reports_v57::get_analysis_history_handler,
        crate::modules::reports_v57::get_insights_handler,
        crate::modules::reports_v57::get_templates_handler,
        crate::modules::reports_v57::get_trend_handler,
        crate::modules::reports_v57::list_models_handler,
        crate::modules::reports_v57::list_reports_handler,
        crate::modules::reports_v57::pivot_handler,
        crate::modules::reports_v57::roll_up_handler,
        crate::modules::reports_v57::schedule_report_handler,
        crate::modules::reports_v57::slice_handler,
        crate::modules::reports_v57::train_model_handler,
        crate::modules::reverse_voucher,
        crate::modules::risk_v54::advance_workflow_handler,
        crate::modules::risk_v54::create_workflow_handler,
        crate::modules::risk_v54::get_compliance_status_handler,
        crate::modules::risk_v54::get_fraud_rules_handler,
        crate::modules::risk_v54::get_fraud_score_handler,
        crate::modules::risk_v54::get_review_results_handler,
        crate::modules::risk_v54::get_risk_alerts_handler,
        crate::modules::risk_v54::get_risk_dashboard_handler,
        crate::modules::risk_v54::review_entity_handler,
        crate::modules::risk_v54::score_transaction_handler,
        crate::modules::risk_v54::update_fraud_rule_handler,
        crate::modules::risk_v59::add_rule_handler,
        crate::modules::risk_v59::analyze_transaction_handler,
        crate::modules::risk_v59::bulk_score_handler,
        crate::modules::risk_v59::calculate_score_handler,
        crate::modules::risk_v59::create_device_handler,
        crate::modules::risk_v59::create_model_handler,
        crate::modules::risk_v59::get_credit_profile_handler,
        crate::modules::risk_v59::get_device_handler,
        crate::modules::risk_v59::get_fraud_decision_handler,
        crate::modules::risk_v59::get_model_comparison_handler,
        crate::modules::risk_v59::get_rules_handler,
        crate::modules::risk_v59::get_scenario_parameters_handler,
        crate::modules::risk_v59::get_score_factors_handler,
        crate::modules::risk_v59::get_scoring_models_handler,
        crate::modules::risk_v59::get_signals_handler,
        crate::modules::risk_v59::get_test_result_handler,
        crate::modules::risk_v59::get_test_summary_handler,
        crate::modules::risk_v59::list_blocked_devices_handler,
        crate::modules::risk_v59::run_stress_test_handler,
        crate::modules::risk_v59::update_model_handler,
        crate::modules::rollback_import_handler,
        crate::modules::sales_invoice::create_collection,
        crate::modules::sales_invoice::create_sales_invoice,
        crate::modules::sales_invoice::delete_sales_invoice,
        crate::modules::sales_invoice::update_sales_invoice,
        crate::modules::set_default_template_handler,
        crate::modules::set_opening_balance,
        crate::modules::settlement_center::handlers::delete_link,
        crate::modules::settlement_center::handlers::get_dashboard,
        crate::modules::settlement_center::handlers::get_reconciliation,
        crate::modules::settlement_center::handlers::get_settlement,
        crate::modules::settlement_center::handlers::reconcile,
        crate::modules::settlement_v55::approve_match_handler,
        crate::modules::settlement_v55::create_recon_rule_handler,
        crate::modules::settlement_v55::dispute_match_handler,
        crate::modules::settlement_v55::get_invoice_handler,
        crate::modules::settlement_v55::get_payment_status_handler,
        crate::modules::settlement_v55::get_recon_results_handler,
        crate::modules::settlement_v55::get_supported_methods_handler,
        crate::modules::settlement_v55::initiate_payment_handler,
        crate::modules::settlement_v55::list_invoices_handler,
        crate::modules::settlement_v55::list_recon_rules_handler,
        crate::modules::settlement_v55::match_invoice_handler,
        crate::modules::settlement_v55::post_invoice_handler,
        crate::modules::settlement_v55::recognize_invoice_handler,
        crate::modules::settlement_v55::reconcile_batch_handler,
        crate::modules::settlement_v55::reconcile_single_handler,
        crate::modules::settlement_v55::reverse_payment_handler,
        crate::modules::settlement_v55::schedule_payment_handler,
        crate::modules::settlement_v55::validate_invoice_handler,
        crate::modules::submit_approval,
        crate::modules::submit_payment_handler,
        crate::modules::submit_voucher,
        crate::modules::tax_v56::amend_tax_form_handler,
        crate::modules::tax_v56::analyze_scenario_handler,
        crate::modules::tax_v56::approve_plan_handler,
        crate::modules::tax_v56::calculate_tax_handler,
        crate::modules::tax_v56::create_plan_handler,
        crate::modules::tax_v56::generate_tax_form_handler,
        crate::modules::tax_v56::get_compliance_handler,
        crate::modules::tax_v56::get_rate_schedule_handler,
        crate::modules::tax_v56::get_suggestions_handler,
        crate::modules::tax_v56::get_tax_breakdown_handler,
        crate::modules::tax_v56::get_tax_form_by_id_handler,
        crate::modules::tax_v56::get_tax_forms_handler,
        crate::modules::tax_v56::get_tax_schedule_handler,
        crate::modules::tax_v56::get_tax_summary_handler,
        crate::modules::tax_v56::list_plans_handler,
        crate::modules::tax_v56::lookup_rate_handler,
        crate::modules::tax_v56::submit_tax_form_handler,
        crate::modules::tax_v56::validate_rate_handler,
        crate::modules::toggle_generation_rule_handler,
        crate::modules::treasury_v58::allocate_funds_handler,
        crate::modules::treasury_v58::consolidate_cash_handler,
        crate::modules::treasury_v58::create_pool_handler,
        crate::modules::treasury_v58::execute_action_handler,
        crate::modules::treasury_v58::get_forecast_handler,
        crate::modules::treasury_v58::get_forecast_summary_handler,
        crate::modules::treasury_v58::get_liquidity_snapshot_handler,
        crate::modules::treasury_v58::get_optimization_history_handler,
        crate::modules::treasury_v58::get_pool_balance_handler,
        crate::modules::treasury_v58::get_pool_handler,
        crate::modules::treasury_v58::get_pool_history_handler,
        crate::modules::treasury_v58::get_recommendations_handler,
        crate::modules::treasury_v58::get_targets_handler,
        crate::modules::treasury_v58::list_pools_handler,
        crate::modules::treasury_v58::optimize_liquidity_handler,
        crate::modules::treasury_v58::run_forecast_handler,
        crate::modules::treasury_v58::set_target_handler,
        crate::modules::treasury_v58::transfer_handler,
        crate::modules::treasury_v58::update_assumptions_handler,
        crate::modules::unapprove_voucher,
        crate::modules::unpost_voucher,
        crate::modules::update_account,
        crate::modules::update_approval_config_handler,
        crate::modules::update_counterparty_customer,
        crate::modules::update_counterparty_supplier,
        crate::modules::update_generation_rule_handler,
        crate::modules::update_opening_balance,
        crate::modules::update_payment_handler,
        crate::modules::voucher_template::auto_generate,
        crate::modules::voucher_template::regenerate,
        crate::modules::voucher_template_entries::get_entry,
        crate::modules::voucher_template_entries::list_entries,
        crate::modules::write_off_payment_item_handler,
        crate::modules::write_off_payment_record_handler,
        crate::modules::year_end_close,
        bootstrap::bootstrap_defaults,
        create_account,
        get_account_balances,
        list_vouchers,
        export_vouchers,
        get_trial_balance,
        get_cash_flow,
        list_voucher_templates_handler,
        list_generation_rules_handler,
        crate::modules::voucher_template::match_template,
        crate::modules::voucher_template::preview_generation,
        crate::modules::voucher_template::generate_from_source,
        crate::modules::voucher_template::batch_generate,
        export_payments_handler,
        list_payment_records_handler,
        crate::modules::operational::get_receivable,
        crate::modules::operational::delete_receivable,
        batch_create_payables_handler,
        crate::modules::operational::get_payable,
        crate::modules::operational::delete_payable,
        crate::modules::financial_reports::get_report_subscriptions,
        crate::modules::financial_reports::create_report_subscription,
        crate::modules::financial_reports::get_report_item_details,
        crate::modules::financial_reports::get_report_comparison,
        crate::modules::financial_reports::get_report_year_over_year,
        crate::modules::financial_reports::generate_consolidated_report,
        crate::modules::financial_reports::get_consolidation_entities,
        crate::modules::financial_reports::create_consolidation_entity,
        crate::modules::financial_reports::get_intercompany_elims,
        crate::modules::financial_reports::generate_balance_sheet,
        crate::modules::financial_reports::generate_income_statement,
        crate::modules::financial_reports::generate_cash_flow,
        crate::modules::financial_reports::approve_report,
        crate::modules::financial_reports::reject_report,
        crate::modules::financial_reports::unlock_report,
        crate::modules::financial_reports::get_balance_sheet_history,
        crate::modules::financial_reports::get_income_statement_history,
        crate::modules::financial_reports::get_cash_flow,
        crate::modules::financial_reports::submit_report_for_approval,
        crate::modules::financial_reports::lock_report,
        // RC4a 补齐: 凭证扩展
        crate::modules::batch_create_vouchers,
        crate::modules::import_vouchers_general,
        // RC4a 补齐: 会计期间
        crate::modules::open_period_v2,
        crate::modules::year_end_close_v2,
        // RC4a 补齐: AR/AP 别名与对账
        crate::modules::get_ap_aging,
        // RC4a 补齐: operational 模块 utoipa 注册
        crate::modules::operational::list_expenses,
        crate::modules::operational::create_expense,
        crate::modules::operational::get_expense,
        crate::modules::operational::update_expense,
        crate::modules::operational::pay_expense,
        crate::modules::operational::delete_expense,
        crate::modules::operational::list_budgets,
        crate::modules::operational::get_budget,
        crate::modules::operational::delete_budget,
        crate::modules::operational::list_receivables,
        crate::modules::operational::list_payables,
        // RC4a 补齐: 科目扩展
        // RC4a 补齐: 交易对手财务信息
        // RC4a 补齐: 费用审批
        crate::modules::list_expense_approvals,
        crate::modules::get_expense_approval,
        crate::modules::create_expense_approval,
        crate::modules::update_expense_approval,
        crate::modules::delete_expense_approval,
        crate::modules::submit_expense_approval,
        crate::modules::approve_expense_approval,
        crate::modules::reimburse_expense_approval,
        crate::modules::reject_expense_approval,
        crate::modules::expense_limits::list_expense_limits,
        crate::modules::expense_limits::create_expense_limit,
        crate::modules::expense_limits::update_expense_limit,
        crate::modules::expense_limits::delete_expense_limit,
        crate::modules::loans::list_loans,
        crate::modules::loans::get_loan,
        crate::modules::loans::create_loan,
        crate::modules::loans::update_loan,
        crate::modules::loans::delete_loan,
        crate::modules::loans::submit_loan,
        crate::modules::loans::approve_loan,
        crate::modules::loans::reject_loan,
        crate::modules::loans::cancel_loan,
        crate::modules::loans::disburse_loan,
        crate::modules::loans::repay_loan,
        // RC4a 补齐: 报表基础
        crate::modules::export_income_statement_report,
        // === Audit-V52 ===
        crate::modules::audit_v52::create_audit_rule_handler,
        // === Compliance-V51 ===
        crate::modules::compliance_v51::create_control_point_handler,
        crate::modules::compliance_v51::generate_control_matrix_handler,
        // === Reports-V57 ===
        // === Financial-Reports ===
        crate::modules::financial_reports::export_consolidated_report,
        crate::modules::financial_reports::export_report,
        crate::modules::financial_reports::get_business_overview,
        crate::modules::financial_reports::get_cash_flow_analysis,
        crate::modules::financial_reports::get_aging_analysis,
        crate::modules::financial_reports::get_profit_analysis,

        // === settlement_center RC4b: 18 recovered (module visibility fixed) ===

        // === audit_v52 RC4b: Query-handlers recovered after IntoParams ===
        crate::modules::audit_v52::resolve_finding_handler,
        crate::modules::audit_v52::get_detection_summary_handler,
        crate::modules::audit_v52::create_alert_config_handler,


        // === RC4c Finance 252 gaps: 批量补完 ===
        crate::modules::apply_template_handler,
        crate::modules::approve_approval,
        crate::modules::batch_write_off_payments_handler,
        crate::modules::compliance_v51::list_compliance_reports_handler,
        crate::modules::compliance_v51::list_risk_assessments_handler,
        crate::modules::cqrs_routes::get_events,
        crate::modules::cqrs_routes::get_projection_progress,
        crate::modules::cqrs_routes::handle_create_voucher,
        crate::modules::cqrs_routes::list_voucher_summary,
        crate::modules::event_routes::get_saga,
        crate::modules::event_routes::list_published_events,
        crate::modules::event_routes::pipeline_stats,
        crate::modules::forecast_v53::get_accuracy_handler,
        crate::modules::forecast_v53::get_variance_report_handler,
        crate::modules::forecast_v53::predict_cash_flow_handler,
        crate::modules::forecasting::get_cash_flow_forecast_handler,
        crate::modules::forecasting::get_variance_trend_handler,
        crate::modules::forecasting::update_alert_rule_handler,
        crate::modules::get_aging_detail_handler,
        crate::modules::get_aux_ledger,
        crate::modules::get_collection_handler,
        crate::modules::get_import_record_handler,
        crate::modules::get_payable_aging_handler,
        crate::modules::get_receivable_aging_handler,
        crate::modules::import_vouchers_handler,
        crate::modules::open_period,
        crate::modules::reconciliation::batch_update_diff_handler,
        crate::modules::reconciliation::create_session_handler,
        crate::modules::reconciliation::get_items_handler,
        crate::modules::reconciliation::import_items_handler,
        crate::modules::reconciliation::update_diff_handler,
        crate::modules::report_center::get_comparative_report_handler,
        crate::modules::report_center::get_enhanced_balance_sheet_handler,
        crate::modules::test_rule_handler,
        crate::modules::write_off_collection_handler,
        crate::modules::attach_collection_handler,
        crate::modules::detach_collection_handler,
        crate::modules::settle_receivable_handler,
        crate::modules::allocate_collection_handler,
        crate::modules::create_prepayment_handler,
        crate::modules::list_prepayments_handler,
        crate::modules::get_prepayment_handler,
        crate::modules::apply_prepayment_handler,
        crate::modules::reconcile_prepayments_handler,

        crate::modules::financial_reports::get_monthly_trend,
        crate::modules::financial_reports::get_department_summary,
        crate::modules::financial_reports::get_financial_overview,
        crate::modules::create_account,
        crate::modules::get_account_balances,
        crate::modules::get_trial_balance,
        crate::modules::export_vouchers,
        crate::modules::export_payments_handler,
        crate::modules::list_voucher_templates_handler,
        crate::modules::toggle_template_handler,
        crate::modules::match_template_handler,
        crate::modules::get_template_usage_stats_handler,
        crate::modules::reorder_template_entries_handler,
        crate::modules::export_template_handler,
        crate::modules::import_template_handler,
        crate::modules::list_generation_rules_handler,
        crate::modules::batch_create_payables_handler,
        crate::modules::list_payment_records_handler,
        crate::modules::sales_invoice::list_sales_invoices,
        crate::modules::sales_invoice::get_sales_invoice,
        crate::modules::sales_invoice::issue_sales_invoice,
        crate::modules::sales_invoice::cancel_sales_invoice,
        crate::modules::sales_invoice::red_flush_sales_invoice,
        crate::modules::sales_invoice::list_collections,
        crate::modules::sales_invoice::get_collection,
        crate::modules::sales_invoice::confirm_collection,
        crate::modules::sales_invoice::batch_confirm_collections,
        crate::modules::sales_invoice::get_receivable_aging,
        crate::modules::sales_invoice::get_receivable_summary,
        crate::modules::sales_invoice::get_overdue_receivables,
        crate::modules::sales_invoice::export_sales_invoices,
        crate::modules::sales_invoice::export_collections,
        crate::modules::sales_invoice::export_receivable_aging,
        crate::modules::reconcile_orders::list_reconcile_orders,
        crate::modules::reconcile_orders::get_reconcile_order,
        crate::modules::reconcile_orders::get_reconcile_items,
        crate::modules::reconcile_orders::confirm_reconcile_order,
        crate::modules::reconcile_orders::dispute_reconcile_order,
        crate::modules::reconcile_orders::cancel_reconcile_order,
        crate::modules::reconcile_orders::update_reconcile_item,
        crate::modules::decision_v60::create_alert_rule_handler,
        crate::modules::decision_v60::acknowledge_alert_handler,
        crate::modules::decision_v60::resolve_alert_handler,
        crate::modules::financial_reports::get_balance_sheet,
        crate::modules::financial_reports::get_income_statement,
        crate::modules::forecast_v53::detect_anomalies_handler,
        crate::modules::update_voucher,
        crate::modules::get_balance_sheet,
        crate::modules::get_income_statement,
        crate::modules::list_aux_accounts,
        crate::modules::get_cash_flow,
        crate::modules::list_payments_handler,
        crate::modules::update_voucher_template_handler,
        crate::modules::copy_template_handler,
        crate::modules::add_template_entry_handler,
        crate::modules::update_template_entry_handler,
        crate::modules::delete_template_entry_handler,
        crate::modules::update_collection_handler,
        crate::modules::delete_collection_handler,
        crate::modules::update_payment_record_handler,
        crate::modules::delete_payment_record_handler,
        crate::modules::reconcile_orders::auto_reconcile,
        crate::modules::reconciliation::get_report_handler,
        crate::modules::risk_v54::resolve_alert_handler,
        crate::modules::risk_v54::generate_compliance_report_handler,
        crate::modules::risk_v59::compare_scenarios_handler,
        crate::modules::treasury_v58::compare_scenarios_handler,
        crate::modules::settlement_center::handlers::list_reconciliations,
        crate::modules::settlement_center::handlers::create_reconciliation,
        crate::modules::settlement_center::handlers::auto_reconcile,
        crate::modules::settlement_center::handlers::list_settlements,
        crate::modules::settlement_center::handlers::create_settlement,
        crate::modules::settlement_center::handlers::approve_reconciliation,
        crate::modules::settlement_center::handlers::approve_settlement,
        crate::modules::settlement_center::handlers::create_link,
        crate::modules::settlement_center::handlers::list_links,
        crate::modules::settlement_center::handlers::list_differences,
        crate::modules::settlement_center::handlers::create_difference,
        crate::modules::settlement_center::handlers::approve_difference,
        crate::modules::settlement_center::handlers::reject_difference,
        crate::modules::risk_v54::acknowledge_alert_handler,
        crate::modules::settlement_center::handlers::get_statistics,
        crate::openapi::_doc_audit_v52_alert_acknowledge,
        crate::openapi::_doc_v55_payments,
        crate::openapi::_doc_v57_anomaly_detect,
        crate::openapi::_doc_v58_forecast_scenario,
        crate::openapi::_doc_v58_forecast_scenarios,
        crate::openapi::_doc_v59_stress_scenario,
        crate::openapi::_doc_v59_stress_scenarios,
        crate::openapi::_doc_v60_alerts_active,
        crate::openapi::_doc_v60_decision_compare,
        crate::openapi::_doc_v60_decision_scenario,
        crate::openapi::_doc_v60_decision_scenarios,
        crate::openapi::_doc_v53_budget_anomalies,
        crate::openapi::_doc_forecasting_alerts,
        crate::openapi::_doc_forecasting_alert_acknowledge,
        crate::openapi::_doc_forecasting_alert_resolve,
        crate::openapi::_doc_api_finance_collections_get,
        crate::openapi::_doc_api_finance_collections_post,
        crate::openapi::_doc_api_finance_compliance_v51_reports_generate_post,
        crate::openapi::_doc_api_finance_finance_v56_tax_comparison_post,
        crate::openapi::_doc_api_finance_forecasting_alerts_rules_post,
        crate::openapi::_doc_api_finance_payment_records_get,
        crate::openapi::_doc_api_finance_payment_records_post,
),
    tags(
        (name = "Finance", description = "财务管理"),
        (name = "Voucher", description = "凭证管理"),
        (name = "Voucher Template", description = "凭证模板"),
        (name = "Voucher Generation Rule", description = "凭证生成规则"),
        (name = "Voucher Generation", description = "凭证生成"),
        (name = "Accounting", description = "科目管理"),
        (name = "Report", description = "报表生成"),
        (name = "Payment", description = "付款管理"),
        (name = "Approval Config", description = "付款审批配置"),
        (name = "Receivable", description = "应收账款"),
        (name = "Payable", description = "应付账款"),
        (name = "Cost", description = "成本核算"),
        (name = "Reconciliation", description = "对账中心"),
        (name = "Expense", description = "费用管理"),
        (name = "Budget", description = "预算管理"),
        (name = "Counterparty", description = "交易对手财务"),
        (name = "Expense Approval", description = "费用审批"),
        (name = "Health", description = "健康检查"),
        (name = "Settlement-Center", description = "结算对账中心"),
        (name = "Audit-V52", description = "审计 V52 模块"),
        (name = "Compliance-V51", description = "合规 V51 模块"),
        (name = "Reports-V57", description = "报表 V57 自动化与多维分析"),
        (name = "Financial-Reports", description = "财务报表（三大主表/合并报表/订阅）"),
    ),
    info(
        title = "TOPEMS-finance API",
        version = "1.0.0",
        description = "TOPEMS 财务服务 - 凭证管理、科目管理、报表生成、成本核算",
    ),
    servers(
        (url = "http://localhost:8011", description = "本地开发环境"),
    )
)]
pub struct ApiDoc;

// ==================== 别名路径文档补齐（2026-12-02）====================
// 这些路径与已登记 handler 共用同一实现（一条 handler 挂多条 route，注解只写了其中一条）。
// 用影子函数补别名，不改动原 handler。
#[utoipa::path(
    post,
    security(("BearerAuth" = ["finance:audit:write"])),
    path = "/api/finance/audit-v52/alerts/{id}/acknowledge",
    tag = "Auto-Backfill",
    params(
        ("id" = String, Path, description = "id"),
    ),
    responses((status = 200, description = "post /api/finance/audit-v52/alerts/{id}/acknowledge"), (status = 500, description = "服务内部错误")),
)]
fn _doc_audit_v52_alert_acknowledge() {}
#[utoipa::path(
    get,
    security(("BearerAuth" = ["finance:settlement:read"])),
    path = "/api/finance/finance-v55/payments",
    tag = "Auto-Backfill",
    responses((status = 200, description = "get /api/finance/finance-v55/payments"), (status = 500, description = "服务内部错误")),
)]
fn _doc_v55_payments() {}
#[utoipa::path(
    post,
    security(("BearerAuth" = ["finance:report:create"])),
    path = "/api/finance/finance-v57/anomaly/detect",
    tag = "Auto-Backfill",
    responses((status = 200, description = "post /api/finance/finance-v57/anomaly/detect"), (status = 500, description = "服务内部错误")),
)]
fn _doc_v57_anomaly_detect() {}
#[utoipa::path(
    post,
    security(("BearerAuth" = ["finance:treasury:write"])),
    path = "/api/finance/finance-v58/forecast/scenario",
    tag = "Auto-Backfill",
    responses((status = 200, description = "post /api/finance/finance-v58/forecast/scenario"), (status = 500, description = "服务内部错误")),
)]
fn _doc_v58_forecast_scenario() {}
#[utoipa::path(
    get,
    security(("BearerAuth" = ["finance:treasury:read"])),
    path = "/api/finance/finance-v58/forecast/scenarios",
    tag = "Auto-Backfill",
    responses((status = 200, description = "get /api/finance/finance-v58/forecast/scenarios"), (status = 500, description = "服务内部错误")),
)]
fn _doc_v58_forecast_scenarios() {}
#[utoipa::path(
    post,
    security(("BearerAuth" = ["finance:risk:write"])),
    path = "/api/finance/finance-v59/stress/scenario",
    tag = "Auto-Backfill",
    responses((status = 200, description = "post /api/finance/finance-v59/stress/scenario"), (status = 500, description = "服务内部错误")),
)]
fn _doc_v59_stress_scenario() {}
#[utoipa::path(
    get,
    security(("BearerAuth" = ["finance:risk:read"])),
    path = "/api/finance/finance-v59/stress/scenarios",
    tag = "Auto-Backfill",
    responses((status = 200, description = "get /api/finance/finance-v59/stress/scenarios"), (status = 500, description = "服务内部错误")),
)]
fn _doc_v59_stress_scenarios() {}
#[utoipa::path(
    get,
    security(("BearerAuth" = ["finance:decision:read"])),
    path = "/api/finance/finance-v60/alerts/active",
    tag = "Auto-Backfill",
    responses((status = 200, description = "get /api/finance/finance-v60/alerts/active"), (status = 500, description = "服务内部错误")),
)]
fn _doc_v60_alerts_active() {}
#[utoipa::path(
    post,
    security(("BearerAuth" = ["finance:decision:read"])),
    path = "/api/finance/finance-v60/decision/compare",
    tag = "Auto-Backfill",
    responses((status = 200, description = "post /api/finance/finance-v60/decision/compare"), (status = 500, description = "服务内部错误")),
)]
fn _doc_v60_decision_compare() {}
#[utoipa::path(
    post,
    security(("BearerAuth" = ["finance:decision:create"])),
    path = "/api/finance/finance-v60/decision/scenario",
    tag = "Auto-Backfill",
    responses((status = 200, description = "post /api/finance/finance-v60/decision/scenario"), (status = 500, description = "服务内部错误")),
)]
fn _doc_v60_decision_scenario() {}
#[utoipa::path(
    get,
    security(("BearerAuth" = ["finance:decision:read"])),
    path = "/api/finance/finance-v60/decision/scenarios",
    tag = "Auto-Backfill",
    responses((status = 200, description = "get /api/finance/finance-v60/decision/scenarios"), (status = 500, description = "服务内部错误")),
)]
fn _doc_v60_decision_scenarios() {}
#[utoipa::path(
    post,
    security(("BearerAuth" = ["finance:budget:read"])),
    path = "/api/finance/forecast-v53/budget/anomalies",
    tag = "Auto-Backfill",
    responses((status = 200, description = "post /api/finance/forecast-v53/budget/anomalies"), (status = 500, description = "服务内部错误")),
)]
fn _doc_v53_budget_anomalies() {}
#[utoipa::path(
    get,
    security(("BearerAuth" = ["finance:budget:read"])),
    path = "/api/finance/forecasting/alerts",
    tag = "Auto-Backfill",
    responses((status = 200, description = "get /api/finance/forecasting/alerts"), (status = 500, description = "服务内部错误")),
)]
fn _doc_forecasting_alerts() {}
#[utoipa::path(
    post,
    security(("BearerAuth" = ["finance:budget:read"])),
    path = "/api/finance/forecasting/alerts/{alert_id}/acknowledge",
    tag = "Auto-Backfill",
    params(
        ("alert_id" = String, Path, description = "alert_id"),
    ),
    responses((status = 200, description = "post /api/finance/forecasting/alerts/{alert_id}/acknowledge"), (status = 500, description = "服务内部错误")),
)]
fn _doc_forecasting_alert_acknowledge() {}
#[utoipa::path(
    post,
    security(("BearerAuth" = ["finance:budget:read"])),
    path = "/api/finance/forecasting/alerts/{alert_id}/resolve",
    tag = "Auto-Backfill",
    params(
        ("alert_id" = String, Path, description = "alert_id"),
    ),
    responses((status = 200, description = "post /api/finance/forecasting/alerts/{alert_id}/resolve"), (status = 500, description = "服务内部错误")),
)]
fn _doc_forecasting_alert_resolve() {}

#[cfg(test)]
mod openapi_ratchet_tests {
    use super::*;
    use utoipa::OpenApi;

    /// B362：费用/费用审批域 OpenAPI 契约棘轮。
    ///
    /// 此前 12 个费用相关端点中只有 4 个出现在 spec 里，且 3 条注解挂的是真实码之外的
    /// 粗码（`finance:read` / `finance:delete`），路由层实际校验的是
    /// `finance:expense:{read,create,update,delete}` 与
    /// `finance:expense_approval:{read,create,update,delete}`。
    /// 该测试走「注解 → 注册 → 序列化输出」整条链路：漏注册或改粗码即失败。
    const EXPECTED: &[(&str, &str, &str)] = &[
        ("/expenses", "get", "finance:expense:read"),
        ("/expenses", "post", "finance:expense:create"),
        ("/expenses/{id}", "get", "finance:expense:read"),
        ("/expenses/{id}", "put", "finance:expense:update"),
        ("/expenses/{id}", "delete", "finance:expense:delete"),
        ("/expenses/{id}/pay", "post", "finance:expense:update"),
        ("/expense-approvals", "get", "finance:expense_approval:read"),
        (
            "/expense-approvals",
            "post",
            "finance:expense_approval:create",
        ),
        (
            "/expense-approvals/{id}",
            "get",
            "finance:expense_approval:read",
        ),
        (
            "/expense-approvals/{id}",
            "put",
            "finance:expense_approval:update",
        ),
        (
            "/expense-approvals/{id}",
            "delete",
            "finance:expense_approval:delete",
        ),
        (
            "/expense-approvals/{id}/submit",
            "post",
            "finance:expense_approval:update",
        ),
        (
            "/expense-approvals/{id}/approve",
            "post",
            "finance:expense_approval:update",
        ),
        (
            "/expense-approvals/{id}/reimburse",
            "post",
            "finance:expense_approval:update",
        ),
        (
            "/expense-approvals/{id}/reject",
            "post",
            "finance:expense_approval:update",
        ),
    ];

    fn operation_codes(spec: &serde_json::Value, path: &str, method: &str) -> Option<Vec<String>> {
        let op = spec.get("paths")?.get(path)?.get(method)?;
        let codes = op
            .get("security")?
            .as_array()?
            .iter()
            .flat_map(|req| req.as_object().into_iter().flat_map(|o| o.values()))
            .flat_map(|v| v.as_array().into_iter().flat_map(|a| a.iter()))
            .filter_map(|c| c.as_str().map(str::to_owned))
            .collect();
        Some(codes)
    }

    #[test]
    fn expense_paths_are_documented_with_enforced_codes() {
        let spec = serde_json::to_value(ApiDoc::openapi()).expect("spec 序列化");
        let mut missing = Vec::new();
        let mut wrong = Vec::new();
        for (path, method, code) in EXPECTED {
            match operation_codes(&spec, path, method) {
                None => missing.push(format!("{method} {path}")),
                Some(codes) if !codes.iter().any(|c| c == code) => {
                    wrong.push(format!("{method} {path} => {codes:?}（期望 {code}）"));
                }
                Some(_) => {}
            }
        }
        assert!(missing.is_empty(), "spec 缺少路径/方法: {missing:?}");
        assert!(wrong.is_empty(), "spec 权限码与路由不一致: {wrong:?}");
    }

    /// 幽灵码 `finance:approval:admin` 不得再出现在任何 operation 的 security 里。
    #[test]
    fn retired_approval_code_is_gone() {
        let spec = serde_json::to_value(ApiDoc::openapi()).expect("spec 序列化");
        let mut hits = Vec::new();
        if let Some(paths) = spec.get("paths").and_then(|p| p.as_object()) {
            for path in paths.keys() {
                for method in ["get", "post", "put", "delete", "patch"] {
                    let Some(codes) = operation_codes(&spec, path, method) else {
                        continue;
                    };
                    if codes.iter().any(|c| c == "finance:approval:admin") {
                        hits.push(format!("{method} {path}"));
                    }
                }
            }
        }
        assert!(
            hits.is_empty(),
            "幽灵码 finance:approval:admin 仍在: {hits:?}"
        );
    }
}

/// 文档用：GET /api/finance/collections（别名/兼容路径，handler 已另行声明）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["finance:read"])),
    path = "/api/finance/collections",
    tag = "finance",
    responses((status = 200, description = "OK"))
)]
fn _doc_api_finance_collections_get() {}

/// 文档用：POST /api/finance/collections（别名/兼容路径，handler 已另行声明）
#[utoipa::path(
    post,
    security(("BearerAuth" = ["finance:read"])),
    path = "/api/finance/collections",
    tag = "finance",
    responses((status = 200, description = "OK"))
)]
fn _doc_api_finance_collections_post() {}

/// 文档用：POST /api/finance/compliance-v51/reports/generate（别名/兼容路径，handler 已另行声明）
#[utoipa::path(
    post,
    security(("BearerAuth" = ["finance:read"])),
    path = "/api/finance/compliance-v51/reports/generate",
    tag = "finance",
    responses((status = 200, description = "OK"))
)]
fn _doc_api_finance_compliance_v51_reports_generate_post() {}

/// 文档用：POST /api/finance/finance-v56/tax/comparison（别名/兼容路径，handler 已另行声明）
#[utoipa::path(
    post,
    security(("BearerAuth" = ["finance:read"])),
    path = "/api/finance/finance-v56/tax/comparison",
    tag = "finance",
    responses((status = 200, description = "OK"))
)]
fn _doc_api_finance_finance_v56_tax_comparison_post() {}

/// 文档用：POST /api/finance/forecasting/alerts/rules（别名/兼容路径，handler 已另行声明）
#[utoipa::path(
    post,
    security(("BearerAuth" = ["finance:read"])),
    path = "/api/finance/forecasting/alerts/rules",
    tag = "finance",
    responses((status = 200, description = "OK"))
)]
fn _doc_api_finance_forecasting_alerts_rules_post() {}

/// 文档用：GET /api/finance/payment-records（别名/兼容路径，handler 已另行声明）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["finance:read"])),
    path = "/api/finance/payment-records",
    tag = "finance",
    responses((status = 200, description = "OK"))
)]
fn _doc_api_finance_payment_records_get() {}

/// 文档用：POST /api/finance/payment-records（别名/兼容路径，handler 已另行声明）
#[utoipa::path(
    post,
    security(("BearerAuth" = ["finance:read"])),
    path = "/api/finance/payment-records",
    tag = "finance",
    responses((status = 200, description = "OK"))
)]
fn _doc_api_finance_payment_records_post() {}
