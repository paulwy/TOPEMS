import type { ApiResponse } from '../client';
import { pluginAxios } from './marketplace';
import type {
  Plugin,
  PluginDetails,
  PluginVersion,
  TenantInstalledPlugin,
  TenantPlugin,
} from './types';

// 走 apiClient.pluginRegistry（baseURL = /api/plugin，见 runtime.ts `'plugin-registry'` 键），
// 路径一律写相对片段。此前这里写死 `/api/plugin/...` 绝对路径，会被 baseURL 再拼一次，
// 得到 `/api/plugin/api/plugin/...` 双拼 404（F-2026-12-02）。
const API_BASE = '';

export const pluginApi = {
  listMarketplace: async (): Promise<ApiResponse<Plugin[]>> =>
    pluginAxios.get<Plugin[]>(`${API_BASE}/marketplace/list`),

  // 后端 `GET /api/plugin/tenant/my/plugins` 早已上线（联查插件详情）。此前这里硬编码
  // 返回空数组、注释「插件市场功能暂未上线」，后果是 PluginManager 永远认为本租户没装
  // 任何插件、侧边栏永远注册不出插件模块，「已安装」列表与 install/uninstall 的真实
  // 结果长期不一致。空库自然会返回空数组，未授权由 client 的 401 静默豁免兜住。
  listInstalled: async (): Promise<ApiResponse<TenantInstalledPlugin[]>> =>
    pluginAxios.get<TenantInstalledPlugin[]>(`${API_BASE}/tenant/my/plugins`),

  getDetails: async (pluginCode: string): Promise<ApiResponse<PluginDetails>> =>
    pluginAxios.get<PluginDetails>(`${API_BASE}/plugins/${pluginCode}`),

  install: async (pluginCode: string): Promise<ApiResponse<TenantPlugin>> =>
    pluginAxios.post<TenantPlugin>(`${API_BASE}/tenant/my/plugins/${pluginCode}/install`),

  uninstall: async (
    pluginCode: string,
    tier?: 'disable' | 'uninstall' | 'delete'
  ): Promise<ApiResponse<boolean>> =>
    pluginAxios.post<boolean>(`${API_BASE}/tenant/my/plugins/${pluginCode}/uninstall`, {
      uninstall_tier: tier || 'uninstall',
    }),

  enable: async (pluginCode: string): Promise<ApiResponse<TenantPlugin>> =>
    pluginAxios.post<TenantPlugin>(`${API_BASE}/tenant/my/plugins/${pluginCode}/activate`),

  disable: async (pluginCode: string): Promise<ApiResponse<TenantPlugin>> =>
    pluginAxios.post<TenantPlugin>(`${API_BASE}/tenant/my/plugins/${pluginCode}/deactivate`),

  upgrade: async (pluginCode: string, version?: string): Promise<ApiResponse<TenantPlugin>> =>
    pluginAxios.post<TenantPlugin>(`${API_BASE}/tenant/my/plugins/${pluginCode}/install`, {
      version,
    }),

  getUpgradeHistory: async (pluginCode: string): Promise<ApiResponse<PluginVersion[]>> =>
    pluginAxios.get<PluginVersion[]>(`${API_BASE}/plugins/${pluginCode}/versions`),

  // ── v74 to_bind 补绑（2026-10-29）──
  registerPlugin: async (
    code: string,
    data: Record<string, unknown>
  ): Promise<ApiResponse<Record<string, unknown>>> =>
    pluginAxios.post<Record<string, unknown>>(`${API_BASE}/runtime/${code}/register`, data),

  updatePluginStatus: async (
    code: string,
    data: Record<string, unknown>
  ): Promise<ApiResponse<Record<string, unknown>>> =>
    pluginAxios.put<Record<string, unknown>>(`${API_BASE}/runtime/${code}/status`, data),

  getPluginStatus: async (code: string): Promise<ApiResponse<Record<string, unknown>>> =>
    pluginAxios.get<Record<string, unknown>>(`${API_BASE}/runtime/${code}/status`),

  unregisterPlugin: async (code: string): Promise<ApiResponse<Record<string, unknown>>> =>
    pluginAxios.post<Record<string, unknown>>(`${API_BASE}/runtime/${code}/unregister`),

  checkPluginUpdates: async (pluginCode: string): Promise<ApiResponse<Record<string, unknown>>> =>
    pluginAxios.get<Record<string, unknown>>(`${API_BASE}/plugins/${pluginCode}/updates`),

  rollbackPluginVersion: async (
    pluginCode: string,
    targetVersion: string
  ): Promise<ApiResponse<Record<string, unknown>>> =>
    pluginAxios.post<Record<string, unknown>>(
      `${API_BASE}/plugins/${pluginCode}/rollback/${targetVersion}`
    ),

  checkAllUpdates: async (): Promise<ApiResponse<Record<string, unknown>>> =>
    pluginAxios.post<Record<string, unknown>>(`${API_BASE}/updates/check-all`),

  installPlugin: async (pluginCode: string): Promise<ApiResponse<TenantPlugin>> =>
    pluginAxios.post<TenantPlugin>(`/plugins/${pluginCode}/install`),

  uninstallPlugin: async (pluginCode: string): Promise<ApiResponse<TenantPlugin>> =>
    pluginAxios.post<TenantPlugin>(`/plugins/${pluginCode}/uninstall`),

  enablePlugin: async (pluginCode: string): Promise<ApiResponse<TenantPlugin>> =>
    pluginAxios.post<TenantPlugin>(`/plugins/${pluginCode}/enable`),

  disablePlugin: async (pluginCode: string): Promise<ApiResponse<TenantPlugin>> =>
    pluginAxios.post<TenantPlugin>(`/plugins/${pluginCode}/disable`),

  uninstallPluginForTenant: async (
    tenantId: string,
    pluginCode: string
  ): Promise<ApiResponse<TenantPlugin>> =>
    pluginAxios.post<TenantPlugin>(
      `${API_BASE}/tenant/${tenantId}/plugins/${pluginCode}/uninstall`
    ),

  activatePluginForTenant: async (
    tenantId: string,
    pluginCode: string
  ): Promise<ApiResponse<TenantPlugin>> =>
    pluginAxios.post<TenantPlugin>(`${API_BASE}/tenant/${tenantId}/plugins/${pluginCode}/activate`),

  uploadPlugin: async (
    data: Record<string, unknown>
  ): Promise<ApiResponse<Record<string, unknown>>> =>
    pluginAxios.post<Record<string, unknown>>(`${API_BASE}/dev/plugins`, data),

  publishPlugin: async (code: string): Promise<ApiResponse<Record<string, unknown>>> =>
    pluginAxios.post<Record<string, unknown>>(`${API_BASE}/dev/plugins/${code}/publish`),

  unpublishPlugin: async (code: string): Promise<ApiResponse<Record<string, unknown>>> =>
    pluginAxios.post<Record<string, unknown>>(`${API_BASE}/dev/plugins/${code}/unpublish`),

  updatePlugin: async (
    code: string,
    data: Record<string, unknown>
  ): Promise<ApiResponse<Record<string, unknown>>> =>
    pluginAxios.put<Record<string, unknown>>(`${API_BASE}/dev/plugins/${code}`, data),

  // ── v74 to_bind 补绑（2026-10-29，P2）──
  getNavigationConfig: async (): Promise<ApiResponse<Record<string, unknown>>> =>
    pluginAxios.get<Record<string, unknown>>('/navigation-config'),
};

export default pluginApi;
