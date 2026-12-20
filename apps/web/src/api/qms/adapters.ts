import { parseEightDSection } from '@/lib/eightDSections';
import type {
  QualityStandardBackend,
  QualityStandard,
  CreateQualityStandardRequest,
  CreateQualityStandardRequestBackend,
  QualityInspectionBackend,
  QualityCheck,
  CreateQualityCheckRequest,
  CreateQualityInspectionRequestBackend,
  QualityIssueBackend,
  QualityIssue,
  CreateQualityIssueRequest,
  CreateQualityIssueRequestBackend,
  CorrectiveActionBackend,
  QualityImprovement,
  CreateQualityImprovementRequest,
  CreateCorrectiveActionRequestBackend,
  SpcChartBackend,
  SpcChart,
  CreateSpcChartRequest,
  CreateSpcChartRequestBackend,
  SpcDataPointBackend,
  SpcDataPoint,
  SpcDataPointInput,
  CreateSpcDataPointRequestBackend,
  ControlLimitsResultBackend,
  ControlLimitsResult,
  QualityCostBackend,
  QualityCost,
  CreateQualityCostRequest,
  CreateQualityCostRequestBackend,
  CostStatisticsBackend,
  CostStatistics,
  CostTrendItemBackend,
  CostTrendItem,
  EightDReportBackend,
  EightDReport,
  CreateEightDReportRequest,
  CreateEightDReportRequestBackend,
  EightDAuditLogBackend,
  EightDAuditLog,
  FmeaAnalysisBackend,
  FmeaAnalysis,
  CreateFmeaAnalysisRequest,
  CreateFmeaAnalysisRequestBackend,
  FmeaItemBackend,
  FmeaItem,
  CreateFmeaItemRequestBackend,
  FmeaStatisticsBackend,
  FmeaStatistics,
  QualityOverviewBackend,
  QualityOverview,
  SyncRecordBackend,
  SyncRecord,
  ActionItemBackend,
  ActionItem,
} from './types';

// Quality Standard adapters
export const adaptStandardToFrontend = (backend: QualityStandardBackend): QualityStandard => ({
  id: backend.id,
  name: backend.name,
  code: backend.code,
  category: backend.category || '',
  version: backend.version || '',
  description: backend.description || '',
  content: backend.description || '',
  status: backend.status,
  effective_date: backend.created_at,
  created_at: backend.created_at,
  updated_at: backend.updated_at,
});

export const adaptStandardToBackend = (
  frontend: CreateQualityStandardRequest
): CreateQualityStandardRequestBackend => ({
  code: frontend.code,
  name: frontend.name,
  description: frontend.description,
  category: frontend.category,
  version: frontend.version,
});

// Quality Inspection adapters
export const adaptInspectionToFrontend = (backend: QualityInspectionBackend): QualityCheck => ({
  id: backend.id,
  inspection_no: backend.inspection_no,
  inspection_type: backend.inspection_type,
  product_name: backend.product_name,
  standard_id: backend.standard_id,
  quantity: backend.quantity,
  qualified_quantity: backend.qualified_quantity,
  unqualified_quantity: backend.unqualified_quantity,
  qualification_rate: backend.qualification_rate,
  status: backend.status,
  inspector: backend.inspector,
  assignee: backend.assignee,
  inspected_at: backend.inspected_at,
  result: backend.result,
  memo: backend.memo,
  created_by: backend.created_by,
  created_at: backend.created_at,
  updated_at: backend.updated_at,
});

export const adaptInspectionToBackend = (
  frontend: CreateQualityCheckRequest
): CreateQualityInspectionRequestBackend => ({
  inspection_type: frontend.inspection_type,
  product_name: frontend.product_name,
  standard_id: frontend.standard_id,
  quantity: frontend.quantity,
  created_by: frontend.created_by,
});

// Quality Issue adapters
export const adaptIssueToFrontend = (backend: QualityIssueBackend): QualityIssue => ({
  id: backend.id,
  issue_no: backend.issue_no || '',
  title: backend.title,
  description: backend.description,
  severity: backend.severity,
  category: backend.source || '',
  status: backend.status,
  assignee: backend.assigned_to || '',
  due_date: backend.due_date,
  created_at: backend.created_at,
  updated_at: backend.updated_at,
});

