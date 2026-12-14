/**
 * Ticket · 自动化规则（/automation-rules）
 *
 * 后端 `svc/ticket/src/handlers.rs`：
 * - GET 列表支持 `lang=en` 时优先取 `name_en`（规则名可本地化）；
 * - POST / PUT / DELETE 均需 `ticket:automation:create` / `ticket:automation:update`；
 * - PUT 是 COALESCE 更新（字段都可选）；DELETE 是物理删除（`DELETE FROM ticket.ticket_automation_rules`）。
 */
import { apiClient } from '../client';
import type { ApiResponse } from '../client';

export interface TicketAutomationRule {
  id: string;
  tenant_id: string;
  name: string;
  description?: string | null;
  condition_field: string;
  condition_value: string;
  action_type: string;
  action_value: string;
  priority: number;
  enabled: boolean;
  created_at: string;
  updated_at: string;
}

export interface CreateTicketAutomationRuleInput {
  name: string;
  description?: string;
  condition_field: string;
  condition_value: string;
  action_type: string;
  action_value: string;
  priority?: number;
  enabled?: boolean;
}

export type UpdateTicketAutomationRuleInput = Partial<CreateTicketAutomationRuleInput>;

export const automationRuleApi = {
  list: (lang?: string): Promise<ApiResponse<TicketAutomationRule[]>> =>
    apiClient.ticket.get<TicketAutomationRule[]>('/automation-rules', {
      params: lang ? { lang } : undefined,
    }),

  create: (data: CreateTicketAutomationRuleInput): Promise<ApiResponse<TicketAutomationRule>> =>
    apiClient.ticket.post<TicketAutomationRule>('/automation-rules', data),

  update: (
    id: string,
    data: UpdateTicketAutomationRuleInput
  ): Promise<ApiResponse<TicketAutomationRule>> =>
    apiClient.ticket.put<TicketAutomationRule>(`/automation-rules/${id}`, data),

  remove: (id: string): Promise<ApiResponse<unknown>> =>
    apiClient.ticket.delete<unknown>(`/automation-rules/${id}`),
};

export default automationRuleApi;
