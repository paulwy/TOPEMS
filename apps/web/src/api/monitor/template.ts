/**
 * Monitor · 告警通知模板 API 绑定
 *
 * 后端: svc/monitor/src/modules/monitor/alerts.rs
 * 路由（统一前缀 /api/monitor）:
 *   GET    /templates
 *   POST   /templates
 *   GET    /templates/{id}
 *   PUT    /templates/{id}
 *   DELETE /templates/{id}
 *
 * 说明：后端 AlertTemplate.channels 是数组（一个模板可多通道），不是单值 channel；
 * 列表接口直接返回数组（无 {items,total} 包装）；删除返回 { id }。
 */

import apiClient from '../client';
import type { ApiResponse } from '../client';

/** 通知渠道。后端以 string[] 存储，不限定枚举，这里给出常用取值。 */
export type NotificationChannel = 'email' | 'sms' | 'webhook' | 'in_app';

export interface AlertTemplate {
  id: string;
  name: string;
  description?: string | null;
  /** 多选通知渠道，后端校验至少一个 */
  channels: string[];
  subject_template: string;
  body_template: string;
  /** 模板变量名列表，如 ['alert_name','service_name'] */
  variables: string[];
  is_default: boolean;
  /** 以下三项由模板表投影附带返回，创建/更新请求不需要 */
  enabled?: boolean;
  created_at?: string;
  updated_at?: string;
}

/** 创建/更新模板的请求体（后端 create 要求 name 与 channels 非空） */
export type AlertTemplateInput = Omit<
  AlertTemplate,
  'id' | 'enabled' | 'created_at' | 'updated_at'
> & {
  id?: string;
};

export const templateApi = {
  list: (): Promise<ApiResponse<AlertTemplate[]>> => {
    return apiClient.monitor.get('/templates');
  },

  get: (id: string): Promise<ApiResponse<AlertTemplate>> => {
    return apiClient.monitor.get(`/templates/${id}`);
  },

  create: (data: AlertTemplateInput): Promise<ApiResponse<AlertTemplate>> => {
    return apiClient.monitor.post('/templates', data);
  },

  update: (id: string, data: AlertTemplateInput): Promise<ApiResponse<AlertTemplate>> => {
    return apiClient.monitor.put(`/templates/${id}`, data);
  },

  delete: (id: string): Promise<ApiResponse<{ id: string }>> => {
    return apiClient.monitor.delete(`/templates/${id}`);
  },
};

export default templateApi;