export const adaptIssueToBackend = (
  frontend: CreateQualityIssueRequest
): CreateQualityIssueRequestBackend => ({
  title: frontend.title,
  description: frontend.description,
  severity: frontend.severity,
  source: frontend.category,
  assigned_to: frontend.assignee,
});

// Quality Improvement / Corrective Action adapters
export const adaptActionToFrontend = (backend: CorrectiveActionBackend): QualityImprovement => ({
  id: backend.id,
  improvement_no: backend.title.substring(0, 20) + (backend.title.length > 20 ? '...' : ''),
  title: backend.title,
  description: backend.description || '',
  category: '',
  status: backend.status,
  proposer: backend.verified_by || '',
  assignee: backend.assigned_to,
  improvement_effect: backend.verification_result,
  issue_id: backend.issue_id,
  created_at: backend.created_at,
  updated_at: backend.updated_at,
});

export const adaptActionToBackend = (
  frontend: CreateQualityImprovementRequest
): CreateCorrectiveActionRequestBackend => ({
  issue_id: '00000000-0000-0000-0000-000000000000',
  title: frontend.title,
  description: frontend.description,
  assigned_to: frontend.assignee,
});

// SPC adapters
export const adaptSpcChartToFrontend = (backend: SpcChartBackend): SpcChart => ({
  id: backend.id,
  chartNo: backend.chart_no,
  chartName: backend.chart_name || '',
  chartType: backend.chart_type,
  productId: backend.product_id,
  productName: backend.product_name,
  processName: backend.process_name,
  characteristic: backend.parameter_name,
  unit: backend.unit,
  usl: backend.usl,
  lsl: backend.lsl,
  target: backend.target,
  ucl: backend.ucl,
  lcl: backend.lcl,
  cl: backend.cl,
  sampleSize: backend.sample_size ?? 1,
  samplingFrequency: backend.sampling_frequency,
  status: backend.status || 'active',
  description: backend.description,
  createdBy: backend.created_by,
  createdAt: backend.created_at,
  updatedAt: backend.updated_at || '',
});

export const adaptSpcChartToBackend = (
  frontend: CreateSpcChartRequest
): CreateSpcChartRequestBackend => ({
  chart_type: frontend.chartType,
  product_id: frontend.productId,
  product_name: frontend.productName,
  parameter_name: frontend.characteristic,
  chart_name: frontend.chartName,
  process_name: frontend.processName,
  unit: frontend.unit,
  usl: frontend.usl,
  lsl: frontend.lsl,
  target: frontend.target,
  sample_size: frontend.sampleSize,
  sampling_frequency: frontend.samplingFrequency,
  description: frontend.description,
  ucl: frontend.ucl,
  cl: frontend.cl,
  lcl: frontend.lcl,
  status: frontend.status,
});

export const adaptSpcDataPointToFrontend = (backend: SpcDataPointBackend): SpcDataPoint => ({
  id: backend.id,
  chartId: backend.chart_id,
  sampleNo: String(backend.sample_no),
  sampleTime: backend.measured_at || '',
  values: [backend.value],
  mean: backend.mean,
  range: backend.range,
  isOutOfControl: backend.is_out_of_control || false,
  operator: backend.operator,
  remark: backend.remark,
  createdAt: backend.created_at,
});

export const adaptSpcDataPointToBackend = (
  chartId: string,
  input: SpcDataPointInput
): CreateSpcDataPointRequestBackend => {
  // 向导数据点子表 values 可能为 number[]、单值字符串、或以逗号分隔的字符串，统一归一化为数值数组
  const rawValues = Array.isArray(input.values) ? input.values : [input.values];
  const vals = (rawValues as unknown[])
    .flatMap((v) => (typeof v === 'string' ? v.split(/[,，\s]+/) : [v]))
    .filter((v) => v !== undefined && v !== null && v !== '' && !Number.isNaN(Number(v)))
    .map(Number);
  const first = vals.length > 0 ? vals[0] : 0;
  return {
    chart_id: chartId,
    sample_no: Number(input.sampleNo) || 0,
    value: first,
    subgroup_size: vals.length > 0 ? vals.length : undefined,
    sample_time: input.sampleTime,
    mean: input.mean,
    range: input.range,
    operator: input.operator,
    remark: input.remark,
  };
};

