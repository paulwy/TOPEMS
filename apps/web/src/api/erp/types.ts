import type { PaginationParams as BasePaginationParams } from '../client';

export interface Asset {
  id: string;
  asset_number: string;
  name: string;
  category?: string;
  brand?: string;
  model?: string;
  purchase_date?: string;
  purchase_amount?: number;
  location?: string;
  responsible_id?: string;
  status: string;
  created_at: string;
  updated_at: string;
  serial_number?: string;
  manufacturer?: string;
  rated_power?: number;
  rated_voltage?: number;
  rated_current?: number;
  specifications?: string;
  image_url?: string;
  department?: string;
}

export interface Expense {
  id: string;
  expense_number: string;
  applicant_name?: string;
  department_id?: string;
  expense_type: string;
  amount: number;
  description?: string;
  expense_date?: string;
  receipt_count?: number;
  status: string;
  approver_id?: string;
  approved_at?: string;
  reimbursed_at?: string;
  created_at: string;
  updated_at: string;
}

export interface Budget {
  id: string;
  department_id?: string;
  budget_type?: string;
  fiscal_year?: string;
  total_budget: number;
  used_amount?: number;
  remaining_amount?: number;
  usage_rate?: number;
  status: string;
  created_at: string;
  updated_at: string;
}

export interface Receivable {
  id: string;
  /** 应收台账编号（后端 receivable_no） */
  receivable_no?: string;
  /** 发票号（后端 invoice_no）；旧字段 invoice_number 保留兼容 */
  invoice_no?: string;
  invoice_number?: string;
  customer_id?: string;
  customer_name?: string;
  supplier_name?: string;
  project_name?: string;
  category?: string;
  amount: number;
  currency?: string;
  invoice_date?: string;
  due_date?: string;
  /** 台账态：active / inactive / archived */
  status: string;
  /** 进度态：unpaid / partial / paid / written_off */
  settlement_status?: 'unpaid' | 'partial' | 'paid' | 'written_off' | string;
  /** 已收金额 */
  received_amount?: number;
  /** 应收余额 = amount - received_amount */
  balance?: number;
  paid_amount?: number;
  created_at: string;
  updated_at: string;
}

export interface Payable {
  id: string;
  /** 应付台账编号（后端 payable_no） */
  payable_no?: string;
  /** 发票号（后端 invoice_no） */
  invoice_no?: string;
  supplier_id?: string;
  supplier_name?: string;
  amount: number;
  currency?: string;
  /** 已付金额 */
  paid_amount?: number;
  /** 应付余额 = amount - paid_amount（前端派生） */
  balance?: number;
  invoice_date?: string;
  due_date?: string;
  description?: string;
  /** 台账态：active / inactive / archived */
  status: string;
  created_at: string;
  updated_at: string;
}

export interface AccountingSubject {
  id: string;
  code: string;
  name: string;
  category?: string | null;
  level: number;
  parent_code?: string | null;
  description?: string | null;
  is_cash_flow: boolean;
  status: string;
  created_at: string;
  updated_at: string;
}

export interface FinancialVoucher {
  id: string;
  voucher_number: string;
  voucher_date: string;
  period: string;
  attachment_count?: number;
  summary?: string;
  maker_id?: string;
  maker_name?: string;
  submitter_id?: string;
  submitter_name?: string;
  checker_id?: string;
  checker_name?: string;
  approver_id?: string;
  approver_name?: string;
  bookkeeper_id?: string;
  bookkeeper_name?: string;
  poster_id?: string;
  poster_name?: string;
  status: string;
  total_debit: number;
  total_credit: number;
  source_system?: string;
  source_id?: string;
  project_id?: string;
  contract_id?: string;
  submitted_at?: string;
  approved_at?: string;
  checked_at?: string;
  posted_at?: string;
  created_at: string;
  updated_at: string;
}

export interface VoucherItemRequest {
  line_number: number;
  subject_code: string;
  subject_name?: string;
  summary?: string;
  debit_amount: number;
  credit_amount: number;
  quantity?: number;
  unit?: string;
  price?: number;
  department_id?: string;
  project_id?: string;
  contract_id?: string;
}

export interface BalanceItem {
  code: string;
  name: string;
  amount: number;
  percentage: number;
}

export interface BalanceSheet {
  assets: BalanceItem[];
  liabilities: BalanceItem[];
  equity: BalanceItem[];
  total_assets: number;
  total_liabilities: number;
  total_equity: number;
  period: string;
}

export interface IncomeItem {
  account_code: string;
  account_name: string;
  amount: number;
}

export interface IncomeStatement {
  period: string;
  revenues: IncomeItem[];
  expenses: IncomeItem[];
  total_revenue: number;
  total_expense: number;
  net_income: number;
}

export interface CashFlowItem {
  item_code: string;
  item_name: string;
  item_type: string;
  amount: number;
  children: CashFlowItem[];
}

