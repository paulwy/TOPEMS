// 注意：本文件金额字段对应 svc/finance/src/modules/treasury_v58.rs，后端仍是 f64
//（实体层金额债，见 docs/developer/standards/money-type-convention.md §3.2），
// 因此前端保持 number；等后端改 Decimal（出参即字符串）再切 Money + parseMoney。
import { apiClient } from '../client';
import type { ApiResponse } from '../client';

// ==================== 类型定义（对齐 svc/finance/src/modules/treasury_v58.rs）====================

export interface CashPool {
  id: string;
  name: string;
  pool_type: string;
  currency: string;
  balance: number;
  entities: string[];
  created_at: string;
}

export interface PoolAllocation {
  id: string;
  pool_id: string;
  entity_id: string;
  amount: number;
  percentage: number;
  allocated_at: string;
}

export interface PoolTransfer {
  id: string;
  from_pool: string;
  to_pool: string;
  amount: number;
  currency: string;
  reference: string;
  status: string;
  created_at: string;
}

export interface ForecastScenario {
  id: string;
  name: string;
  scenario_type: string;
  horizon_days: number;
  assumptions?: unknown;
  confidence: number;
}

export interface ForecastResult {
  id: string;
  scenario_id: string;
  date: string;
  inflow: number;
  outflow: number;
  net: number;
  closing_balance: number;
  confidence_interval?: unknown;
}

export interface LiquidityTarget {
  id: string;
  entity_id: string;
  min_balance: number;
  max_balance: number;
  target_balance: number;
  currency: string;
}

export interface OptimizationResult {
  id: string;
  entity_id: string;
  recommended_actions?: unknown;
  projected_savings: number;
  risk_level: string;
}

export interface LiquiditySnapshotEntity {
  entity_id: string;
  currency: string;
  current_balance: number;
  min_balance: number;
  max_balance: number;
  target_balance: number;
  position: 'below_minimum' | 'above_maximum' | 'within_range' | string;
}

export interface LiquiditySnapshot {
  entity_count: number;
  total_target_balance: number;
  total_min_balance: number;
  total_max_balance: number;
  entities: LiquiditySnapshotEntity[];
  generated_at: string;
}

export interface ForecastSummaryItem {
  scenario_id: string;
  name: string;
  type: string;
  horizon_days: number;
  total_inflow: number;
  total_outflow: number;
  net: number;
  confidence: number;
}

export interface ForecastSummary {
  total_scenarios: number;
  total_inflow_all_scenarios: number;
  total_outflow_all_scenarios: number;
  net_cash_flow_all: number;
  scenarios: ForecastSummaryItem[];
}

export interface ScenarioComparisonItem {
  scenario_id: string;
  name: string;
  type: string;
  horizon_days: number;
  total_inflow: number;
  total_outflow: number;
  net_cash_flow: number;
  ending_balance: number;
}

export interface ScenarioComparison {
  scenario_count: number;
  scenarios: ScenarioComparisonItem[];
}

export interface ConsolidateEntityDetail {
  entity_id: string;
  allocated_amount: number;
  allocations_count: number;
}

export interface ConsolidateResult {
  pool_id: string;
  pool_name: string;
  pool_type: string;
  currency: string;
  total_consolidated: number;
  entity_count: number;
  entities: ConsolidateEntityDetail[];
}

export interface ExecuteActionResult {
  entity_id: string;
  action_type: string;
  amount: number;
  reason: string;
  executed_at: string;
  status: string;
  message: string;
}

// ==================== 请求类型 ====================

export interface CreatePoolRequest {
  name: string;
  pool_type?: string;
  currency?: string;
  entities?: string[];
}

export interface AllocationItem {
  entity_id: string;
  amount: number;
  percentage?: number;
}

export interface AllocateFundsRequest {
  pool_id: string;
  allocations: AllocationItem[];
}

export interface TransferRequest {
  from_pool: string;
  to_pool: string;
  amount: number;
  currency?: string;
  reference: string;
}

export interface ConsolidateRequest {
  pool_id: string;
  entity_ids?: string[];
}

export interface CreateScenarioRequest {
  name: string;
  scenario_type?: string;
  horizon_days?: number;
  assumptions?: unknown;
}

export interface RunForecastRequest {
  scenario_id: string;
  entity_ids?: string[];
}

export interface CompareScenariosRequest {
  scenario_ids: string[];
}

export interface UpdateAssumptionsRequest {
  assumptions: unknown;
}

export interface OptimizeRequest {
  entity_ids?: string[];
}

