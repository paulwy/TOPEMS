/**
 * BI · 看板图表联动配置（/dashboards/{dashboard_id}/links）
 *
 * 后端 2026-12-09 起真实落库（bi.analytics_dashboards.chart_link_config），此前两个端点是假成功桩。
 * 响应形状是 analytics 服务的 { success, message, data }。
 *
 * 语义：
 * - GET 返回该看板当前的联动规则数组；
 * - PUT 请求体**直接是规则数组**（不是 { links: [...] } 包一层），后端整体覆盖写并回写规范化后的数组；
 * - 规则里的 widget id 是看板 layout 内的组件 id（前端生成），不是 bi.analytics_widgets 的 UUID。
 * - 后端校验：最多 50 条、每条为对象、source/target 非空且不同、id 与 field ≤64 字符、同源同目标同字段不可重复。
 */
import apiClient from '../client';

export interface ChartLinkRule {
  id: string;
  source_widget_id: string;
  target_widget_id: string;
  field?: string | null;
}

export interface ChartLinkPayload {
  links: ChartLinkRule[];
}

interface AnalyticsResponse<T> {
  success?: boolean;
  message?: string;
  data?: T;
  error?: string;
  code?: number;
}

export const chartLinkApi = {
  list: async (dashboardId: string): Promise<AnalyticsResponse<ChartLinkPayload>> =>
    (await apiClient.bi.get(
      `/dashboards/${dashboardId}/links`
    )) as unknown as AnalyticsResponse<ChartLinkPayload>,

  save: async (
    dashboardId: string,
    rules: ChartLinkRule[]
  ): Promise<AnalyticsResponse<ChartLinkPayload>> =>
    (await apiClient.bi.put(
      `/dashboards/${dashboardId}/links`,
      rules
    )) as unknown as AnalyticsResponse<ChartLinkPayload>,
};

export default chartLinkApi;
