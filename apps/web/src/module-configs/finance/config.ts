import { lazyWithRetry } from '@/routes/utils';
import type { RouteConfigV2, RouteModuleConfig } from '@/routes/v2/types';
import type { ModuleNavConfig } from '@/lib/navigation/types';
import { FINANCE_PATHS } from './paths';
import i18n from '@/i18n';

export const financeModuleConfig: RouteModuleConfig = {
  code: 'finance',
  get name() {
    return i18n.t('shared.config.finance_name');
  },
  nameKey: 'shared.config.finance_name',
  icon: 'Wallet',
  path: FINANCE_PATHS.root,
  source: 'plugin',
  suite: 'finance',
  status: 'online',
  order: 8,
  get description() {
    return i18n.t('finance.nav.module_name_desc');
  },
  permission: 'finance:dashboard:read',
  routes: [
    {
      path: FINANCE_PATHS.dashboard,
      element: lazyWithRetry(
        () => import('@/components/finance/FinanceDashboardPage'),
        'FinanceDashboardPage'
      ),
      module: 'finance',
      code: 'finance-dashboard',
      get title() {
        return i18n.t('finance.nav.finance-dashboard');
      },
      titleKey: 'finance.nav.finance-dashboard',
      template: 'dashboard',
      group: 'overview',
      requiredPermissions: ['finance:dashboard:read'],
      action: 'read',
    } satisfies RouteConfigV2,
    {
      path: FINANCE_PATHS.ledger,
      element: lazyWithRetry(
        () => import('@/components/finance/FinanceLedgerPage'),
        'FinanceLedgerPage'
      ),
      module: 'finance',
      code: 'finance-ledger',
      get title() {
        return i18n.t('finance.nav.finance-ledger');
      },
      titleKey: 'finance.nav.finance-ledger',
      template: 'list',
      group: 'business',
      requiredPermissions: ['finance:ledger:read', 'finance:dashboard:read'],
      action: 'read',
    } satisfies RouteConfigV2,
    {
      path: '/finance/accounts',
      element: lazyWithRetry(
        () => import('@/components/finance/FinanceLedgerPage'),
        'FinanceLedgerPage'
      ),
      module: 'finance',
      code: 'finance-accounts',
      get title() {
        return i18n.t('finance.nav.finance-ledger');
      },
      titleKey: 'finance.nav.finance-ledger',
      template: 'list',
      group: 'business',
      requiredPermissions: ['finance:ledger:read', 'finance:dashboard:read'],
      action: 'read',
    } satisfies RouteConfigV2,
    {
      path: FINANCE_PATHS.vouchers,
      element: lazyWithRetry(
        () => import('@/components/finance/FinanceVoucherPage'),
        'FinanceVoucherPage'
      ),
      module: 'finance',
      code: 'finance-vouchers',
      get title() {
        return i18n.t('finance.nav.finance-vouchers');
      },
      titleKey: 'finance.nav.finance-vouchers',
      template: 'list',
      group: 'business',
      requiredPermissions: ['finance:voucher:read', 'finance:dashboard:read'],
      action: 'read',
    } satisfies RouteConfigV2,
    {
      path: FINANCE_PATHS.voucherCreate,
      element: lazyWithRetry(
        () => import('@/components/finance/VoucherCreatePage'),
        'VoucherCreatePage'
      ),
      module: 'finance',
      code: 'finance-voucher-create',
      get title() {
        return i18n.t('finance.nav.finance-voucher-create');
      },
      titleKey: 'finance.nav.finance-voucher-create',
      template: 'form',
      group: 'business',
      // 批26：移除与凭证创建无语义关系的 finance:dashboard:write（dashboard:write 按 hasPermission
      // 聚合规则只覆盖 dashboard 资源的 create/update/delete，不是域级写总闸）。
      requiredPermissions: ['finance:voucher:create'],
      action: 'write',
    } satisfies RouteConfigV2,
    {
      path: FINANCE_PATHS.voucherDetail,
      element: lazyWithRetry(
        () => import('@/components/finance/VoucherDetailPage'),
        'VoucherDetailPage'
      ),
      module: 'finance',
      code: 'finance-voucher-detail',
      get title() {
        return i18n.t('finance.nav.finance-voucher-detail');
      },
      titleKey: 'finance.nav.finance-voucher-detail',
      template: 'detail',
      group: 'business',
      requiredPermissions: ['finance:voucher:read', 'finance:dashboard:read'],
      action: 'read',
    } satisfies RouteConfigV2,
    {
      path: FINANCE_PATHS.receivablePayable,
      element: lazyWithRetry(
        () => import('@/components/finance/FinanceReceivablePayablePage'),
        'FinanceReceivablePayablePage'
      ),
      module: 'finance',
      code: 'finance-receivable-payable',
      get title() {
        return i18n.t('finance.nav.finance-receivable-payable');
      },
      titleKey: 'finance.nav.finance-receivable-payable',
      template: 'list',
      group: 'business',
      requiredPermissions: ['finance:receivable_payable:read', 'finance:dashboard:read'],
      action: 'read',
    } satisfies RouteConfigV2,
    {
      path: FINANCE_PATHS.receipts,
      element: lazyWithRetry(
        () => import('@/components/finance/FinanceReceiptPage'),
        'FinanceReceiptPage'
      ),
      module: 'finance',
      code: 'finance-receipts',
      get title() {
        return i18n.t('finance.nav.finance-receipts');
      },
      titleKey: 'finance.nav.finance-receipts',
      template: 'list',
      group: 'business',
      requiredPermissions: ['finance:receipt:read', 'finance:dashboard:read'],
      action: 'read',
    } satisfies RouteConfigV2,
    {
      path: FINANCE_PATHS.prepayments,
      element: lazyWithRetry(
        () => import('@/components/finance/FinancePrepaymentPage'),
        'FinancePrepaymentPage'
      ),
      module: 'finance',
      code: 'finance-prepayments',
      get title() {
        return i18n.t('finance.nav.finance-prepayments');
      },
      titleKey: 'finance.nav.finance-prepayments',
      template: 'list',
      group: 'business',
      requiredPermissions: ['finance:receivable:read', 'finance:dashboard:read'],
      action: 'read',
    } satisfies RouteConfigV2,
    {
      path: FINANCE_PATHS.bankAccounts,
      element: lazyWithRetry(
        () => import('@/components/finance/BankAccountManagementPage'),
        'BankAccountManagementPage'
      ),
      module: 'finance',
      code: 'admin-bank-account',
      get title() {
        return i18n.t('admin.nav.admin-bank-account');
      },
      titleKey: 'admin.nav.admin-bank-account',
      template: 'list',
      group: 'business',
      requiredPermissions: ['finance:bank_account:read', 'finance:dashboard:read'],
      action: 'read',
    } satisfies RouteConfigV2,
    {
      path: FINANCE_PATHS.refunds,
      element: lazyWithRetry(
        () => import('@/components/finance/FinanceRefundPage'),
        'FinanceRefundPage'
      ),
      module: 'finance',
      code: 'finance-refunds',
      get title() {
        return i18n.t('finance.nav.finance-refunds');
      },
      titleKey: 'finance.nav.finance-refunds',
      template: 'list',
      group: 'business',
      requiredPermissions: ['finance:receivable:read', 'finance:dashboard:read'],
      action: 'read',
    } satisfies RouteConfigV2,
    {
      path: FINANCE_PATHS.payments,
      element: lazyWithRetry(
        () => import('@/components/finance/FinancePaymentPage'),
        'FinancePaymentPage'
      ),
      module: 'finance',
      code: 'finance-payments',
      get title() {
        return i18n.t('finance.nav.finance-payments');
      },
      titleKey: 'finance.nav.finance-payments',
      template: 'list',
      group: 'business',
      requiredPermissions: ['finance:payment:read', 'finance:dashboard:read'],
      action: 'read',
    } satisfies RouteConfigV2,
    {
      path: FINANCE_PATHS.approvalConfig,
      element: lazyWithRetry(
        () => import('@/components/finance/FinanceApprovalConfigPage'),
        'FinanceApprovalConfigPage'
      ),
      module: 'finance',
      code: 'finance-approval-config',
      get title() {
        return i18n.t('finance.nav.finance-approval-config');
      },
      titleKey: 'finance.nav.finance-approval-config',
      template: 'list',
      group: 'setting',
      requiredPermissions: ['finance:dashboard:admin'],
      action: 'admin',
    } satisfies RouteConfigV2,
    {
      path: FINANCE_PATHS.invoices,
      element: lazyWithRetry(
        () => import('@/components/finance/FinanceInvoicePage'),
        'FinanceInvoicePage'
      ),
      module: 'finance',
      code: 'finance-invoices',
      get title() {
        return i18n.t('finance.nav.finance-invoices');
      },
      titleKey: 'finance.nav.finance-invoices',
      template: 'list',
      group: 'master',
      requiredPermissions: ['finance:invoice:read', 'finance:dashboard:read'],
      action: 'read',
    } satisfies RouteConfigV2,
    {
      path: FINANCE_PATHS.tax,
      element: lazyWithRetry(() => import('@/components/finance/FinanceTaxPage'), 'FinanceTaxPage'),
      module: 'finance',
      code: 'finance-tax',
      get title() {
        return i18n.t('finance.nav.finance-tax');
      },
      titleKey: 'finance.nav.finance-tax',
      template: 'list',
      group: 'business',
      requiredPermissions: ['finance:tax:read', 'finance:dashboard:read'],
      action: 'read',
    } satisfies RouteConfigV2,
    {
      path: FINANCE_PATHS.currency,
      element: lazyWithRetry(
        () => import('@/components/finance/FinanceCurrencyPage'),
        'FinanceCurrencyPage'
      ),
      module: 'finance',
      code: 'finance-currency',
      get title() {
        return i18n.t('finance.nav.finance-currency');
      },
      titleKey: 'finance.nav.finance-currency',
      template: 'list',
      group: 'master',
      requiredPermissions: ['finance:currency:read', 'finance:dashboard:read'],
      action: 'read',
    } satisfies RouteConfigV2,
    {
      path: FINANCE_PATHS.period,
      element: lazyWithRetry(
        () => import('@/components/finance/FinancePeriodPage'),
        'FinancePeriodPage'
      ),
      module: 'finance',
      code: 'finance-period',
      get title() {
        return i18n.t('finance.nav.finance-period');
      },
      titleKey: 'finance.nav.finance-period',
      template: 'list',
      group: 'master',
      requiredPermissions: ['finance:period:read', 'finance:dashboard:read'],
      action: 'read',
    } satisfies RouteConfigV2,
    {
      path: FINANCE_PATHS.expense,
      element: lazyWithRetry(
        () => import('@/components/finance/FinanceExpensePage'),
        'FinanceExpensePage'
      ),
      module: 'finance',
      code: 'finance-expense',
      get title() {
        return i18n.t('finance.nav.finance-expense');
      },
      titleKey: 'finance.nav.finance-expense',
      template: 'list',
      group: 'master',
      requiredPermissions: ['finance:expense:read', 'finance:dashboard:read'],
      action: 'read',
    } satisfies RouteConfigV2,
    {
      path: FINANCE_PATHS.expenseApproval,
      element: lazyWithRetry(
        () => import('@/components/finance/FinanceExpenseApprovalPage'),
        'FinanceExpenseApprovalPage'
      ),
      module: 'finance',
      code: 'finance-expense-approval',
      get title() {
        return i18n.t('finance.nav.finance-expense-approval');
      },
      titleKey: 'finance.nav.finance-expense-approval',
      template: 'wizard',
      group: 'setting',
      requiredPermissions: [
        'finance:expense_approval:read',
        'finance:dashboard:read',
        'finance:settlement:approve',
      ],
      action: 'read',
    } satisfies RouteConfigV2,
    {
      path: FINANCE_PATHS.expenseLimits,
      element: lazyWithRetry(
        () => import('@/components/finance/FinanceExpenseLimitPage'),
        'FinanceExpenseLimitPage'
      ),
      module: 'finance',
      code: 'finance-expense-limits',
      get title() {
        return i18n.t('finance.nav.finance-expense-limits');
      },
      titleKey: 'finance.nav.finance-expense-limits',
      template: 'list',
      group: 'setting',
      requiredPermissions: ['finance:expense_approval:read', 'finance:dashboard:read'],
      action: 'read',
    } satisfies RouteConfigV2,
    {
      path: FINANCE_PATHS.loans,
      element: lazyWithRetry(
        () => import('@/components/finance/FinanceLoanPage'),
        'FinanceLoanPage'
      ),
      module: 'finance',
      code: 'finance-loans',
      get title() {
        return i18n.t('finance.nav.finance-loans');
      },
      titleKey: 'finance.nav.finance-loans',
      template: 'list',
      group: 'business',
      requiredPermissions: ['finance:loan:read'],
      action: 'read',
    } satisfies RouteConfigV2,
    {
      path: FINANCE_PATHS.cashPools,
      element: lazyWithRetry(() => import('@/components/finance/CashPoolPage'), 'CashPoolPage'),
      module: 'finance',
      code: 'finance-cash-pools',
      get title() {
        return i18n.t('finance.nav.finance-cash-pools');
      },
      titleKey: 'finance.nav.finance-cash-pools',
      template: 'list',
      group: 'business',
      requiredPermissions: ['finance:treasury:read'],
      action: 'read',
    } satisfies RouteConfigV2,
    {
      path: FINANCE_PATHS.liquidity,
      element: lazyWithRetry(
        () => import('@/components/finance/LiquidityBoardPage'),
        'LiquidityBoardPage'
      ),
      module: 'finance',
      code: 'finance-liquidity',
      get title() {
        return i18n.t('finance.nav.finance-liquidity');
      },
      titleKey: 'finance.nav.finance-liquidity',
      template: 'list',
      group: 'business',
      requiredPermissions: ['finance:treasury:read'],
      action: 'read',
    } satisfies RouteConfigV2,
    {
      path: FINANCE_PATHS.settlementV55,
      element: lazyWithRetry(
        () => import('@/components/finance/SettlementWorkbenchPage'),
        'SettlementWorkbenchPage'
      ),
      module: 'finance',
      code: 'finance-settlement-v55',
      get title() {
        return i18n.t('finance.nav.finance-settlement-v55');
      },
      titleKey: 'finance.nav.finance-settlement-v55',
      template: 'list',
      group: 'business',
      requiredPermissions: ['finance:settlement:read'],
      action: 'read',
    } satisfies RouteConfigV2,
    {
      path: FINANCE_PATHS.riskControl,
      element: lazyWithRetry(
        () => import('@/components/finance/RiskControlWorkbenchPage'),
        'RiskControlWorkbenchPage'
      ),
      module: 'finance',
      code: 'finance-risk-control',
      get title() {
        return i18n.t('finance.nav.finance-risk-control');
      },
      titleKey: 'finance.nav.finance-risk-control',
      template: 'list',
      group: 'business',
      requiredPermissions: ['finance:risk:read'],
      action: 'read',
    } satisfies RouteConfigV2,
    {
      path: FINANCE_PATHS.taxV56,
      element: lazyWithRetry(
        () => import('@/components/finance/TaxCompliancePage'),
        'TaxCompliancePage'
      ),
      module: 'finance',
      code: 'finance-tax-v56',
      get title() {
        return i18n.t('finance.nav.finance-tax-v56');
      },
      titleKey: 'finance.nav.finance-tax-v56',
      template: 'list',
      group: 'business',
      requiredPermissions: ['finance:tax:read'],
      action: 'read',
    } satisfies RouteConfigV2,
    {
      path: FINANCE_PATHS.forecastV53,
      element: lazyWithRetry(
        () => import('@/components/finance/ForecastWorkbenchPage'),
        'ForecastWorkbenchPage'
      ),
      module: 'finance',
      code: 'finance-forecast-v53',
      get title() {
        return i18n.t('finance.nav.finance-forecast-v53');
      },
      titleKey: 'finance.nav.finance-forecast-v53',
      template: 'list',
      group: 'business',
      requiredPermissions: ['finance:report:read'],
      action: 'read',
    } satisfies RouteConfigV2,
    {
      path: FINANCE_PATHS.reportsV57,
      element: lazyWithRetry(
        () => import('@/components/finance/ReportsWorkbenchPage'),
        'ReportsWorkbenchPage'
      ),
      module: 'finance',
      code: 'finance-reports-v57',
      get title() {
        return i18n.t('finance.nav.finance-reports-v57');
      },
      titleKey: 'finance.nav.finance-reports-v57',
      template: 'list',
      group: 'business',
      requiredPermissions: ['finance:report:read'],
      action: 'read',
    } satisfies RouteConfigV2,
    {
      path: FINANCE_PATHS.auditV52,
      element: lazyWithRetry(
        () => import('@/components/finance/AuditWorkbenchPage'),
        'AuditWorkbenchPage'
      ),
      module: 'finance',
      code: 'finance-audit-v52',
      get title() {
        return i18n.t('finance.nav.finance-audit-v52');
      },
      titleKey: 'finance.nav.finance-audit-v52',
      template: 'list',
      group: 'business',
      requiredPermissions: ['finance:audit:read'],
      action: 'read',
    } satisfies RouteConfigV2,
    {
      path: FINANCE_PATHS.decisionV60,
      element: lazyWithRetry(
        () => import('@/components/finance/DecisionWorkbenchPage'),
        'DecisionWorkbenchPage'
      ),
      module: 'finance',
      code: 'finance-decision-v60',
      get title() {
        return i18n.t('finance.nav.finance-decision-v60');
      },
      titleKey: 'finance.nav.finance-decision-v60',
      template: 'list',
      group: 'business',
      requiredPermissions: ['finance:decision:read'],
      action: 'read',
    } satisfies RouteConfigV2,
    {
      path: FINANCE_PATHS.cost,
      element: lazyWithRetry(
        () => import('@/components/finance/FinanceCostPage'),
        'FinanceCostPage'
      ),
      module: 'finance',
      code: 'finance-cost',
      get title() {
        return i18n.t('finance.nav.finance-cost');
      },
      titleKey: 'finance.nav.finance-cost',
      template: 'list',
      group: 'business',
      requiredPermissions: ['finance:cost:read', 'finance:dashboard:read'],
      action: 'read',
    } satisfies RouteConfigV2,
    {
      path: FINANCE_PATHS.assets,
      element: lazyWithRetry(
        () => import('@/components/finance/FinanceAssetPage'),
        'FinanceAssetPage'
      ),
      module: 'finance',
      code: 'finance-assets',
      get title() {
        return i18n.t('finance.nav.finance-assets');
      },
      titleKey: 'finance.nav.finance-assets',
      template: 'list',
      group: 'business',
      requiredPermissions: ['finance:asset:read', 'finance:dashboard:read'],
      action: 'read',
    } satisfies RouteConfigV2,
    {
      path: FINANCE_PATHS.budget,
      element: lazyWithRetry(
        () => import('@/components/finance/BudgetManagementPage'),
        'BudgetManagementPage'
      ),
      module: 'finance',
      code: 'finance-budget',
      get title() {
        return i18n.t('finance.nav.finance-budget');
      },
      titleKey: 'finance.nav.finance-budget',
      template: 'list',
      group: 'business',
      requiredPermissions: ['finance:budget:read', 'finance:dashboard:read'],
      action: 'read',
    } satisfies RouteConfigV2,
    {
      path: FINANCE_PATHS.budgetDetail,
      element: lazyWithRetry(
        () => import('@/components/finance/FinanceBudgetDetailPage'),
        'FinanceBudgetDetailPage'
      ),
      module: 'finance',
      code: 'finance-budget-detail',
      get title() {
        return i18n.t('finance.nav.finance-budget-detail');
      },
      titleKey: 'finance.nav.finance-budget-detail',
      template: 'detail',
      group: 'business',
      requiredPermissions: ['finance:budget:read', 'finance:dashboard:read'],
      action: 'read',
    } satisfies RouteConfigV2,
    {
      path: FINANCE_PATHS.openingBalance,
      element: lazyWithRetry(
        () => import('@/components/finance/OpeningBalancePage'),
        'OpeningBalancePage'
      ),
      module: 'finance',
      code: 'finance-opening-balance',
      get title() {
        return i18n.t('finance.nav.finance-opening-balance');
      },
      titleKey: 'finance.nav.finance-opening-balance',
      template: 'form',
      group: 'business',
      requiredPermissions: ['finance:opening_balance:read', 'finance:dashboard:read'],
      action: 'read',
    } satisfies RouteConfigV2,
    {
      path: FINANCE_PATHS.consolidation,
      element: lazyWithRetry(
        () => import('@/components/finance/ConsolidationScopePage'),
        'ConsolidationScopePage'
      ),
      module: 'finance',
      code: 'finance-consolidation',
      get title() {
        return i18n.t('finance.nav.finance-consolidation');
      },
      titleKey: 'finance.nav.finance-consolidation',
      template: 'list',
      group: 'analytics',
      requiredPermissions: ['finance:consolidation:read', 'finance:dashboard:read'],
      action: 'read',
    } satisfies RouteConfigV2,
    {
      path: FINANCE_PATHS.consolidationReports,
      element: lazyWithRetry(
        () => import('@/components/finance/ConsolidationReportsPage'),
        'ConsolidationReportsPage'
      ),
      module: 'finance',
      code: 'finance-consolidation-reports',
      get title() {
        return i18n.t('finance.nav.finance-consolidation-reports');
      },
      titleKey: 'finance.nav.finance-consolidation-reports',
      template: 'stats',
      group: 'analytics',
      requiredPermissions: ['finance:consolidation:read', 'finance:dashboard:read'],
      action: 'read',
    } satisfies RouteConfigV2,
    {
      path: FINANCE_PATHS.consolidationInternalTransactions,
      element: lazyWithRetry(
        () => import('@/components/finance/InternalTransactionsPage'),
        'InternalTransactionsPage'
      ),
      module: 'finance',
      code: 'finance-consolidation-internal-transactions',
      get title() {
        return i18n.t('finance.nav.finance-internal-transactions');
      },
      titleKey: 'finance.nav.finance-internal-transactions',
      template: 'list',
      group: 'analytics',
      requiredPermissions: ['finance:consolidation:read', 'finance:dashboard:read'],
      action: 'read',
    } satisfies RouteConfigV2,
    {
      path: FINANCE_PATHS.reports,
      element: lazyWithRetry(
        () => import('@/components/finance/FinanceReportsPage'),
        'FinanceReportsPage'
      ),
      module: 'finance',
      code: 'finance-reports',
      get title() {
        return i18n.t('finance.nav.finance-reports');
      },
      titleKey: 'finance.nav.finance-reports',
      template: 'stats',
      group: 'analytics',
      requiredPermissions: ['finance:report:read', 'finance:dashboard:read'],
      action: 'read',
    } satisfies RouteConfigV2,
    {
      path: FINANCE_PATHS.reportSubscriptions,
      element: lazyWithRetry(
        () => import('@/components/finance/ReportSubscriptionsPage'),
        'ReportSubscriptionsPage'
      ),
      module: 'finance',
      code: 'finance-report-subscriptions',
      get title() {
        return i18n.t('finance.nav.finance-report-subscriptions');
      },
      titleKey: 'finance.nav.finance-report-subscriptions',
      template: 'list',
      group: 'analytics',
      requiredPermissions: ['finance:report:read', 'finance:admin'],
      action: 'write',
    } satisfies RouteConfigV2,
    {
      path: FINANCE_PATHS.financialAnalysis,
      element: lazyWithRetry(
        () => import('@/components/finance/FinancialAnalysisPage'),
        'FinancialAnalysisPage'
      ),
      module: 'finance',
      code: 'erp-financial-analysis',
      get title() {
        return i18n.t('erp.nav.erp-financial-analysis');
      },
      titleKey: 'erp.nav.erp-financial-analysis',
      template: 'stats',
      group: 'analytics',
      requiredPermissions: ['finance:report:read', 'finance:dashboard:read'],
      action: 'read',
    } satisfies RouteConfigV2,
    {
      path: FINANCE_PATHS.accountBalanceReport,
      element: lazyWithRetry(
        () => import('@/components/finance/statutory/AccountBalanceReportPage'),
        'AccountBalanceReportPage'
      ),
      module: 'finance',
      code: 'finance-account-balance-report',
      get title() {
        return i18n.t('finance.nav.finance-account-balance-report');
      },
      titleKey: 'finance.nav.finance-account-balance-report',
      template: 'list',
      group: 'analytics',
      requiredPermissions: ['finance:report:read', 'finance:dashboard:read'],
      action: 'read',
    } satisfies RouteConfigV2,
    {
      path: FINANCE_PATHS.balanceSheetReport,
      element: lazyWithRetry(
        () => import('@/components/finance/statutory/BalanceSheetReportPage'),
        'BalanceSheetReportPage'
      ),
      module: 'finance',
      code: 'finance-balance-sheet-report',
      get title() {
        return i18n.t('finance.nav.finance-balance-sheet-report');
      },
      titleKey: 'finance.nav.finance-balance-sheet-report',
      template: 'list',
      group: 'analytics',
      requiredPermissions: ['finance:report:read', 'finance:dashboard:read'],
      action: 'read',
    } satisfies RouteConfigV2,
    {
      path: FINANCE_PATHS.incomeStatementReport,
      element: lazyWithRetry(
        () => import('@/components/finance/statutory/IncomeStatementReportPage'),
        'IncomeStatementReportPage'
      ),
      module: 'finance',
      code: 'finance-income-statement-report',
      get title() {
        return i18n.t('finance.nav.finance-income-statement-report');
      },
      titleKey: 'finance.nav.finance-income-statement-report',
      template: 'list',
      group: 'analytics',
      requiredPermissions: ['finance:report:read', 'finance:dashboard:read'],
      action: 'read',
    } satisfies RouteConfigV2,
  ],
};

