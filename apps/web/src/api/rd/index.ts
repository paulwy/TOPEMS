import apiClient from '../client';
import type { ApiResponse } from '../client';

import { projectApi } from './project';
import { experimentApi } from './experiment';
import { rdStatisticsApi } from './statistics';
import { bugApi } from './bug';
import { testApi } from './test';
import { buildApi } from './build';
import { deployApi } from './deploy';
import { rdAiAnalysisApi } from './aiAnalysis';

export * from './types';

export { projectApi } from './project';
export { experimentApi } from './experiment';
export { formulaApi } from './formula';
export { patentApi } from './patent';
export { researchCostApi } from './researchCost';
export { materialTestApi } from './materialTest';
export { changeRequestApi } from './changeRequest';
export { materialApi } from './material';
export { auditRdApi } from './audit';
export { bugApi } from './bug';
export { buildApi } from './build';
export { deployApi } from './deploy';
export { rdSettingsApi } from './settings';
export { rdAiAnalysisApi } from './aiAnalysis';
export type { RdAiAnalysis, RdAiAnalysisPage, CreateRdAiAnalysisInput } from './aiAnalysis';

export const rdApi = {
  listProjects: projectApi.listProjects,
  getProject: projectApi.getProject,
  createProject: projectApi.createProject,
  updateProject: projectApi.updateProject,
  deleteProject: projectApi.deleteProject,
  batchCreateProjects: projectApi.batchCreateProjects,
  batchDeleteProjects: projectApi.batchDeleteProjects,
  exportProjects: projectApi.exportProjects,
  importProjects: projectApi.importProjects,
  getProjectDashboard: projectApi.getProjectDashboard,
  getProjectGantt: projectApi.getProjectGantt,

  listExperiments: experimentApi.listExperiments,
  getExperiment: experimentApi.getExperiment,
  createExperiment: experimentApi.createExperiment,
  updateExperiment: experimentApi.updateExperiment,
  deleteExperiment: experimentApi.deleteExperiment,
  listExperimentsByProject: experimentApi.listExperimentsByProject,
  listLabExperiments: experimentApi.listLabExperiments,
  listPilotExperiments: experimentApi.listPilotExperiments,
  listScaleupExperiments: experimentApi.listScaleupExperiments,
  advancePhase: experimentApi.advancePhase,
  traceBatch: experimentApi.traceBatch,

  getExperimentRecords: experimentApi.getExperimentRecords,
  createExperimentRecord: experimentApi.createExperimentRecord,

  getStatistics: rdStatisticsApi.getStatistics,

  health: async (): Promise<ApiResponse<string>> => {
    return apiClient.rd.get('/health');
  },

  listBugs: bugApi.listBugs,
  getBug: bugApi.getBug,
  createBug: bugApi.createBug,
  updateBug: bugApi.updateBug,
  deleteBug: bugApi.deleteBug,

  listTests: testApi.listTests,
  getTest: testApi.getTest,
  createTest: testApi.createTest,
  updateTest: testApi.updateTest,
  deleteTest: testApi.deleteTest,

  listBuilds: buildApi.listBuilds,
  getBuild: buildApi.getBuild,
  createBuild: buildApi.createBuild,

  listDeploys: deployApi.listDeploys,
  getDeploy: deployApi.getDeploy,
  createDeploy: deployApi.createDeploy,

  listAiAnalyses: rdAiAnalysisApi.list,
  createAiAnalysis: rdAiAnalysisApi.create,
};

export default rdApi;