export const adaptControlLimitsToFrontend = (
  backend: ControlLimitsResultBackend
): ControlLimitsResult => ({
  ucl: backend.ucl,
  lcl: backend.lcl,
  cl: backend.cl,
  usl: backend.usl,
  lsl: backend.lsl,
  cp: backend.cp,
  cpk: backend.cpk,
  pp: backend.pp,
  ppk: backend.ppk,
  mean: backend.mean,
  stdDev: backend.std_dev,
  dataPointsCount: backend.data_points_count,
});

// Quality Cost adapters
export const adaptQualityCostToFrontend = (backend: QualityCostBackend): QualityCost => ({
  id: backend.id,
  costNo: backend.cost_no,
  costType: backend.cost_type ?? '',
  costCategory: backend.cost_category,
  amount: Number(backend.amount ?? 0),
  occurrenceDate: backend.incurred_date ?? '',
  department: backend.department ?? '',
  relatedOrderNo: backend.related_issue_id ?? '',
  description: backend.description ?? '',
  createdBy: backend.created_by ?? '',
  createdAt: backend.created_at ?? '',
  updatedAt: backend.updated_at ?? '',
});

/**
 * QMS 的 CrudPage 提交前已经跑过 `toApiPayload`（camelCase → snake_case），
 * 而这一层的 adapt*ToBackend 读的是 camelCase。若直接二次映射，所有字段都会变
 * undefined（表现为新建 422、只有 amount/department 这类同名键能过）。
 * 这里把 snake_case 键补一份 camelCase 别名，让两套适配器都能读到值。
 */
export function normalizeAdapterInput<T>(data: T): T {
  if (data === null || typeof data !== 'object') return data;
  const src = data as Record<string, unknown>;
  const out: Record<string, unknown> = { ...src };
  for (const [key, value] of Object.entries(src)) {
    if (!key.includes('_')) continue;
    const camel = key.replace(/_([a-z])/g, (_m, c: string) => c.toUpperCase());
    if (out[camel] === undefined) out[camel] = value;
  }
  return out as T;
}

export const adaptQualityCostToBackend = (
  frontend: CreateQualityCostRequest | Record<string, unknown>
): CreateQualityCostRequestBackend => {
  // CrudPage 在调 API 前已跑过 toApiPayload（camelCase → snake_case），
  // 这里必须两种口味都认，否则二次映射会把字段全丢成 undefined（422）。
  const src = frontend as unknown as Record<string, unknown>;
  const pick = (...keys: string[]): unknown => {
    for (const key of keys) {
      const value = src[key];
      if (value !== undefined && value !== null && value !== '') return value;
    }
    return undefined;
  };
  return {
    cost_category: String(pick('cost_category', 'costCategory') ?? ''),
    cost_type: pick('cost_type', 'costType') as string | undefined,
    amount: Number(pick('amount') ?? 0),
    department: pick('department') as string | undefined,
    description: pick('description') as string | undefined,
    related_issue_id: pick('related_issue_id', 'related_order_no', 'relatedOrderNo') as
      string | undefined,
    incurred_date: pick('incurred_date', 'occurrence_date', 'occurrenceDate') as string | undefined,
  };
};

export const adaptCostStatisticsToFrontend = (backend: CostStatisticsBackend): CostStatistics => ({
  totalCost: backend.total_cost,
  preventionCost: backend.prevention_cost,
  appraisalCost: backend.appraisal_cost,
  internalFailureCost: backend.internal_failure_cost,
  externalFailureCost: backend.external_failure_cost,
  costByCategory: backend.cost_by_category,
  costByDepartment: backend.cost_by_department,
  periodStart: backend.period_start,
  periodEnd: backend.period_end,
});

export const adaptCostTrendItemToFrontend = (backend: CostTrendItemBackend): CostTrendItem => ({
  date: backend.date,
  totalCost: backend.total_cost,
  preventionCost: backend.prevention_cost,
  appraisalCost: backend.appraisal_cost,
  internalFailureCost: backend.internal_failure_cost,
  externalFailureCost: backend.external_failure_cost,
});

