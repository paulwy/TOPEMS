import apiClient from '../client';
import type { ApiResponse } from '../client';
import type {
  AuditPlan,
  AuditPlanListQuery,
  AuditPlanListResult,
  AuditTask,
  AuditFinding,
  AuditTaskCreatePayload,
  AuditFindingCreatePayload,
  AuditPlanCreatePayload,
  AuditPlanUpdatePayload,
} from './types';

export const auditApi = {
  /**
   * 审核计划列表（服务端分页/检索）。
   * 后端 GET /audit-plans 返回 `{ plans, total, page, page_size }`；对历史裸数组做兼容归一。
   */
  listAuditPlans: async (
    params?: AuditPlanListQuery
  ): Promise<ApiResponse<AuditPlanListResult>> => {
    const response = await apiClient.qms.get<
      | AuditPlan[]
      | {
          plans?: AuditPlan[];
          list?: AuditPlan[];
          items?: AuditPlan[];
          total?: number;
          page?: number;
          page_size?: number;
        }
    >('/audit-plans', params ? { params } : undefined);
    const d = response.data as unknown;
    if (Array.isArray(d)) {
      return {
        ...response,
        data: {
          plans: d as AuditPlan[],
          total: d.length,
          page: params?.page ?? 1,
          page_size: params?.page_size ?? d.length,
        },
      };
    }
    const obj = d as {
      plans?: AuditPlan[];
      list?: AuditPlan[];
      items?: AuditPlan[];
      total?: number;
      page?: number;
      page_size?: number;
    };
    const plans = obj?.plans ?? obj?.list ?? obj?.items ?? [];
    return {
      ...response,
      data: {
        plans,
        total: obj?.total ?? plans.length,
        page: obj?.page ?? params?.page ?? 1,
        page_size: obj?.page_size ?? params?.page_size ?? plans.length,
      },
    };
  },

  getAuditPlan: async (id: string): Promise<ApiResponse<AuditPlan>> => {
    return apiClient.qms.get<AuditPlan>(`/audit-plans/${id}`);
  },

  listAuditTasks: async (planId?: string): Promise<ApiResponse<AuditTask[]>> => {
    const url = planId ? `/audit-tasks?plan_id=${planId}` : '/audit-tasks';
    const response = await apiClient.qms.get<
      AuditTask[] | { tasks?: AuditTask[]; list?: AuditTask[]; items?: AuditTask[] }
    >(url);
    const d = response.data as unknown;
    const arr = Array.isArray(d)
      ? (d as AuditTask[])
      : ((d as { tasks?: AuditTask[]; list?: AuditTask[]; items?: AuditTask[] })?.tasks ??
        (d as { list?: AuditTask[] })?.list ??
        (d as { items?: AuditTask[] })?.items ??
        []);
    return { ...response, data: arr };
  },

  listAuditFindings: async (taskId?: string): Promise<ApiResponse<AuditFinding[]>> => {
    const url = taskId ? `/audit-findings?task_id=${taskId}` : '/audit-findings';
    const response = await apiClient.qms.get<
      AuditFinding[] | { findings?: AuditFinding[]; list?: AuditFinding[]; items?: AuditFinding[] }
    >(url);
    const d = response.data as unknown;
    const arr = Array.isArray(d)
      ? (d as AuditFinding[])
      : ((d as { findings?: AuditFinding[]; list?: AuditFinding[]; items?: AuditFinding[] })
          ?.findings ??
        (d as { list?: AuditFinding[] })?.list ??
        (d as { items?: AuditFinding[] })?.items ??
        []);
    return { ...response, data: arr };
  },

  createAuditPlan: async (data: AuditPlanCreatePayload): Promise<ApiResponse<AuditPlan>> => {
    const response = await apiClient.qms.post<AuditPlan>('/audit-plans', data);
    return response;
  },

  /**
   * 编辑计划（仅 draft）：PUT /audit-plans/{id}。后端 COALESCE 语义，未传字段保持原值。
   * 此前「编辑」只把 status 变化映射成 start/complete，标题/类型/范围改了不落库。
   */
  updateAuditPlan: async (
    id: string,
    data: AuditPlanUpdatePayload
  ): Promise<ApiResponse<AuditPlan>> => {
    const response = await apiClient.qms.put<AuditPlan>(`/audit-plans/${id}`, data);
    return response;
  },

  /** 排期：draft → scheduled。后端该 handler 无 body，不改 scheduled_start/end，只做状态迁移 */
  scheduleAuditPlan: async (id: string): Promise<ApiResponse<AuditPlan>> => {
    const response = await apiClient.qms.post<AuditPlan>(`/audit-plans/${id}/schedule`);
    return response;
  },

  startAuditPlan: async (id: string, operator?: string): Promise<ApiResponse<AuditPlan>> => {
    const response = await apiClient.qms.post<AuditPlan>(`/audit-plans/${id}/start`, {
      operator,
    });
    return response;
  },

  completeAuditPlan: async (id: string, operator?: string): Promise<ApiResponse<AuditPlan>> => {
    const response = await apiClient.qms.post<AuditPlan>(`/audit-plans/${id}/complete`, {
      operator,
    });
    return response;
  },

  /**
   * 取消计划：draft/scheduled/in_progress → cancelled（终态不可再变）。
   * 审核计划是审计留痕，不做删除；误建/中止走取消，状态迁移由后端 FSM 判定，
   * 已完成或已取消的计划会返回 409。
   */
  cancelAuditPlan: async (id: string): Promise<ApiResponse<AuditPlan>> => {
    const response = await apiClient.qms.post<AuditPlan>(`/audit-plans/${id}/cancel`);
    return response;
  },

  createAuditTask: async (
    planId: string,
    data: AuditTaskCreatePayload
  ): Promise<ApiResponse<AuditTask>> => {
    // 后端 POST /audit-plans/{plan_id}/tasks（create_audit_task），入参只有 title/description/auditor。
    // 早先这里被降级成 GET /audit-tasks 并塞 query 参数——后端该路由只注册了 GET(list)，
    // query 里的写字段一律被忽略，等于「点了没创建」。
    const response = await apiClient.qms.post<AuditTask>(`/audit-plans/${planId}/tasks`, {
      title: data.title,
      description: data.description,
      auditor: data.auditor,
    });
    return response;
  },

  completeAuditTask: async (taskId: string): Promise<ApiResponse<AuditTask>> => {
    const response = await apiClient.qms.put<AuditTask>(`/audit-tasks/${taskId}/complete`, {
      status: 'completed',
    });
    return response;
  },

  createAuditFinding: async (
    taskId: string,
    data: AuditFindingCreatePayload
  ): Promise<ApiResponse<AuditFinding>> => {
    // 后端 POST /audit-tasks/{task_id}/findings（create_audit_finding），
    // 同事务内把父任务的 finding_count +1。早先同样是 GET 假写，必须换成 POST。
    const response = await apiClient.qms.post<AuditFinding>(`/audit-tasks/${taskId}/findings`, {
      title: data.title,
      description: data.description,
      severity: data.severity,
      category: data.category,
      recommendation: data.recommendation,
      responsible: data.responsible,
      target_date: data.target_date,
    });
    return response;
  },

  verifyAuditFinding: async (
    findingId: string,
    data: { result: string; verifier?: string; remark?: string }
  ): Promise<ApiResponse<AuditFinding>> => {
    const response = await apiClient.qms.post<AuditFinding>(
      `/audit-findings/${findingId}/verify`,
      data
    );
    return response;
  },
};
