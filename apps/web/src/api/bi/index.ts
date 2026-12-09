import apiClient from '../client';

export * from './types';

export { generateGaugeChart } from './visualization';
export type { GenerateGaugeChartInput, GaugeChartResult } from './visualization';

export { annotationApi } from './annotation';
export type {
  ChartAnnotation,
  ChartAnnotationType,
  CreateChartAnnotationInput,
} from './annotation';

export { chartLinkApi } from './chartLink';
export type { ChartLinkRule, ChartLinkPayload } from './chartLink';

export { widgetDrilldownApi } from './widgetDrilldown';
export type { WidgetDrilldownConfig, WidgetDrilldownLevel } from './widgetDrilldown';

export { drilldownApi } from './drilldown';
export type { DrilldownPath, DrilldownResult, DrilldownQueryRequest } from './drilldown';

export {
  fetchDashboards,
  fetchDashboard,
  createDashboard,
  updateDashboard,
  deleteDashboard,
  cloneDashboard,
  fetchPublicDashboards,
  fetchUserDashboards,
  fetchDashboardTemplates,
  fetchDashboardTemplate,
  createDashboardTemplate,
  updateDashboardTemplate,
  deleteDashboardTemplate,
  createDashboardFromTemplate,
  refreshDashboard,
  shareDashboard,
  listDashboardShares,
  deleteShareLink,
  importDashboard,
} from './dashboard';

export type { ShareDashboardInput, DashboardShareLink, ImportDashboardInput } from './dashboard';

export {
  fetchWidgets,
  fetchWidgetsByDashboard,
  fetchWidget,
  createWidget,
  updateWidget,
  deleteWidget,
  fetchWidgetData,
  fetchWidgetRealtimeData,
} from './widget';

export type { WidgetRealtimeData } from './widget';

export {
  listDatasets,
  getDataset,
  createDataset,
  updateDataset,
  deleteDataset,
  queryDataset,
  testSqlQuery,
  publishDataset,
  refreshDataset,
  datasetCrudApi,
} from './dataset';

export {
  listRowLevelPermissions,
  createRowLevelPermission,
  updateRowLevelPermission,
  deleteRowLevelPermission,
  testRowLevelPermission,
  listDataPermissions,
  checkPermission,
} from './permission';

export {
  fetchSummaryDashboard,
  fetchDevelopmentAnalytics,
  fetchQualityAnalytics,
  fetchProductionAnalytics,
  fetchLaboratoryAnalytics,
  fetchAnalyticsOverview,
  fetchModuleData,
  fetchRsSummary,
  fetchRsProjectTimeline,
  fetchRsExperimentSuccessRate,
  fetchLimsSummary,
  fetchLimsSampleTimeline,
  fetchQmsSummary,
  fetchQmsQualityTrend,
  fetchEhsSummary,
  fetchEhsIncidentTrend,
  fetchSrmSummary,
  fetchSrmOrderTimeline,
  fetchPdmSummary,
  fetchPdmProductionTrend,
} from './analytics';

export {
  listDataSources,
  getDataSource,
  createDataSource,
  updateDataSource,
  deleteDataSource,
  testDataSource,
  refreshDataSource,
  dataSourceCrudApi,
} from './dataSource';

export {
  listComparisons,
  getComparison,
  createComparison,
  updateComparison,
  deleteComparison,
  runComparison,
  getComparisonResult,
} from './comparison';

// report 子域（原 api/report，2026-11-30 并入）；只导出运行入口，类型以 './types' 为准，避免重名歧义
export {
  reportApi,
  fetchReports,
  createReport,
  updateReport,
  deleteReport,
  exportReport,
} from './report';

export default apiClient.bi;