// 8D Report adapters
export const adaptEightDReportToFrontend = (backend: EightDReportBackend): EightDReport => ({
  ...(() => {
    const d1 = parseEightDSection(backend.d1_team);
    const d3 = parseEightDSection(backend.d3_containment_action);
    const d4 = parseEightDSection(backend.d4_root_cause);
    const d5 = parseEightDSection(backend.d5_permanent_action);
    const d6 = parseEightDSection(backend.d6_verification_result);
    const d7 = parseEightDSection(backend.d7_preventive_action);
    const d8 = parseEightDSection(backend.d8_congratulations);
    return {
      teamMembers: (d1.rows.length > 0 ? d1.rows : undefined) as EightDReport['teamMembers'],
      team_leader: d1.note ?? backend.d1_leader ?? backend.team_leader,
      teamLeader: d1.note ?? backend.d1_leader ?? backend.team_leader,
      d3_effectiveness_check: d3.note ?? '',
      d5_validation_standard: d5.note ?? '',
      d6_verification_result: (d6.note ?? '') as string,
      d6_data_comparison: String(d6.extra.data_comparison ?? ''),
      d6_is_effective: Boolean(d6.extra.is_effective ?? false),
      d7_preventive_action: d7.note ?? '',
      d7_updated_documents: String(d7.extra.docs ?? ''),
      d7_target_date: String(d7.extra.target_date ?? ''),
      d8_approver: String(d8.extra.approver ?? ''),
      d8_sign_off_date: String(d8.extra.sign_off_date ?? ''),
      d8_closure_summary: String(d8.extra.summary ?? d8.note ?? ''),
      d1Team: backend.d1_team,
      d3ContainmentAction: backend.d3_containment_action,
      d4RootCause: backend.d4_root_cause,
      // 根原因树是独立字段（TreeBuilder），需单独回填，否则编辑时 D4 校验不通过
      root_cause_tree: (d4.extra.tree ?? []) as unknown[],
      d5PermanentAction: backend.d5_permanent_action,
      // 注意：不能用 camelCase 原名——toApiPayload 会把它转成 d6_verification_result，
      // 把上面解析出的 note 覆盖成整段 JSON（编辑保存一次就把内容写坏）。
      d6_verification_result_raw: backend.d6_verification_result,
      d7_preventive_action_raw: backend.d7_preventive_action,
      d8Congratulations: backend.d8_congratulations,
    };
  })(),
  id: backend.id,
  reportNo: backend.report_no,
  report_no: backend.report_no,
  title: backend.title,
  problemDescription: backend.d2_problem_description ?? backend.problem_description ?? '',
  // 列表/编辑回填用 snake_case 键（schema 字段名）
  problem_description: backend.d2_problem_description ?? backend.problem_description ?? '',
  severity: backend.severity,
  source: backend.source,
  relatedIssueId: backend.related_issue_id,
  productId: backend.product_id,
  productName: backend.product_name,
  customer: backend.customer,
  status: backend.status,
  currentStage: backend.current_stage,
  due_date: backend.due_date,
  created_at: backend.created_at,
  problem_date: backend.problem_date ?? '',
  impact_scope: backend.impact_scope ?? '',
  d1TeamEstablished: backend.d1_team_established || false,
  d2ProblemDescribed: backend.d2_problem_described || false,
  d3ContainmentImplemented: backend.d3_containment_implemented || false,
  d4RootCauseIdentified: backend.d4_root_cause_identified || false,
  d5PermanentActionSelected: backend.d5_permanent_action_selected || false,
  d6ActionVerified: backend.d6_action_verified || false,
  d7PreventiveImplemented: backend.d7_preventive_implemented || false,
  d8TeamRecognized: backend.d8_team_recognized || false,
  d1Content: backend.d1_team ?? backend.d1_content,
  d2Content: backend.d2_problem_description ?? backend.d2_content,
  d3Content: backend.d3_containment_action ?? backend.d3_content,
  d4Content: backend.d4_root_cause ?? backend.d4_content,
  d5Content: backend.d5_permanent_action ?? backend.d5_content,
  d6Content: backend.d6_verification_result ?? backend.d6_content,
  d7Content: backend.d7_preventive_action ?? backend.d7_content,
  d8Content: backend.d8_congratulations ?? backend.d8_content,
  dueDate: backend.due_date,
  closedAt: backend.d8_closed_at ?? backend.closed_at,
  createdBy: backend.created_by,
  createdAt: backend.created_at,
  updatedAt: backend.updated_at,
});

