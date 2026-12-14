import { projectApi, phaseApi, milestoneApi, approvalApi } from './project';
import { taskApi } from './task';
import { memberApi } from './team';
import { resourceApi, expenseApi } from './resource';
import { benefitApi } from './benefit';
import {
  contractApi,
  contractMilestoneApi,
  contractPaymentApi,
  contractTemplateApi,
} from './contract';
import { budgetApi } from './budget';
import { riskApi } from './risk';
import { documentApi } from './document';
import { reportApi, reportTemplateApi } from './report';
import { notificationApi } from './notification';
import { dashboardApi } from './dashboard';
import { pmStatisticsApi } from './statistics';
import { settlementApi } from './settlement';
import { acceptanceApi } from './acceptance';
import { defectApi, qualityCheckApi } from './quality';

export * from './types';

export { projectApi, approvalApi } from './project';
export { taskApi } from './task';
export { expenseApi } from './resource';
export { benefitApi } from './benefit';
export { pmAnalyticsApi } from './analytics';
export * from './analytics';
export {
  contractApi,
  contractMilestoneApi,
  contractPaymentApi,
  contractTemplateApi,
} from './contract';
export { budgetApi } from './budget';
export { riskApi } from './risk';
export { documentApi } from './document';
export { reportApi, reportTemplateApi } from './report';
export { notificationApi } from './notification';
export { dashboardApi } from './dashboard';
export { pmStatisticsApi } from './statistics';
export { settlementApi } from './settlement';
export { acceptanceApi } from './acceptance';
export { defectApi, qualityCheckApi } from './quality';

export const pmApi = {
  projects: projectApi,
  settlements: settlementApi,
  acceptance: acceptanceApi,
  defects: defectApi,
  qualityChecks: qualityCheckApi,
  tasks: taskApi,
  phases: phaseApi,
  milestones: milestoneApi,
  members: memberApi,
  resources: resourceApi,
  expenses: expenseApi,
  benefits: benefitApi,
  approval: approvalApi,
  contracts: {
    ...contractApi,
    milestones: contractMilestoneApi,
    payments: contractPaymentApi,
  },
  contractTemplates: contractTemplateApi,
  budgets: {
    ...budgetApi,
  },
  risks: {
    ...riskApi,
  },
  document: {
    ...documentApi,
  },
  reportTemplates: {
    ...reportTemplateApi,
  },
  report: {
    ...reportApi,
  },
  notification: {
    ...notificationApi,
  },

  getStatistics: dashboardApi.getStatistics,

  statistics: pmStatisticsApi,
};

export default pmApi;
