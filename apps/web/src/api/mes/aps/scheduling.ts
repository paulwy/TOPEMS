import apiClient from '../../client';
import type { ApiResponse } from '../../client';

interface ApsScheduleRequest {
  order_ids?: string[];
  schedule_start?: string;
  strategy?: 'forward' | 'backward' | 'bidirectional' | 'bottleneck_driven';
  optimization_weights?: {
    minimize_makespan: number;
    minimize_tardiness: number;
    maximize_utilization: number;
    minimize_idle_time: number;
  };
  overwrite_existing?: boolean;
}

export interface ApsScheduleItem {
  order_id: string;
  /** 后端字段为 `order_no`（此前误写成 orderNo，导致排程结果表格「订单号」列恒空） */
  order_no: string;
  product_id?: string | null;
  product_name: string;
  product_code: string;
  quantity: number;
  /** 优先级标签（与 mes.production_orders.priority 同域：low/normal/high/urgent） */
  priority?: string | null;
  planned_start: string;
  planned_end: string;
  work_station_id: string;
  work_station_name: string;
  equipment_id?: string;
  equipment_name?: string;
  process_id?: string;
  process_name?: string;
  setup_time_hours: number;
  processing_time_hours: number;
  material_ready: boolean;
  feasibility_score: number;
  risk_level: 'low' | 'medium' | 'high' | 'critical';
}

export interface ApsScheduleResult {
  schedule_id: string;
  schedule_no: string;
  total_orders: number;
  scheduled_orders: number;
  unscheduled_orders: number;
  estimated_completion: string;
  total_makespan_hours: number;
  average_utilization: number;
  tardy_count: number;
  items: ApsScheduleItem[];
  warnings: string[];
}

interface ConstraintCheckRequest {
  order_ids: string[];
  check_materials?: boolean;
  check_equipment?: boolean;
  check_personnel?: boolean;
}

interface MaterialConstraint {
  material_code: string;
  material_name: string;
  required_quantity: number;
  /** 真实可用库存；null 表示后端没有可信库存数据源（MES 不管库存账） */
  available_quantity: number | null;
  /** 缺口数量；null 与 available_quantity 同步为未知 */
  shortfall: number | null;
  status: 'passed' | 'warning' | 'failed' | 'unknown';
}

interface EquipmentConstraint {
  equipment_id: string;
  equipment_name: string;
  required_capability: string;
  available: boolean;
  next_available_time?: string;
  status: 'passed' | 'warning' | 'failed' | 'unknown';
}

interface PersonnelConstraint {
  team_id: string;
  team_name: string;
  required_skill: string;
  available_members: number;
  required_members: number;
  status: 'passed' | 'warning' | 'failed' | 'unknown';
}

interface ConstraintCheckResult {
  order_id: string;
  /** 后端字段为 `order_no` */
  order_no: string;
  overall_passed: boolean;
  material_constraints: MaterialConstraint[];
  equipment_constraints: EquipmentConstraint[];
  personnel_constraints: PersonnelConstraint[];
  suggested_start_time?: string;
}

interface SimulateRequest {
  scenario_name: string;
  /** priority/desired_delivery 会覆盖库内字段参与本次试算（what-if），优先级取值与
   *  `mes.production_orders.priority` 同域：low / normal / high / urgent */
  orders: Array<{
    order_id: string;
    priority?: string;
    desired_delivery?: string;
  }>;
  strategy?: 'forward' | 'backward' | 'bidirectional' | 'bottleneck_driven';
  start_time?: string;
}

interface SimulateResult {
  scenario_name: string;
  simulated_schedules: ApsScheduleItem[];
  total_makespan_hours: number;
  on_time_rate: number;
  resource_utilization: Record<string, number>;
  scheduled_orders: number;
  unscheduled_orders: number;
  tardy_count: number;
  /** 引擎告警：超出计划展望未排、无可用工位等 */
  warnings: string[];
}

interface BottleneckResource {
  resource_id: string;
  resource_name: string;
  resource_type: string;
  utilization_rate: number;
  queue_length: number;
  impact_score: number;
}

interface ImprovementSuggestion {
  category: string;
  title: string;
  description: string;
  estimated_impact: string;
  priority: number;
}

interface OptimizationReport {
  generated_at: string;
  total_orders: number;
  scheduled_orders: number;
  unscheduled_orders: number;
  average_lead_time_hours: number;
  on_time_rate: number;
  bottleneck_resources: BottleneckResource[];
  improvement_suggestions: ImprovementSuggestion[];
}

interface BottleneckAnalysis {
  analysis_date: string;
  time_period: string;
  bottleneck_resources: BottleneckResource[];
  throughput_analysis: {
    total_orders: number;
    completed_orders: number;
    in_progress_orders: number;
    pending_orders: number;
    average_cycle_time_hours: number;
  };
  capacity_vs_demand: {
    total_capacity_hours: number;
    total_demand_hours: number;
    capacity_utilization: number;
    capacity_gap_hours: number;
  };
}

export const apsOptimizationApi = {
  async schedule(data: ApsScheduleRequest): Promise<ApiResponse<ApsScheduleResult>> {
    return apiClient.mes.post('/aps/schedule', data);
  },

  async simulate(data: SimulateRequest): Promise<ApiResponse<SimulateResult>> {
    return apiClient.mes.post('/aps/schedule/simulate', data);
  },

  async checkConstraints(
    data: ConstraintCheckRequest
  ): Promise<ApiResponse<ConstraintCheckResult[]>> {
    return apiClient.mes.post('/aps/schedule/check-constraints', data);
  },

  async getOptimizationReport(): Promise<ApiResponse<OptimizationReport>> {
    return apiClient.mes.get('/aps/schedule/optimization-report');
  },

  async getBottleneckAnalysis(period?: string): Promise<ApiResponse<BottleneckAnalysis>> {
    const query = period ? `?period=${period}` : '';
    return apiClient.mes.get(`/aps/schedule/bottleneck-analysis${query}`);
  },

  async checkOrderFeasibility(orderId: string): Promise<ApiResponse<ConstraintCheckResult>> {
    return apiClient.mes.get(`/aps/orders/${orderId}/feasibility`);
  },
};