export const adaptEightDReportToBackend = (
  frontend: CreateEightDReportRequest
): CreateEightDReportRequestBackend => ({
  report_no: frontend.reportNo,
  title: frontend.title,
  problem_description: frontend.problemDescription,
  d2_problem_description: frontend.problemDescription,
  severity: frontend.severity,
  priority: frontend.priority,
  source: frontend.source,
  related_issue_id: frontend.relatedIssueId,
  product_id: frontend.productId,
  product_name: frontend.productName,
  customer: frontend.customer,
  team_leader: frontend.teamLeader,
  team_members: frontend.teamMembers,
  assignee: frontend.assignee,
  due_date: frontend.dueDate,
});

export const adaptEightDAuditLogToFrontend = (backend: EightDAuditLogBackend): EightDAuditLog => ({
  id: backend.id,
  reportId: backend.report_id,
  action: backend.action,
  stage: backend.stage,
  operator: backend.operator,
  remark: backend.remark,
  createdAt: backend.created_at,
});

// FMEA adapters
export const adaptFmeaAnalysisToFrontend = (backend: FmeaAnalysisBackend): FmeaAnalysis => ({
  id: backend.id,
  fmeaNo: backend.fmea_no,
  fmeaName: backend.fmea_name,
  fmeaType: backend.fmea_type,
  productId: backend.product_id,
  productName: backend.product_name,
  processId: backend.process_id,
  processName: backend.process_name,
  version: backend.version,
  status: backend.status,
  scope: backend.scope,
  teamLeader: backend.team_leader,
  teamMembers: backend.team_members,
  description: backend.description,
  createdBy: backend.created_by,
  createdAt: backend.created_at,
  updatedAt: backend.updated_at,
});

export const adaptFmeaAnalysisToBackend = (
  frontend: CreateFmeaAnalysisRequest
): CreateFmeaAnalysisRequestBackend => ({
  // 后端 qms CreateFmeaRequest 只认 title（fmea_no 由后端生成），
  // 前端表单主字段叫 fmeaName —— 不映射就会出现 missing field `title` 422
  title: frontend.fmeaName,
  fmea_no: frontend.fmeaNo,
  fmea_name: frontend.fmeaName,
  fmea_type: frontend.fmeaType,
  product_id: frontend.productId,
  product_name: frontend.productName,
  process_id: frontend.processId,
  process_name: frontend.processName,
  version: frontend.version,
  status: frontend.status,
  scope: frontend.scope,
  team_leader: frontend.teamLeader,
  team_members: frontend.teamMembers,
  description: frontend.description,
});

export const adaptFmeaItemToFrontend = (backend: FmeaItemBackend): FmeaItem => ({
  id: backend.id,
  fmeaId: backend.fmea_id,
  itemNo: backend.item_no,
  functionDescription: backend.function_description,
  failureMode: backend.failure_mode,
  failureEffect: backend.failure_effect,
  severity: backend.severity,
  failureCause: backend.failure_cause,
  occurrence: backend.occurrence,
  currentControls: backend.current_controls,
  detection: backend.detection,
  rpn: backend.rpn,
  recommendedActions: backend.recommended_actions,
  responsibility: backend.responsibility,
  targetDate: backend.target_date,
  actionsTaken: backend.actions_taken,
  severityRevised: backend.severity_revised,
  occurrenceRevised: backend.occurrence_revised,
  detectionRevised: backend.detection_revised,
  rpnRevised: backend.rpn_revised,
  status: backend.status,
  createdAt: backend.created_at,
  updatedAt: backend.updated_at,
});

