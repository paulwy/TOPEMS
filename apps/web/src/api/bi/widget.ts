import apiClient from '../client';
import type { Widget } from './types';

export async function fetchWidgets() {
  return await apiClient.bi.get('/widget');
}

export async function fetchWidgetsByDashboard(dashboardId: string) {
  return await apiClient.bi.get(`/widget/dashboard/${dashboardId}`);
}

export async function fetchWidget(id: string) {
  return await apiClient.bi.get(`/widget/${id}`);
}

export async function createWidget(data: Partial<Widget>) {
  return await apiClient.bi.post('/widget', data);
}

export async function updateWidget(id: string, data: Partial<Widget>) {
  return await apiClient.bi.put(`/widget/${id}`, data);
}

export async function deleteWidget(id: string) {
  return await apiClient.bi.delete(`/widget/${id}`);
}

export async function fetchWidgetData(id: string) {
  return await apiClient.bi.get(`/widget/${id}/data`);
}

/** 后端 get_widget_data_realtime 的返回体：走 ChartService 真实查询，命中进程内缓存时 cached=true。 */
export interface WidgetRealtimeData {
  widget_id: string;
  name?: string;
  widget_type?: string;
  config?: Record<string, unknown>;
  payload: unknown;
  cached: boolean;
  cached_at?: string;
}

/**
 * 组件实时数据：按 query_config 里的 data_source + query 真实生成图表数据。
 * 与 /widget/{id}/data 的区别是这里带缓存命中标记，用于面板上提示「这是缓存结果」。
 */
export async function fetchWidgetRealtimeData(id: string) {
  return await apiClient.bi.get<WidgetRealtimeData>(`/widget/${id}/data/realtime`);
}