export interface CashFlowStatement {
  period: string;
  items: CashFlowItem[];
  total_inflow: number;
  total_outflow: number;
  net_change: number;
  opening_balance: number;
  closing_balance: number;
}

export interface OfficeSupply {
  id: string;
  name: string;
  category?: string;
  quantity: number;
  unit?: string;
  price?: number;
  location?: string;
  status: string;
  created_at: string;
  updated_at: string;
}

export interface MeetingRoom {
  id: string;
  name: string;
  capacity: number;
  location?: string;
  facilities?: string[];
  status: string;
  created_at: string;
  updated_at: string;
}

export interface MeetingBooking {
  id: string;
  room_id: string;
  room_name: string;
  title: string;
  organizer: string;
  start_time: string;
  end_time: string;
  status: string;
  created_at: string;
  updated_at: string;
}

export interface Vehicle {
  id: string;
  plate_number: string;
  brand?: string;
  model?: string;
  vehicle_type?: string;
  status: string;
  driver?: string;
  last_service?: string;
  mileage?: number;
  fuel_type?: string;
  created_at: string;
  updated_at: string;
}

export interface VehicleRequest {
  id: string;
  vehicle_id: string;
  vehicle_plate: string;
  requester: string;
  purpose: string;
  start_time: string;
  end_time: string;
  driver_required: boolean;
  status: string;
  approved_by?: string;
  approved_at?: string;
  rejected_reason?: string;
  created_at: string;
  updated_at: string;
}

export interface OpeningBalance {
  id: string;
  company_id: string;
  subject_code: string;
  subject_name: string;
  period: string;
  debit_balance: number;
  credit_balance: number;
  created_at: string;
  updated_at: string;
}

export interface CreateOpeningBalanceRequest {
  company_id: string;
  subject_code: string;
  subject_name: string;
  period: string;
  debit_balance: number;
  credit_balance: number;
}

export interface CarryForwardRequest {
  from_period: string;
  to_period: string;
}

export interface FixedAsset {
  id: string;
  asset_code: string;
  asset_name: string;
  asset_type: string;
  asset_category?: string;
  purchase_date: string;
  original_value: number;
  accumulated_depreciation: number;
  net_value: number;
  depreciation_method: string;
  expected_life: number;
  salvage_value: number;
  monthly_depreciation: number;
  useful_life_months?: number;
  depreciation_period?: string;
  location?: string;
  responsible_id?: string;
  department_id?: string;
  status: string;
  created_at: string;
  updated_at: string;
}

export interface DepreciateRequest {
  period: string;
  asset_ids?: string[];
}

/** 固定资产调拨台账（QA-0025）：一行一次调拨，提交即更新资产当前归属。 */
export interface AssetTransfer {
  id: string;
  tenant_id?: string;
  company_id?: string;
  asset_id: string;
  asset_number?: string;
  asset_name?: string;
  from_department_id?: string;
  from_department_name?: string;
  from_location?: string;
  to_department_id?: string;
  to_department_name?: string;
  to_location?: string;
  responsible_id?: string;
  responsible_name?: string;
  transfer_date: string;
  reason: string;
  description?: string;
  applicant_id?: string;
  applicant_name?: string;
  created_at: string;
  updated_at: string;
}

/**
 * 资产调拨单创建请求：与 `svc/erp/src/modules/asset_transfer.rs::CreateAssetTransferRequest`
 * 逐字段对齐。`responsible_id` / `responsible_person` 后端从未接收（列也不存在），
 * 传入只会被静默丢弃，故删除；责任人改走 `to_responsible_id`（HRM 员工 uuid）。
 */
export interface CreateAssetTransferRequest {
  asset_id: string;
  from_department?: string;
  from_department_id?: string;
  from_location?: string;
  from_responsible_id?: string;
  to_department?: string;
  to_department_id?: string;
  to_location?: string;
  to_responsible_id?: string;
  transfer_date: string;
  reason: string;
  description?: string;
}

export interface DepreciationResult {
  depreciated_count: number;
  /** 本期已计提、被期间幂等跳过 */
  skipped_count?: number;
  /** 已提足（累计折旧 ≥ 原值）被跳过 */
  skipped_fully_depreciated?: number;
  errors: string[];
  period: string;
}

export interface BankAccount {
  id: string;
  company_id: string;
  bank_name: string;
  branch_name?: string;
  account_name: string;
  account_number: string;
  account_type: string;
  balance: number;
  currency: string;
  status: string;
  created_at: string;
  updated_at: string;
}

export interface Announcement {
  id: string;
  title: string;
  content?: string;
  author: string;
  status: string;
  priority?: string;
  publish_at?: string;
  expire_at?: string;
  created_at: string;
  updated_at: string;
}

export interface PaginationParams extends BasePaginationParams {
  status?: string;
}

export type { PaginatedResult } from '@/api/client';
