/**
 * BI · 图表注释（/widgets/{widget_id}/annotations、/annotations/{annotation_id}）
 *
 * 后端 2026-12-09 起真实落库（bi.analytics_chart_annotations），此前三个端点是假成功桩。
 * 响应形状是 analytics 服务的 { success, message, data }（不带 code）。
 *
 * 语义：
 * - GET 按 widget_id 列出未删除注释，按 created_at 升序；
 * - POST 的 type 只接受 text / marker / region，position 是前端定义的坐标对象；
 * - DELETE 是软删（写 deleted_at），返回 200；已删除或不存在返回 404「注释不存在或已删除」。
 */
import apiClient from '../client';

export type ChartAnnotationType = 'text' | 'marker' | 'region';

export interface ChartAnnotation {
  id: string;
  widget_id: string;
  annotation_type: string;
  position: Record<string, unknown>;
  content: string;
  color?: string | null;
  created_by: string;
  created_at: string;
}

export interface CreateChartAnnotationInput {
  type: ChartAnnotationType;
  position: Record<string, unknown>;
  content: string;
  color?: string;
}

interface AnalyticsResponse<T> {
  success?: boolean;
  message?: string;
  data?: T;
  error?: string;
  code?: number;
}

export const annotationApi = {
  list: async (
    widgetId: string
  ): Promise<AnalyticsResponse<{ items: ChartAnnotation[]; total: number }>> =>
    (await apiClient.bi.get(`/widgets/${widgetId}/annotations`)) as unknown as AnalyticsResponse<{
      items: ChartAnnotation[];
      total: number;
    }>,

  create: async (
    widgetId: string,
    input: CreateChartAnnotationInput
  ): Promise<AnalyticsResponse<ChartAnnotation>> =>
    (await apiClient.bi.post(
      `/widgets/${widgetId}/annotations`,
      input
    )) as unknown as AnalyticsResponse<ChartAnnotation>,

  remove: async (annotationId: string): Promise<AnalyticsResponse<{ id: string }>> =>
    (await apiClient.bi.delete(`/annotations/${annotationId}`)) as unknown as AnalyticsResponse<{
      id: string;
    }>,
};

export default annotationApi;
