import apiClient from '../client';
import type { ApiResponse } from '../client';

import { standardApi } from './standard';
import { inspectionApi } from './inspection';
import { issueApi } from './issue';
import { improvementApi } from './improvement';
import { spcApi } from './spc';
import { qualityCostApi } from './qualityCost';
import { eightDApi } from './eightD';
import { fmeaApi } from './fmea';
import { qualityDashboardApi } from './dashboard';
import { syncApi } from './sync';
import { correctiveActionApi } from './correctiveAction';
import { auditApi } from './audit';
import { apqpApi } from './apqp';
import { qualityTaskApi } from './qualityTasks';
import { alertApi } from './alert';

export * from './types';
export * from './adapters';

export { useQmsMock } from './mockData';
export type { QmsMockShape } from './mockData';

export { inspectionApi } from './inspection';
export { improvementApi } from './improvement';
export { spcApi } from './spc';
export { qualityCostApi } from './qualityCost';
export { eightDApi } from './eightD';
export { fmeaApi } from './fmea';
export { qualityDashboardApi } from './dashboard';
export { syncApi } from './sync';
export { correctiveActionApi } from './correctiveAction';
export { auditApi } from './audit';
export { apqpApi } from './apqp';

export const qmsApi = {
  standards: standardApi,
  inspections: inspectionApi,
  issues: issueApi,
  improvements: improvementApi,
  spc: spcApi,
  qualityCosts: qualityCostApi,
  eightD: eightDApi,
  fmea: fmeaApi,
  dashboard: qualityDashboardApi,
  sync: syncApi,
  correctiveActions: correctiveActionApi,
  audit: auditApi,
  apqp: apqpApi,
  qualityTasks: qualityTaskApi,
  alerts: alertApi,

  // Quality Standards
  listStandards: standardApi.listStandards,
  getStandard: standardApi.getStandard,
  createStandard: standardApi.createStandard,
  updateStandard: standardApi.updateStandard,
  deleteStandard: standardApi.deleteStandard,
  listRevisions: standardApi.listRevisions,

  // Quality Checks
  listChecks: inspectionApi.listChecks,
  getCheck: inspectionApi.getCheck,
  createCheck: inspectionApi.createCheck,
  updateCheck: inspectionApi.updateCheck,
  deleteCheck: inspectionApi.deleteCheck,
  assignCheck: inspectionApi.assignCheck,
  submitCheckResult: inspectionApi.submitCheckResult,
  auditCheck: inspectionApi.auditCheck,
  reworkCheck: inspectionApi.reworkCheck,
  getCheckResults: inspectionApi.getCheckResults,
  getCheckAudits: inspectionApi.getCheckAudits,

  // Quality Issues
  listIssues: issueApi.listIssues,
  getIssue: issueApi.getIssue,
  createIssue: issueApi.createIssue,
  updateIssue: issueApi.updateIssue,
  deleteIssue: issueApi.deleteIssue,

  // Quality Improvements
  listImprovements: improvementApi.listImprovements,
  getImprovement: improvementApi.getImprovement,
  createImprovement: improvementApi.createImprovement,
  updateImprovement: improvementApi.updateImprovement,
  deleteImprovement: improvementApi.deleteImprovement,

  // SPC
  listSpcCharts: spcApi.listSpcCharts,
  getSpcChart: spcApi.getSpcChart,
  createSpcChart: spcApi.createSpcChart,
  updateSpcChart: spcApi.updateSpcChart,
  deleteSpcChart: spcApi.deleteSpcChart,
  getSpcDataPoints: spcApi.getSpcDataPoints,
  addSpcDataPoint: spcApi.addSpcDataPoint,
  calculateControlLimits: spcApi.calculateControlLimits,

  // Quality Cost
  listQualityCosts: qualityCostApi.listQualityCosts,
  getQualityCost: qualityCostApi.getQualityCost,
  createQualityCost: qualityCostApi.createQualityCost,
  updateQualityCost: qualityCostApi.updateQualityCost,
  deleteQualityCost: qualityCostApi.deleteQualityCost,
  getCostStatistics: qualityCostApi.getCostStatistics,
  getCostTrend: qualityCostApi.getCostTrend,

  // 8D
  listEightDReports: eightDApi.listEightDReports,
  getEightDReport: eightDApi.getEightDReport,
  createEightDReport: eightDApi.createEightDReport,
  updateEightDReport: eightDApi.updateEightDReport,
  deleteEightDReport: eightDApi.deleteEightDReport,
  updateD1Team: eightDApi.updateD1Team,
  submitD3Containment: eightDApi.submitD3Containment,
  submitD4RootCause: eightDApi.submitD4RootCause,
  submitD5PermanentAction: eightDApi.submitD5PermanentAction,
  verifyD6Effectiveness: eightDApi.verifyD6Effectiveness,
  submitD7Preventive: eightDApi.submitD7Preventive,
  closeEightDReport: eightDApi.closeEightDReport,
  getEightDAuditLogs: eightDApi.getEightDAuditLogs,

  // FMEA
  listFmeaAnalyses: fmeaApi.listFmeaAnalyses,
  getFmeaAnalysis: fmeaApi.getFmeaAnalysis,
  createFmeaAnalysis: fmeaApi.createFmeaAnalysis,
  updateFmeaAnalysis: fmeaApi.updateFmeaAnalysis,
  deleteFmeaAnalysis: fmeaApi.deleteFmeaAnalysis,
  getFmeaStatistics: fmeaApi.getFmeaStatistics,
  listFmeaItems: fmeaApi.listFmeaItems,
  getFmeaItem: fmeaApi.getFmeaItem,
  createFmeaItem: fmeaApi.createFmeaItem,
  updateFmeaItem: fmeaApi.updateFmeaItem,
  deleteFmeaItem: fmeaApi.deleteFmeaItem,

  // Quality Dashboard
  getQualityOverview: qualityDashboardApi.getQualityOverview,

  // Data Sync
  listSyncRecords: syncApi.listSyncRecords,
  getSyncRecord: syncApi.getSyncRecord,
  deleteSyncRecord: syncApi.deleteSyncRecord,
  retrySync: syncApi.retrySync,
  syncInspectionToLims: syncApi.syncInspectionToLims,
  syncIssueToEhs: syncApi.syncIssueToEhs,

  // Corrective Actions
  completeAction: correctiveActionApi.completeAction,
  getActionItems: correctiveActionApi.getActionItems,

  // Audit
  startAuditPlan: auditApi.startAuditPlan,
  completeAuditPlan: auditApi.completeAuditPlan,
  createAuditTask: auditApi.createAuditTask,
  createAuditFinding: auditApi.createAuditFinding,
  verifyAuditFinding: auditApi.verifyAuditFinding,

  // Audit Plans
  listAuditPlans: auditApi.listAuditPlans,

  // Audit Tasks
  listAuditTasks: auditApi.listAuditTasks,

  // Audit Findings
  listAuditFindings: auditApi.listAuditFindings,

  // Create Audit Plan
  createAuditPlan: auditApi.createAuditPlan,

  // Complete Audit Task
  completeAuditTask: auditApi.completeAuditTask,

  // APQP Projects
  listApqpProjects: apqpApi.listApqpProjects,
  getApqpProject: apqpApi.getApqpProject,
  createApqpProject: apqpApi.createApqpProject,
  updateApqpProject: apqpApi.updateApqpProject,
  deleteApqpProject: apqpApi.deleteApqpProject,
  transitionApqpStatus: apqpApi.transitionApqpStatus,
  getApqpProgress: apqpApi.getApqpProgress,

  // APQP Phases
  listApqpPhases: apqpApi.listApqpPhases,
  getApqpPhase: apqpApi.getApqpPhase,
  createApqpPhase: apqpApi.createApqpPhase,
  updateApqpPhase: apqpApi.updateApqpPhase,
  deleteApqpPhase: apqpApi.deleteApqpPhase,

  // APQP Tasks
  listApqpTasks: apqpApi.listApqpTasks,
  getApqpTask: apqpApi.getApqpTask,
  createApqpTask: apqpApi.createApqpTask,
  updateApqpTask: apqpApi.updateApqpTask,
  deleteApqpTask: apqpApi.deleteApqpTask,

  // APQP Risks
  listApqpRisks: apqpApi.listApqpRisks,
  getApqpRisk: apqpApi.getApqpRisk,
  createApqpRisk: apqpApi.createApqpRisk,
  updateApqpRisk: apqpApi.updateApqpRisk,
  deleteApqpRisk: apqpApi.deleteApqpRisk,

  // APQP Approvals
  listApqpApprovals: apqpApi.listApqpApprovals,
  createApqpApproval: apqpApi.createApqpApproval,
  processApqpApproval: apqpApi.processApqpApproval,

  health: async (): Promise<ApiResponse<string>> => {
    return apiClient.qms.get<string>('/health');
  },
};

export default qmsApi;
