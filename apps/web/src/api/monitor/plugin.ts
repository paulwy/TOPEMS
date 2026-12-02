/**
 * Monitor · 插件元信息与健康检查
 *
 * 后端: svc/monitor/src/modules/monitor/monitor_plugin.rs
 * 路由（统一前缀 /api/monitor）:
 *   GET /plugins/info    返回单个 PluginInfo（monitor 插件自述），不是插件数组
 *   GET /plugins/health  返回单个 ServiceHealth
 */

import apiClient from '../client';
import type { ApiResponse } from '../client';

export interface PluginPermission {
  code: string;
  name: string;
  resource_type: string;
  action: string;
}

export interface PluginDeployment {
  port: number;
  base_path: string;
}

export interface PluginInfo {
  code: string;
  name: string;
  version: string;
  description: string;
  deployment: PluginDeployment;
  permissions: PluginPermission[];
  runtime_url: string;
  dependencies: string[];
  navigation_config?: unknown;
  category?: string | null;
}

export type HealthStatus = 'healthy' | 'degraded' | 'unhealthy';

export interface DependencyHealth {
  name: string;
  status: HealthStatus;
  message?: string;
  response_time_ms?: number | null;
}

export interface PluginHealth {
  service_name: string;
  status: HealthStatus;
  message: string;
  timestamp: string;
  uptime?: string | null;
  dependencies?: DependencyHealth[] | null;
  response_time_ms?: number | null;
  last_check?: string | null;
}

export const pluginApi = {
  health: (): Promise<ApiResponse<PluginHealth>> => {
    return apiClient.monitor.get('/plugins/health');
  },

  info: (): Promise<ApiResponse<PluginInfo>> => {
    return apiClient.monitor.get('/plugins/info');
  },
};

export default pluginApi;