// ---- 导航配置（供导航注册表使用） ----
export const financeNavConfig: ModuleNavConfig = {
  code: 'finance',
  get name() {
    return i18n.t('finance.nav.module_name');
  },
  nameKey: 'finance.nav.module_name',
  icon: 'Wallet',
  path: FINANCE_PATHS.root,
  permission: 'finance:dashboard:read',
  source: 'plugin',
  suite: 'finance',
  status: 'online',
  order: 8,
  get description() {
    return i18n.t('finance.nav.module_name_desc');
  },
  navItems: [
    {
      code: 'finance-dashboard',
      get label() {
        return i18n.t('finance.nav.finance-dashboard');
      },
      labelKey: 'finance.nav.finance-dashboard',
      icon: 'LayoutDashboard',
      path: FINANCE_PATHS.dashboard,
      permission: 'finance:dashboard:read',
      order: 0,
      group: 'overview',
      showInTabs: true,
      get description() {
        return i18n.t('finance.nav.finance-dashboard_desc');
      },
    },
    {
      code: 'finance-vouchers',
      get label() {
        return i18n.t('finance.nav.finance-vouchers');
      },
      labelKey: 'finance.nav.finance-vouchers',
      icon: 'FileText',
      path: FINANCE_PATHS.vouchers,
      permission: 'finance:voucher:read',
      order: 1,
      group: 'business',
      showInTabs: true,
      get description() {
        return i18n.t('finance.nav.finance-vouchers_desc');
      },
    },
    {
      code: 'finance-ledger',
      get label() {
        return i18n.t('finance.nav.finance-ledger');
      },
      labelKey: 'finance.nav.finance-ledger',
      icon: 'FileSpreadsheet',
      path: FINANCE_PATHS.ledger,
      permission: 'finance:ledger:read',
      order: 2,
      group: 'business',
      get description() {
        return i18n.t('finance.nav.finance-ledger_desc');
      },
    },
    {
      code: 'finance-receivable-payable',
      get label() {
        return i18n.t('finance.nav.finance-receivable-payable');
      },
      labelKey: 'finance.nav.finance-receivable-payable',
      icon: 'TrendingUp',
      path: FINANCE_PATHS.receivablePayable,
      permission: 'finance:receivable_payable:read',
      order: 3,
      group: 'business',
      get description() {
        return i18n.t('finance.nav.finance-receivable-payable_desc');
      },
    },
    {
      code: 'finance-receipts',
      get label() {
        return i18n.t('finance.nav.finance-receipts');
      },
      labelKey: 'finance.nav.finance-receipts',
      icon: 'ArrowDownCircle',
      path: FINANCE_PATHS.receipts,
      permission: 'finance:receipt:read',
      order: 4,
      group: 'business',
      get description() {
        return i18n.t('finance.nav.finance-receipts_desc');
      },
    },
    {
      code: 'finance-prepayments',
      get label() {
        return i18n.t('finance.nav.finance-prepayments');
      },
      labelKey: 'finance.nav.finance-prepayments',
      icon: 'AccountBalanceWallet',
      path: FINANCE_PATHS.prepayments,
      permission: 'finance:receivable:read',
      order: 5,
      group: 'business',
      get description() {
        return i18n.t('finance.nav.finance-prepayments_desc');
      },
    },
    {
      code: 'admin-bank-account',
      get label() {
        return i18n.t('admin.nav.admin-bank-account');
      },
      labelKey: 'admin.nav.admin-bank-account',
      icon: 'CreditCard',
      path: FINANCE_PATHS.bankAccounts,
      permission: 'finance:bank_account:read',
      order: 6,
      group: 'business',
      get description() {
        return i18n.t('admin.nav.admin-bank-account_desc');
      },
    },
    {
      code: 'finance-refunds',
      get label() {
        return i18n.t('finance.nav.finance-refunds');
      },
      labelKey: 'finance.nav.finance-refunds',
      icon: 'RotateCcw',
      path: FINANCE_PATHS.refunds,
      permission: 'finance:receivable:read',
      order: 7,
      group: 'business',
      get description() {
        return i18n.t('finance.nav.finance-refunds_desc');
      },
    },
    {
      code: 'finance-payments',
      get label() {
        return i18n.t('finance.nav.finance-payments');
      },
      labelKey: 'finance.nav.finance-payments',
      icon: 'ArrowUpCircle',
      path: FINANCE_PATHS.payments,
      permission: 'finance:payment:read',
      order: 5,
      group: 'business',
      get description() {
        return i18n.t('finance.nav.finance-payments_desc');
      },
    },
    {
      code: 'finance-approval-config',
      get label() {
        return i18n.t('finance.nav.finance-approval-config');
      },
      labelKey: 'finance.nav.finance-approval-config',
      icon: 'Settings',
      path: FINANCE_PATHS.approvalConfig,
      permission: 'finance:dashboard:admin',
      order: 6,
      group: 'setting',
      showInSidebar: false,
      get description() {
        return i18n.t('finance.nav.finance-approval-config_desc');
      },
    },
    {
      code: 'finance-invoices',
      get label() {
        return i18n.t('finance.nav.finance-invoices');
      },
      labelKey: 'finance.nav.finance-invoices',
      icon: 'FileText',
      path: FINANCE_PATHS.invoices,
      permission: 'finance:invoice:read',
      order: 6,
      group: 'master',
      showInSidebar: false,
      get description() {
        return i18n.t('finance.nav.finance-invoices_desc');
      },
    },
    {
      code: 'finance-expense',
      get label() {
        return i18n.t('finance.nav.finance-expense');
      },
      labelKey: 'finance.nav.finance-expense',
      icon: 'CreditCard',
      path: FINANCE_PATHS.expense,
      permission: 'finance:expense:read',
      order: 7,
      group: 'master',
      showInSidebar: false,
      get description() {
        return i18n.t('finance.nav.finance-expense_desc');
      },
    },
    {
      code: 'finance-expense-approval',
      get label() {
        return i18n.t('finance.nav.finance-expense-approval');
      },
      labelKey: 'finance.nav.finance-expense-approval',
      icon: 'ClipboardList',
      path: FINANCE_PATHS.expenseApproval,
      permission: 'finance:expense_approval:read',
      order: 8,
      group: 'setting',
      showInSidebar: true,
      get description() {
        return i18n.t('finance.nav.finance-expense-approval_desc');
      },
    },
    {
      code: 'finance-expense-limits',
      get label() {
        return i18n.t('finance.nav.finance-expense-limits');
      },
      labelKey: 'finance.nav.finance-expense-limits',
      icon: 'SlidersHorizontal',
      path: FINANCE_PATHS.expenseLimits,
      permission: 'finance:expense_approval:read',
      order: 9,
      group: 'setting',
      showInSidebar: true,
      get description() {
        return i18n.t('finance.nav.finance-expense-limits_desc');
      },
    },
    {
      code: 'finance-loans',
      get label() {
        return i18n.t('finance.nav.finance-loans');
      },
      labelKey: 'finance.nav.finance-loans',
      icon: 'Wallet',
      path: FINANCE_PATHS.loans,
      permission: 'finance:loan:read',
      order: 10,
      group: 'business',
      showInSidebar: true,
      get description() {
        return i18n.t('finance.nav.finance-loans_desc');
      },
    },
    {
      code: 'finance-cash-pools',
      get label() {
        return i18n.t('finance.nav.finance-cash-pools');
      },
      labelKey: 'finance.nav.finance-cash-pools',
      icon: 'Wallet',
      path: FINANCE_PATHS.cashPools,
      permission: 'finance:treasury:read',
      order: 11,
      group: 'business',
      showInSidebar: true,
      get description() {
        return i18n.t('finance.nav.finance-cash-pools_desc');
      },
    },
    {
      code: 'finance-liquidity',
      get label() {
        return i18n.t('finance.nav.finance-liquidity');
      },
      labelKey: 'finance.nav.finance-liquidity',
      icon: 'Gauge',
      path: FINANCE_PATHS.liquidity,
      permission: 'finance:treasury:read',
      order: 12,
      group: 'business',
      showInSidebar: true,
      get description() {
        return i18n.t('finance.nav.finance-liquidity_desc');
      },
    },
    {
      code: 'finance-settlement-v55',
      get label() {
        return i18n.t('finance.nav.finance-settlement-v55');
      },
      labelKey: 'finance.nav.finance-settlement-v55',
      icon: 'Receipt',
      path: FINANCE_PATHS.settlementV55,
      permission: 'finance:settlement:read',
      order: 13,
      group: 'business',
      showInSidebar: true,
      get description() {
        return i18n.t('finance.nav.finance-settlement-v55_desc');
      },
    },
    {
      code: 'finance-budget',
      get label() {
        return i18n.t('finance.nav.finance-budget');
      },
      labelKey: 'finance.nav.finance-budget',
      icon: 'PieChart',
      path: FINANCE_PATHS.budget,
      permission: 'finance:budget:read',
      order: 6,
      group: 'business',
      showInSidebar: false,
      get description() {
        return i18n.t('finance.nav.finance-budget_desc');
      },
    },
    {
      code: 'finance-assets',
      get label() {
        return i18n.t('finance.nav.finance-assets');
      },
      labelKey: 'finance.nav.finance-assets',
      icon: 'Briefcase',
      path: FINANCE_PATHS.assets,
      permission: 'finance:asset:read',
      order: 7,
      group: 'business',
      showInSidebar: false,
      get description() {
        return i18n.t('finance.nav.finance-assets_desc');
      },
    },
    {
      code: 'finance-risk-control',
      get label() {
        return i18n.t('finance.nav.finance-risk-control');
      },
      labelKey: 'finance.nav.finance-risk-control',
      icon: 'Shield',
      path: FINANCE_PATHS.riskControl,
      permission: 'finance:risk:read',
      order: 14,
      group: 'business',
      showInSidebar: true,
      get description() {
        return i18n.t('finance.nav.finance-risk-control_desc');
      },
    },
    {
      code: 'finance-tax-v56',
      get label() {
        return i18n.t('finance.nav.finance-tax-v56');
      },
      labelKey: 'finance.nav.finance-tax-v56',
      icon: 'FileText',
      path: FINANCE_PATHS.taxV56,
      permission: 'finance:tax:read',
      order: 15,
      group: 'business',
      showInSidebar: true,
      get description() {
        return i18n.t('finance.nav.finance-tax-v56_desc');
      },
    },
    {
      code: 'finance-forecast-v53',
      get label() {
        return i18n.t('finance.nav.finance-forecast-v53');
      },
      labelKey: 'finance.nav.finance-forecast-v53',
      icon: 'TrendingUp',
      path: FINANCE_PATHS.forecastV53,
      permission: 'finance:report:read',
      order: 16,
      group: 'business',
      showInSidebar: true,
      get description() {
        return i18n.t('finance.nav.finance-forecast-v53_desc');
      },
    },
    {
      code: 'finance-reports-v57',
      get label() {
        return i18n.t('finance.nav.finance-reports-v57');
      },
      labelKey: 'finance.nav.finance-reports-v57',
      icon: 'BarChart3',
      path: FINANCE_PATHS.reportsV57,
      permission: 'finance:report:read',
      order: 17,
      group: 'business',
      showInSidebar: true,
      get description() {
        return i18n.t('finance.nav.finance-reports-v57_desc');
      },
    },
    {
      code: 'finance-audit-v52',
      get label() {
        return i18n.t('finance.nav.finance-audit-v52');
      },
      labelKey: 'finance.nav.finance-audit-v52',
      icon: 'ShieldCheck',
      path: FINANCE_PATHS.auditV52,
      permission: 'finance:audit:read',
      order: 17,
      group: 'business',
      showInSidebar: true,
      get description() {
        return i18n.t('finance.nav.finance-audit-v52_desc');
      },
    },
    {
      code: 'finance-decision-v60',
      get label() {
        return i18n.t('finance.nav.finance-decision-v60');
      },
      labelKey: 'finance.nav.finance-decision-v60',
      icon: 'Brain',
      path: FINANCE_PATHS.decisionV60,
      permission: 'finance:decision:read',
      order: 18,
      group: 'business',
      showInSidebar: true,
      get description() {
        return i18n.t('finance.nav.finance-decision-v60_desc');
      },
    },
    {
      code: 'finance-tax',
      get label() {
        return i18n.t('finance.nav.finance-tax');
      },
      labelKey: 'finance.nav.finance-tax',
      icon: 'FileCheck',
      path: FINANCE_PATHS.tax,
      permission: 'finance:tax:read',
      order: 8,
      group: 'business',
      showInSidebar: false,
      get description() {
        return i18n.t('finance.nav.finance-tax_desc');
      },
    },
    {
      code: 'finance-cost',
      get label() {
        return i18n.t('finance.nav.finance-cost');
      },
      labelKey: 'finance.nav.finance-cost',
      icon: 'BarChart3',
      path: FINANCE_PATHS.cost,
      permission: 'finance:cost:read',
      order: 9,
      group: 'business',
      showInSidebar: false,
      get description() {
        return i18n.t('finance.nav.finance-cost_desc');
      },
    },
    {
      code: 'finance-reports',
      get label() {
        return i18n.t('finance.nav.finance-reports');
      },
      labelKey: 'finance.nav.finance-reports',
      icon: 'FileSpreadsheet',
      path: FINANCE_PATHS.reports,
      permission: 'finance:report:read',
      order: 1,
      group: 'analytics',
      showInTabs: true,
      get description() {
        return i18n.t('finance.nav.finance-reports_desc');
      },
    },
    {
      code: 'finance-report-subscriptions',
      get label() {
        return i18n.t('finance.nav.finance-report-subscriptions');
      },
      labelKey: 'finance.nav.finance-report-subscriptions',
      icon: 'Bell',
      path: FINANCE_PATHS.reportSubscriptions,
      permission: 'finance:admin',
      order: 3,
      group: 'analytics',
      get description() {
        return i18n.t('finance.nav.finance-report-subscriptions_desc');
      },
    },
    {
      code: 'erp-financial-analysis',
      get label() {
        return i18n.t('erp.nav.erp-financial-analysis');
      },
      labelKey: 'erp.nav.erp-financial-analysis',
      icon: 'BarChart3',
      path: FINANCE_PATHS.financialAnalysis,
      permission: 'finance:report:read',
      order: 2,
      group: 'analytics',
      get description() {
        return i18n.t('erp.nav.erp-financial-analysis_desc');
      },
    },
    {
      code: 'finance-account-balance-report',
      get label() {
        return i18n.t('finance.nav.finance-account-balance-report');
      },
      labelKey: 'finance.nav.finance-account-balance-report',
      icon: 'Table',
      path: FINANCE_PATHS.accountBalanceReport,
      permission: 'finance:report:read',
      order: 2,
      group: 'analytics',
      showInSidebar: true,
      get description() {
        return i18n.t('finance.nav.finance-account-balance-report_desc');
      },
    },
    {
      code: 'finance-balance-sheet-report',
      get label() {
        return i18n.t('finance.nav.finance-balance-sheet-report');
      },
      labelKey: 'finance.nav.finance-balance-sheet-report',
      icon: 'FileSpreadsheet',
      path: FINANCE_PATHS.balanceSheetReport,
      permission: 'finance:report:read',
      order: 3,
      group: 'analytics',
      showInSidebar: true,
      get description() {
        return i18n.t('finance.nav.finance-balance-sheet-report_desc');
      },
    },
    {
      code: 'finance-income-statement-report',
      get label() {
        return i18n.t('finance.nav.finance-income-statement-report');
      },
      labelKey: 'finance.nav.finance-income-statement-report',
      icon: 'TrendingUp',
      path: FINANCE_PATHS.incomeStatementReport,
      permission: 'finance:report:read',
      order: 4,
      group: 'analytics',
      showInSidebar: true,
      get description() {
        return i18n.t('finance.nav.finance-income-statement-report_desc');
      },
    },
    {
      code: 'finance-opening-balance',
      get label() {
        return i18n.t('finance.nav.finance-opening-balance');
      },
      labelKey: 'finance.nav.finance-opening-balance',
      icon: 'CircleDot',
      path: FINANCE_PATHS.openingBalance,
      permission: 'finance:opening_balance:read',
      order: 10,
      group: 'business',
      showInSidebar: false,
      get description() {
        return i18n.t('finance.nav.finance-opening-balance_desc');
      },
    },
    {
      code: 'finance-consolidation',
      get label() {
        return i18n.t('finance.nav.finance-consolidation');
      },
      labelKey: 'finance.nav.finance-consolidation',
      icon: 'Layers',
      path: FINANCE_PATHS.consolidation,
      permission: 'finance:consolidation:read',
      order: 3,
      group: 'analytics',
      showInSidebar: false,
      get description() {
        return i18n.t('finance.nav.finance-consolidation_desc');
      },
    },
    {
      code: 'finance-consolidation-reports',
      get label() {
        return i18n.t('finance.nav.finance-consolidation-reports');
      },
      labelKey: 'finance.nav.finance-consolidation-reports',
      icon: 'FileSpreadsheet',
      path: FINANCE_PATHS.consolidationReports,
      permission: 'finance:consolidation:read',
      order: 4,
      group: 'analytics',
      showInSidebar: false,
      get description() {
        return i18n.t('finance.nav.finance-consolidation-reports_desc');
      },
    },
    {
      code: 'finance-consolidation-internal-transactions',
      get label() {
        return i18n.t('finance.nav.finance-internal-transactions');
      },
      labelKey: 'finance.nav.finance-internal-transactions',
      icon: 'ArrowLeftRight',
      path: FINANCE_PATHS.consolidationInternalTransactions,
      permission: 'finance:consolidation:read',
      order: 5,
      group: 'analytics',
      get description() {
        return i18n.t('finance.nav.finance-internal-transactions_desc');
      },
    },
    {
      code: 'finance-budget-detail',
      get label() {
        return i18n.t('finance.nav.finance-budget-detail');
      },
      labelKey: 'finance.nav.finance-budget-detail',
      icon: 'PieChart',
      path: FINANCE_PATHS.budgetDetail,
      permission: 'finance:budget:read',
      order: 11,
      group: 'business',
      showInSidebar: false,
      get description() {
        return i18n.t('finance.nav.finance-budget-detail_desc');
      },
    },
  ],
};

export { FINANCE_PATHS } from './paths';
