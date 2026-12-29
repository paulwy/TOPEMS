/**
 * RD · 研发费用 API（svc/rd/src/modules/research_cost.rs）
 *
 * 路由：
 *   GET    /research-costs                  列表（search / status / category / project_id + 分页）
 *   POST   /research-costs                  新建
 *   GET    /research-costs/{id}             详情
 *   PUT    /research-costs/{id}             修改
 *   DELETE /research-costs/{id}             删除
 *   GET    /research-costs/project/{pid}    按项目
 *   GET    /research-costs/statistics       按类别汇总
 *
 * 两处后端行为需要前端配合：
 * - `cost_date` 只接受 RFC3339（`DateTime::parse_from_rfc3339`）；传纯 `YYYY-MM-DD`
 *   会解析失败并静默落 NOW()（create）/ 保留原值（update），所以表单按 iso-datetime 提交。
 * - `created_by` 库列是 uuid，必须传用户 UUID，不能传用户名。
 * - `status` 后端 create 里写死 `pending`，只有 update 能改。
 */
import apiClient from '../client';
import type { ApiResponse } from '../client';

export interface ResearchCost {
  id: string;
  project_id: string;
  category: string;
  sub_category: string;
  /** 金额：出参为 Decimal 字符串（numeric(18,4)），入参 number/字符串双收 */
  amount: string | number;
  currency: string;
  description?: string | null;
  cost_date: string;
  payer?: string | null;
  payment_method?: string | null;
  receipt_no?: string | null;
  status: string;
  created_by?: string | null;
  created_at?: string;
  updated_at?: string;
}

export interface CreateResearchCostRequest {
  project_id: string;
  category: string;
  sub_category: string;
  /** 金额：入参 number/字符串双收（后端 Decimal） */
  amount: string | number;
  currency?: string;
  description?: string;
  /** RFC3339，缺省后端取当前时间 */
  cost_date?: string;
  payer?: string;
  payment_method?: string;
  receipt_no?: string;
  /** 用户 UUID（库列是 uuid） */
  created_by: string;
}

export interface UpdateResearchCostRequest {
  category?: string;
  sub_category?: string;
  /** 金额：入参 number/字符串双收（后端 Decimal） */
  amount?: string | number;
  currency?: string;
  description?: string;
  cost_date?: string;
  payer?: string;
  payment_method?: string;
  receipt_no?: string;
  status?: string;
}

export interface ListResearchCostsParams {
  search?: string;
  status?: string;
  category?: string;
  project_id?: string;
  page?: number;
  page_size?: number;
}

interface ResearchCostListPayload {
  costs?: ResearchCost[];
  total?: number;
  page?: number;
  page_size?: number;
}

export const researchCostApi = {
  list: async (
    params?: ListResearchCostsParams
  ): Promise<ApiResponse<{ items: ResearchCost[]; total: number }>> => {
    const searchParams = new URLSearchParams();
    if (params) {
      Object.entries(params).forEach(([key, value]) => {
        if (value !== undefined && value !== null && value !== '') {
          searchParams.append(key, String(value));
        }
      });
    }
    const qs = searchParams.toString();
    const res = await apiClient.rd.get<ResearchCostListPayload>(
      `/research-costs${qs ? `?${qs}` : ''}`
    );
    return {
      ...res,
      data: {
        items: res.data?.costs ?? [],
        total: res.data?.total ?? 0,
      },
    };
  },

  get: async (id: string): Promise<ApiResponse<ResearchCost>> =>
    apiClient.rd.get<ResearchCost>(`/research-costs/${id}`),

  listByProject: async (projectId: string): Promise<ApiResponse<ResearchCost[]>> =>
    apiClient.rd.get<ResearchCost[]>(`/research-costs/project/${projectId}`),

  create: async (data: CreateResearchCostRequest): Promise<ApiResponse<ResearchCost>> =>
    apiClient.rd.post<ResearchCost>('/research-costs', data),

  update: async (id: string, data: UpdateResearchCostRequest): Promise<ApiResponse<ResearchCost>> =>
    apiClient.rd.put<ResearchCost>(`/research-costs/${id}`, data),

  delete: async (id: string): Promise<ApiResponse<unknown>> =>
    apiClient.rd.delete<unknown>(`/research-costs/${id}`),
};

export default researchCostApi;
