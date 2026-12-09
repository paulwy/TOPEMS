import type {
  BalanceSheet as ERPBalanceSheetType,
  IncomeStatement as ERPIncomeStatementType,
  CashFlowStatement as ERPCashFlowStatementType,
} from '../erp/types';
import { apiClient, downloadBlob } from '../client';
import type {
  BalanceSheet,
  IncomeStatement,
  CashFlowStatement,
  ReportQueryParams,
  AccountBalance,
  PaginatedResult,
  ApiResponse,
  BusinessOverview,
  ProjectFinancialSummary,
  MonthlyTrend,
  DepartmentFinancialSummary,
  AgingAnalysis,
  CashFlowAnalysis,
  ExpenseAnalysis,
  ProfitAnalysis,
  FinancialOverview,
  StatutoryBalanceSheet,
  StatutoryIncomeStatement,
  AccountBalanceReport,
} from '../../types/finance';

/** 法定报表生成入参（company_id 必传，单公司租户也不省略） */
export interface GenerateStatutoryReportParams {
  company_id: string;
  period: string;
  currency_code?: string;
}

/** 报表生命周期动作入参（后端 ApprovalRequest 同名结构，5 个端点共用） */
export interface ReportLifecycleRequest {
  report_type: string;
  report_id: string;
  /** approve 时的备注 */
  comment?: string;
  /** reject 时的驳回理由 */
  reason?: string;
}

/** 生命周期动作的返回体（后端只回状态回执，不是完整报表） */
export interface ReportLifecycleReceipt {
  report_id?: string;
  status?: string;
  [key: string]: unknown;
}

/** 单个期间的借贷/净额汇总（/reports/comparison 的 current / previous） */
export interface ReportPeriodNet {
  period: string;
  /** 后端 Decimal 序列化为字符串，消费方统一 Number() 包一层 */
  total_debit: number | string;
  total_credit: number | string;
  net: number | string;
}

/** 期间对比（后端 /reports/comparison：两个期间各自的借贷/净额 + 变动与增长率） */
export interface ReportComparison {
  report_type: string;
  current: ReportPeriodNet;
  previous: ReportPeriodNet;
  changes: { net_change: number | string; growth_rate: number };
}

/** 同比对比（后端 /reports/year-over-year：本期 vs 去年同期的借贷/净额 + 变动与增长率） */
export interface ReportYearOverYear {
  report_type: string;
  current: ReportPeriodNet;
  previous_year: ReportPeriodNet;
  changes: { net_change: number | string; growth_rate: number };
}

/** 已生成报表存档条目（finance.financial_reports，三表 history 共用一个结构） */
export interface FinancialReportHistoryItem {
  id: string;
  report_type: string;
  org_id?: string | null;
  company_id: string;
  period: string;
  currency_code: string;
  status: string;
  /** 报表正文（后端原样回传的 JSON，列表场景不展示） */
  data?: unknown;
  generated_at?: string | null;
  approved_at?: string | null;
}

/** 报表存档列表（后端 items/total/page/page_size 分页结构） */
export interface FinancialReportHistoryPage {
  items: FinancialReportHistoryItem[];
  total: number;
  page: number;
  page_size: number;
}

/** 三表历史列表入参：company_id 必传（单公司租户也不省略），period 为 YYYYMM */
export interface ReportHistoryParams {
  company_id: string;
  start_period: string;
  end_period: string;
  currency_code?: string;
  page?: number;
  page_size?: number;
}

/** 趋势点（后端 /reports/trend：逐期净额与环比增长率，period 为 YYYYMM） */
export interface ReportTrendPoint {
  period: string;
  value: number | string;
  growth_rate: number;
}

/** 生成接口成功时 data 的外层结构：报表正文在 data.data */
export interface GeneratedReportEnvelope<T> {
  id: string;
  report_type: string;
  company_id: string;
  period: string;
  currency_code: string;
  status: string;
  approval_status: string;
  data: T;
  generated_at?: string;
}

/**
 * 期间统一成后端账套口径 YYYYMM。
 * UI 的 month 控件是 YYYY-MM，而 generate 接口按原样匹配 ledger.period（202611）。
 */