export const adaptFmeaItemToBackend = (
  frontend: Omit<FmeaItem, 'id' | 'rpn' | 'rpnRevised' | 'createdAt' | 'updatedAt'>
): CreateFmeaItemRequestBackend => ({
  fmea_id: frontend.fmeaId,
  // 后端 CreateFmeaItemRequest.component 必填（NOT NULL 语义的零件/工序），
  // 前端原来没有该字段 → 422 missing field `component`
  component: frontend.component || frontend.functionDescription || frontend.itemNo || '通用',
  item_no: frontend.itemNo,
  function_description: frontend.functionDescription,
  failure_mode: frontend.failureMode,
  failure_effect: frontend.failureEffect,
  severity: Number(frontend.severity ?? 0),
  failure_cause: frontend.failureCause,
  occurrence: Number(frontend.occurrence ?? 0),
  current_controls: frontend.currentControls,
  detection: Number(frontend.detection ?? 0),
  recommended_actions: frontend.recommendedActions,
  responsibility: frontend.responsibility,
  target_date: frontend.targetDate,
  status: frontend.status,
});

export const adaptFmeaStatisticsToFrontend = (backend: FmeaStatisticsBackend): FmeaStatistics => ({
  totalItems: backend.totalitems,
  highRiskCount: backend.high_risk_count,
  mediumRiskCount: backend.medium_risk_count,
  lowRiskCount: backend.low_risk_count,
  averageRpn: backend.average_rpn,
  maxRpn: backend.max_rpn,
  bySeverity: backend.bySeverity,
  byOccurrence: backend.by_occurrence,
  byDetection: backend.by_detection,
});

// Quality Dashboard adapters
export const adaptQualityOverviewToFrontend = (
  backend: QualityOverviewBackend
): QualityOverview => ({
  totalStandards: backend.total_standards,
  totalInspections: backend.total_inspections,
  totalIssues: backend.total_issues,
  totalActions: backend.total_actions,
  passRate: backend.pass_rate,
  defectRate: backend.defect_rate,
  onTimeDeliveryRate: backend.on_time_delivery_rate,
  customerComplaintCount: backend.customer_complaint_count,
  qualityCostTotal: backend.quality_cost_total,
  qualityCostRatio: backend.quality_cost_ratio,
  spcChartCount: backend.spc_chart_count,
  fmeaCount: backend.fmea_count,
  eightdCount: backend.eightd_count,
  auditPlanCount: backend.audit_plan_count,
  trendData:
    backend.trend_data?.map((item) => ({
      date: item.date,
      passRate: item.pass_rate,
      defectCount: item.defect_count,
      issueCount: item.issue_count,
    })) || [],
  topIssues:
    backend.top_issues?.map((item) => ({
      category: item.category,
      count: item.count,
      percentage: item.percentage,
    })) || [],
  departmentPerformance:
    backend.department_performance?.map((item) => ({
      department: item.department,
      passRate: item.pass_rate,
      issueCount: item.issue_count,
    })) || [],
});

// Data Sync adapters
export const adaptSyncRecordToFrontend = (backend: SyncRecordBackend): SyncRecord => ({
  id: backend.id,
  syncType: backend.sync_type,
  sourceSystem: backend.source_system,
  targetSystem: backend.target_system,
  recordId: backend.record_id,
  recordType: backend.record_type,
  status: backend.status,
  errorMessage: backend.error_message,
  retryCount: backend.retry_count,
  syncedBy: backend.synced_by,
  syncedAt: backend.synced_at,
  createdAt: backend.created_at,
  updatedAt: backend.updated_at,
});

// Corrective Action Item adapters
export const adaptActionItemToFrontend = (backend: ActionItemBackend): ActionItem => ({
  id: backend.id,
  actionId: backend.action_id,
  itemNo: backend.item_no,
  description: backend.description,
  assignedTo: backend.assigned_to,
  status: backend.status,
  dueDate: backend.due_date,
  completedAt: backend.completed_at,
  remark: backend.remark,
  createdAt: backend.created_at,
  updatedAt: backend.updated_at,
});

// ============================================================================
// Audit adapters — snake_case Backend → camelCase Frontend
// ============================================================================

// ============================================================================
// APQP adapters — snake_case Backend → camelCase Frontend
// ============================================================================
