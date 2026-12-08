import { projectApi, phaseApi, milestoneApi, approvalApi } from './project';
import { taskApi } from './task';
import { memberApi } from './team';
import { resourceApi, expenseApi } from './resource';
import { benefitApi } from './benefit';
import {
  contractApi,
  contractMilestoneApi,
  contractPaymentApi,
  projectContractApi,
  contractTemplateApi,
} from './contract';
import { budgetApi, budgetItemApi } from './budget';
import { riskApi, riskEventApi } from './risk';
import { documentApi, documentVersionApi, documentFolderApi } from './document';
import { reportApi, reportTemplateApi } from './report';
import { notificationApi, notificationSettingApi, notificationTypeApi } from './notification';
import { dashboardApi } from './dashboard';
import { pmStatisticsApi } from './statistics';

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
  projectContractApi,
  contractTemplateApi,
} from './contract';
export { budgetApi, budgetItemApi } from './budget';
export { riskApi } from './risk';
export { documentApi, documentVersionApi, documentFolderApi } from './document';
export { reportApi } from './report';
export { notificationApi } from './notification';
export { dashboardApi } from './dashboard';
export { pmStatisticsApi } from './statistics';

export const pmApi = {
  projects: projectApi,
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
    projectContracts: projectContractApi,
  },
  contractTemplates: contractTemplateApi,
  budgets: {
    ...budgetApi,
    items: budgetItemApi,
  },
  risks: {
    ...riskApi,
    events: riskEventApi,
  },
  quality: {},
  acceptance: {},
  settlement: {},
  document: {
    ...documentApi,
    versions: documentVersionApi,
    folders: documentFolderApi,
  },
  report: {
    ...reportApi,
    templates: reportTemplateApi,
  },
  notification: {
    ...notificationApi,
    settings: notificationSettingApi,
    types: notificationTypeApi,
  },

  getStatistics: dashboardApi.getStatistics,

  statistics: pmStatisticsApi,
};

export default pmApi;
