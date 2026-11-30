import apiClient from '../client';
import type { ApiResponse } from '../client';
import type {
  MarketplaceSummary,
  Plugin,
  PluginCategory,
  PluginListResponse,
  PluginReview,
  PluginReviewListResponse,
  PluginVersion,
} from './types';

/**
 * 插件市场客户端（P0/A2 收敛，2026-11-30）
 *
 * 历史：这里用 createBaseAxiosClient 工厂自建实例（空基址）并写绝对路径 `/api/plugin/...`。
 * 问题：基址为空 → 依赖浏览器同源，本地 3000 / nginx 8080 / 网关三种部署行为不一致；
 *       且绕开 `runtime.ts` 服务表，`check-api-domain-uniqueness` 只能报警告。
 *
 * 现在：走 `apiClient.pluginRegistry`，baseURL = `/api/plugin`（runtime.ts 的
 * `'plugin-registry'` 键，可被 `VITE_PLUGIN_REGISTRY_SERVICE_URL` 覆盖），
 * 路径全部写**相对**片段。拼接结果与旧实现完全一致（`/api/plugin` + `/marketplace`
 * = `/api/plugin/marketplace`），因此 401 静默豁免判据 `isPluginMarketplaceRequest(fullUrl)`
 * 仍命中（它比的是拼接后的 fullUrl，见 client.ts 的 `fullUrl = baseURL + url`）。
 *
 * 注意：共享客户端 `returnData: true`，`get()` 直接返回响应体（`ApiResponse<T>`），
 * 不再需要 `.data` 两层——这正是原来用 createBaseAxiosClient（returnData: false）
 * 时每个方法都要 `response.data` 的原因。
 */
export const pluginAxios = apiClient.pluginRegistry;

export const marketplaceApi = {
  getSummary: async (): Promise<ApiResponse<MarketplaceSummary>> => {
    return pluginAxios.get<MarketplaceSummary>('/marketplace');
  },

  getCategories: async (): Promise<ApiResponse<PluginCategory[]>> => {
    return pluginAxios.get<PluginCategory[]>('/marketplace/categories');
  },

  listPlugins: async (params?: {
    search?: string;
    category?: string;
    sort_by?: 'popular' | 'rating' | 'newest' | 'price';
    sort_order?: 'asc' | 'desc';
    page?: number;
    page_size?: number;
    is_free?: boolean;
  }): Promise<ApiResponse<PluginListResponse>> => {
    return pluginAxios.get<PluginListResponse>('/marketplace/list', { params });
  },

  getPlugin: async (code: string): Promise<ApiResponse<Plugin>> => {
    return pluginAxios.get<Plugin>(`/plugins/${code}`);
  },

  getVersions: async (code: string): Promise<ApiResponse<PluginVersion[]>> => {
    return pluginAxios.get<PluginVersion[]>(`/plugins/${code}/versions`);
  },

  getReviews: async (
    code: string,
    params?: {
      page?: number;
      page_size?: number;
      sort_by?: 'date' | 'helpful' | 'rating';
      sort_order?: 'asc' | 'desc';
      rating_min?: number;
      is_verified?: boolean;
    }
  ): Promise<ApiResponse<PluginReviewListResponse>> => {
    return pluginAxios.get<PluginReviewListResponse>(`/plugins/${code}/reviews`, { params });
  },

  submitReview: async (
    code: string,
    data: {
      rating: number;
      title?: string;
      content?: string;
    }
  ): Promise<ApiResponse<PluginReview>> => {
    return pluginAxios.post<PluginReview>(`/plugins/${code}/reviews`, data);
  },
};

export default marketplaceApi;