export function toBackendPeriod(period: string): string {
  return period.replace(/-/g, '');
}

export const reportApi = {
  getBalanceSheet: (params: ReportQueryParams): Promise<ApiResponse<BalanceSheet>> => {
    return apiClient.finance.get('/reports/balance-sheet', {
      params,
    });
  },

  getIncomeStatement: (params: ReportQueryParams): Promise<ApiResponse<IncomeStatement>> => {
    return apiClient.finance.get('/reports/income-statement', {
      params,
    });
  },

  getCashFlowStatement: (params: ReportQueryParams): Promise<ApiResponse<CashFlowStatement>> => {
    return apiClient.finance.get('/reports/cash-flow', {
      params,
    });
  },

  getAccountBalanceReport: (params: {
    org_id: string;
    period: string;
    account_ids?: string[];
    level?: number;
    show_zero_balance?: boolean;
  }): Promise<
    ApiResponse<{
      items: AccountBalance[];
      total_records: number;
    }>
  > => {
    return apiClient.finance.get('/reports/account-balance', {
      params,
    });
  },

  getAccountLedger: (params: {
    account_id: string;
    start_period: string;
    end_period: string;
    org_id?: string;
    department_id?: string;
    project_id?: string;
    page?: number;
    page_size?: number;
  }): Promise<
    ApiResponse<
      PaginatedResult<{
        date: string;
        voucher_no: string;
        summary: string;
        debit: number;
        credit: number;
        balance: number;
        counterparty?: string;
      }>
    >
  > => {
    return apiClient.finance.get('/reports/account-ledger', {
      params,
    });
  },

  getDimensionDetail: (params: {
    dimension: string;
    dimension_id: string;
    start_period: string;
    end_period: string;
    org_id?: string;
  }): Promise<ApiResponse<unknown>> => {
    return apiClient.finance.get('/reports/dimension-detail', {
      params,
    });
  },

  exportBalanceSheet: async (params: ReportQueryParams): Promise<Blob> => {
    return downloadBlob('finance', '/reports/balance-sheet/export', {
      params: params as unknown as Record<string, unknown>,
    });
  },

  exportIncomeStatement: async (params: ReportQueryParams): Promise<Blob> => {
    return downloadBlob('finance', '/reports/income-statement/export', {
      params: params as unknown as Record<string, unknown>,
    });
  },

  exportCashFlowStatement: async (params: ReportQueryParams): Promise<Blob> => {
    return downloadBlob('finance', '/reports/cash-flow/export', {
      params: params as unknown as Record<string, unknown>,
    });
  },

  // === B1 API迁移: 从@/api/erp/finance/report.ts迁移的10个独有方法 ===

  getBusinessOverview: (params?: { period?: string }): Promise<ApiResponse<BusinessOverview>> => {
    return apiClient.finance.get('/reports/business-overview', {
      params,
    });
  },

  getProjectSummary: (params?: {
    project_id?: string;
  }): Promise<ApiResponse<ProjectFinancialSummary[]>> => {
    return apiClient.finance.get('/reports/project-summary', {
      params,
    });
  },

  getMonthlyTrend: (): Promise<ApiResponse<MonthlyTrend[]>> => {
    return apiClient.finance.get('/reports/monthly-trend');
  },

  getDepartmentSummary: (params?: {
    department_id?: string;
  }): Promise<ApiResponse<DepartmentFinancialSummary[]>> => {
    return apiClient.finance.get('/reports/department-summary', {
      params,
    });
  },

  getAgingAnalysis: (): Promise<ApiResponse<AgingAnalysis[]>> => {
    return apiClient.finance.get('/reports/aging-analysis');
  },

  /**
   * 期间对比（P2/下线候选收口）：后端 financial_reports::get_report_comparison 按期间汇总
   * 借贷与净额，回 current/previous/changes。period 走 YYYYMM（兼容 YYYY-MM）。
   */
  getReportComparison: (params: {
    report_type?: string;
    org_id?: string;
    period_from: string;
    period_to: string;
  }): Promise<ApiResponse<ReportComparison>> => {
    return apiClient.finance.get('/reports/comparison', {
      params,
    });
  },

  /**
   * 同比对比（后端 financial_reports::get_report_year_over_year）：本期 vs 去年同期，
   * 返回 current / previous_year / changes（net_change + growth_rate）。
   * 两个期间均由调用方显式给出，后端按 period 直查 core_finance_ledger 汇总借贷与净额。
   */
  getReportYearOverYear: (params: {
    report_type?: string;
    current_period: string;
    previous_year_period: string;
  }): Promise<ApiResponse<ReportYearOverYear>> => {
    return apiClient.finance.get('/reports/year-over-year', {
      params,
    });
  },

  /** 资产负债表历史：finance.financial_reports 里已生成的 balance_sheet 报表存档（分页） */
  getBalanceSheetHistory: (
    params: ReportHistoryParams
  ): Promise<ApiResponse<FinancialReportHistoryPage>> => {
    return apiClient.finance.get('/reports/balance-sheet/history', { params });
  },

  /** 利润表历史：已生成的 income_statement 报表存档（分页） */
  getIncomeStatementHistory: (
    params: ReportHistoryParams
  ): Promise<ApiResponse<FinancialReportHistoryPage>> => {
    return apiClient.finance.get('/reports/income-statement/history', { params });
  },

  /** 现金流量表历史：已生成的 cash_flow 报表存档（分页） */
  getCashFlowHistory: (
    params: ReportHistoryParams
  ): Promise<ApiResponse<FinancialReportHistoryPage>> => {
    return apiClient.finance.get('/reports/cash-flow/history', { params });
  },

  /** 报表趋势：逐期净额 + 环比增长率（financial_reports::get_report_trend） */
  getReportTrend: (params: {
    report_type?: string;
    org_id?: string;
    period_from: string;
    period_to: string;
    account_codes?: string;
  }): Promise<ApiResponse<ReportTrendPoint[]>> => {
    return apiClient.finance.get('/reports/trend', {
      params,
    });
  },

  getVoucherStatistics: (params?: {
    period?: string;
  }): Promise<ApiResponse<Record<string, unknown>>> => {
    return apiClient.finance.get('/reports/voucher-statistics', {
      params,
    });
  },

  getCashFlowAnalysis: (params?: { period?: string }): Promise<ApiResponse<CashFlowAnalysis>> => {
    return apiClient.finance.get('/reports/cash-flow-analysis', {
      params,
    });
  },

  getExpenseAnalysis: (params?: { period?: string }): Promise<ApiResponse<ExpenseAnalysis>> => {
    return apiClient.finance.get('/reports/expense-analysis', {
      params,
    });
  },

  getProfitAnalysis: (params?: { period?: string }): Promise<ApiResponse<ProfitAnalysis>> => {
    return apiClient.finance.get('/reports/profit-analysis', {
      params,
    });
  },

  getFinancialOverview: (params?: { period?: string }): Promise<ApiResponse<FinancialOverview>> => {
    return apiClient.finance.get('/reports/financial-overview', {
      params,
    });
  },

  // === P3 法定报表（映射驱动，新契约） ===
  generateBalanceSheet: (
    params: GenerateStatutoryReportParams
  ): Promise<ApiResponse<GeneratedReportEnvelope<StatutoryBalanceSheet>>> => {
    return apiClient.finance.post('/reports/balance-sheet/generate', {
      ...params,
      period: toBackendPeriod(params.period),
    });
  },

  generateIncomeStatement: (
    params: GenerateStatutoryReportParams
  ): Promise<ApiResponse<GeneratedReportEnvelope<StatutoryIncomeStatement>>> => {
    return apiClient.finance.post('/reports/income-statement/generate', {
      ...params,
      period: toBackendPeriod(params.period),
    });
  },

  getAccountBalanceReportV2: (params: {
    company_id: string;
    period: string;
  }): Promise<ApiResponse<AccountBalanceReport>> => {
    return apiClient.finance.get('/reports/account-balance', {
      params: { ...params, period: toBackendPeriod(params.period) },
    });
  },

  /** 法定现金流量表生成（与管理口径 /reports/cash-flow 不是同一条） */
  generateCashFlowStatement: (
    params: GenerateStatutoryReportParams
  ): Promise<ApiResponse<GeneratedReportEnvelope<CashFlowStatement>>> => {
    return apiClient.finance.post('/reports/cash-flow/generate', {
      ...params,
      period: toBackendPeriod(params.period),
    });
  },

  // === 报表生命周期：提交审批 → 审批通过/驳回 → 锁定/解锁 ===
  // 后端状态机：draft/rejected --submit--> pending --approve--> approved --lock--> locked
  //             pending --reject--> rejected；locked --unlock--> draft
  submitReportForApproval: (
    req: ReportLifecycleRequest
  ): Promise<ApiResponse<ReportLifecycleReceipt>> => {
    return apiClient.finance.post('/reports/submit-approval', req);
  },

  approveReport: (req: ReportLifecycleRequest): Promise<ApiResponse<ReportLifecycleReceipt>> => {
    return apiClient.finance.post('/reports/approve', req);
  },

  rejectReport: (req: ReportLifecycleRequest): Promise<ApiResponse<ReportLifecycleReceipt>> => {
    return apiClient.finance.post('/reports/reject', req);
  },

  lockReport: (req: ReportLifecycleRequest): Promise<ApiResponse<ReportLifecycleReceipt>> => {
    return apiClient.finance.post('/reports/lock', req);
  },

  unlockReport: (req: ReportLifecycleRequest): Promise<ApiResponse<ReportLifecycleReceipt>> => {
    return apiClient.finance.post('/reports/unlock', req);
  },
};