export interface ExecuteActionRequest {
  action_id?: string;
  entity_id: string;
  action_type: string;
  amount: number;
  reason?: string;
}

export interface SetTargetRequest {
  entity_id: string;
  min_balance: number;
  max_balance: number;
  target_balance: number;
  currency?: string;
}

// ==================== API ====================

export const treasuryV58Api = {
  // ---------- 现金池 ----------

  createPool(data: CreatePoolRequest): Promise<ApiResponse<CashPool>> {
    return apiClient.finance.post('/finance-v58/pool', data);
  },

  listPools(): Promise<ApiResponse<CashPool[]>> {
    return apiClient.finance.get('/finance-v58/pools');
  },

  getPool(id: string): Promise<ApiResponse<CashPool>> {
    return apiClient.finance.get(`/finance-v58/pool/${id}`);
  },

  allocateFunds(data: AllocateFundsRequest): Promise<ApiResponse<PoolAllocation[]>> {
    return apiClient.finance.post('/finance-v58/pool/allocate', data);
  },

  transfer(data: TransferRequest): Promise<ApiResponse<PoolTransfer>> {
    return apiClient.finance.post('/finance-v58/pool/transfer', data);
  },

  getPoolBalance(id: string): Promise<ApiResponse<CashPool>> {
    return apiClient.finance.get(`/finance-v58/pool/${id}/balance`);
  },

  getPoolHistory(id: string): Promise<ApiResponse<PoolTransfer[]>> {
    return apiClient.finance.get(`/finance-v58/pool/${id}/history`);
  },

  consolidateCash(data: ConsolidateRequest): Promise<ApiResponse<ConsolidateResult>> {
    return apiClient.finance.post('/finance-v58/pool/consolidate', data);
  },

  // ---------- 资金预测 ----------

  createScenario(data: CreateScenarioRequest): Promise<ApiResponse<ForecastScenario>> {
    return apiClient.finance.post('/finance-v58/forecast/scenario', data);
  },

  runForecast(data: RunForecastRequest): Promise<ApiResponse<ForecastResult[]>> {
    return apiClient.finance.post('/finance-v58/forecast/run', data);
  },

  getForecast(scenarioId: string): Promise<ApiResponse<ForecastResult[]>> {
    return apiClient.finance.get(`/finance-v58/forecast/${scenarioId}`);
  },

  listScenarios(): Promise<ApiResponse<ForecastScenario[]>> {
    return apiClient.finance.get('/finance-v58/forecast/scenarios');
  },

  compareScenarios(data: CompareScenariosRequest): Promise<ApiResponse<ScenarioComparison>> {
    return apiClient.finance.post('/finance-v58/forecast/compare', data);
  },

  getForecastSummary(): Promise<ApiResponse<ForecastSummary>> {
    return apiClient.finance.get('/finance-v58/forecast/summary');
  },

  updateAssumptions(
    scenarioId: string,
    data: UpdateAssumptionsRequest
  ): Promise<ApiResponse<ForecastScenario>> {
    return apiClient.finance.put(`/finance-v58/forecast/${scenarioId}/assumptions`, data);
  },

  // ---------- 流动性 ----------

  getLiquiditySnapshot(): Promise<ApiResponse<LiquiditySnapshot>> {
    return apiClient.finance.get('/finance-v58/liquidity/snapshot');
  },

  optimizeLiquidity(data: OptimizeRequest = {}): Promise<ApiResponse<OptimizationResult[]>> {
    return apiClient.finance.post('/finance-v58/liquidity/optimize', data);
  },

  getRecommendations(): Promise<ApiResponse<OptimizationResult[]>> {
    return apiClient.finance.get('/finance-v58/liquidity/recommendations');
  },

  executeAction(data: ExecuteActionRequest): Promise<ApiResponse<ExecuteActionResult>> {
    return apiClient.finance.post('/finance-v58/liquidity/action', data);
  },

  getTargets(): Promise<ApiResponse<LiquidityTarget[]>> {
    return apiClient.finance.get('/finance-v58/liquidity/targets');
  },

  setTarget(targetId: string, data: SetTargetRequest): Promise<ApiResponse<LiquidityTarget>> {
    return apiClient.finance.put(`/finance-v58/liquidity/target/${targetId}`, data);
  },

  getOptimizationHistory(): Promise<ApiResponse<OptimizationResult[]>> {
    return apiClient.finance.get('/finance-v58/liquidity/history');
  },
};

export default treasuryV58Api;
