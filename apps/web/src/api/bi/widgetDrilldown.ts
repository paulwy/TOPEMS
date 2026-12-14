/**
 * BI · 组件级下钻配置（/widgets/{widget_id}/drilldown）
 *
 * 后端 2026-12-09 起真实落库（bi.analytics_widgets.drilldown_config），此前两个端点是假成功桩。
 * 配置形状：{ enabled, path_id, levels }，其中 path_id 引用 bi.analytics_drilldown_paths 的路径，
 * levels 只作为展示层（最多 8 层，每层 { name, field }），路径与层级维护仍在 /drilldown/path 端点。
 *
 * 服务端校验：enabled 布尔；path_id 为 UUID 或 null；levels 数组≤8、每层 name 非空≤64、field ≤64；
 * 启用时 path_id 与 levels 至少要有一个。
 */
import apiClient from '../client';
import type { DrilldownPath } from './drilldown';

export interface WidgetDrilldownLevel {
  name: string;
  field?: string | null;
}

export interface WidgetDrilldownConfig {
  enabled: boolean;
  path_id: string | null;
  levels: WidgetDrilldownLevel[];
}

interface AnalyticsResponse<T> {
  success?: boolean;
  message?: string;
  data?: T;
  error?: string;
  code?: number;
}

export const widgetDrilldownApi = {
  get: async (widgetId: string): Promise<AnalyticsResponse<{ config: WidgetDrilldownConfig }>> =>
    (await apiClient.bi.get(`/widgets/${widgetId}/drilldown`)) as unknown as AnalyticsResponse<{
      config: WidgetDrilldownConfig;
    }>,

  save: async (
    widgetId: string,
    config: WidgetDrilldownConfig
  ): Promise<AnalyticsResponse<{ config: WidgetDrilldownConfig }>> =>
    (await apiClient.bi.put(
      `/widgets/${widgetId}/drilldown`,
      config
    )) as unknown as AnalyticsResponse<{ config: WidgetDrilldownConfig }>,
};

export type { DrilldownPath };
export default widgetDrilldownApi;