/**
 * 旧版命名兼容：ERP 页面使用 financeReportApi.balanceSheet() 等短方法名。
 * 参数宽松（仅 period 等常用字段），适配旧页面调用。
 * 返回类型按 ERP 页面使用的 @/api/erp/types 模型（total_assets 等字段）对齐。
 */
type ReportParams = { period?: string; [key: string]: unknown };

type ERPBalanceSheet = ERPBalanceSheetType;
type ERPIncomeStatement = ERPIncomeStatementType;
type ERPCashFlowStatement = ERPCashFlowStatementType;

export const financeReportApi = {
  balanceSheet: (params: ReportParams) =>
    reportApi.getBalanceSheet(params as unknown as ReportQueryParams) as unknown as Promise<
      ApiResponse<ERPBalanceSheet>
    >,
  incomeStatement: (params: ReportParams) =>
    reportApi.getIncomeStatement(params as unknown as ReportQueryParams) as unknown as Promise<
      ApiResponse<ERPIncomeStatement>
    >,
  cashFlowStatement: (params: ReportParams) =>
    reportApi.getCashFlowStatement(params as unknown as ReportQueryParams) as unknown as Promise<
      ApiResponse<ERPCashFlowStatement>
    >,
  agingAnalysis: reportApi.getAgingAnalysis,
  reportComparison: reportApi.getReportComparison,
  reportYearOverYear: reportApi.getReportYearOverYear,
  balanceSheetHistory: reportApi.getBalanceSheetHistory,
  incomeStatementHistory: reportApi.getIncomeStatementHistory,
  cashFlowHistory: reportApi.getCashFlowHistory,
  reportTrend: reportApi.getReportTrend,
  accountBalanceReport: reportApi.getAccountBalanceReport,
  accountLedger: reportApi.getAccountLedger,
  departmentSummary: reportApi.getDepartmentSummary,
  voucherStatistics: reportApi.getVoucherStatistics,
  cashFlowAnalysis: reportApi.getCashFlowAnalysis,
  expenseAnalysis: reportApi.getExpenseAnalysis,
  profitAnalysis: reportApi.getProfitAnalysis,
  financialOverview: reportApi.getFinancialOverview,
  businessOverview: reportApi.getBusinessOverview,
  monthlyTrend: reportApi.getMonthlyTrend,
  // 单表导出：返回真实 CSV Blob（后端 text/csv 附件流），供报表页「导出」按钮使用。
  exportBalanceSheet: reportApi.exportBalanceSheet,
  exportIncomeStatement: reportApi.exportIncomeStatement,
};

export default reportApi;
