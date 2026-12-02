import apiClient from '../client';
import type { ApiResponse } from '../client';

export interface MenuGroup {
  id: string;
  tenant_id: string;
  name: string;
  code: string;
  icon?: string | null;
  sort_order: number;
  status: string;
  created_at?: string;
  updated_at?: string;
}

export interface MenuItem {
  id: string;
  tenant_id: string;
  group_id: string;
  parent_id?: string | null;
  name: string;
  code: string;
  path?: string | null;
  icon?: string | null;
  sort_order: number;
  status: string;
  permissions?: unknown;
  created_at?: string;
  updated_at?: string;
}

export interface MenuGroupList {
  items: MenuGroup[];
  total: number;
  page: number;
  page_size: number;
}

export interface MenuItemList {
  items: MenuItem[];
  total: number;
  page: number;
  page_size: number;
}

interface ListParams {
  search?: string;
  status?: string;
  page?: number;
  page_size?: number;
}

interface MenuGroupCreate {
  name: string;
  code: string;
  icon?: string | null;
  sort_order?: number;
}

interface MenuGroupUpdate {
  name?: string;
  code?: string;
  icon?: string | null;
  sort_order?: number;
  status?: string;
}

interface MenuItemCreate {
  group_id: string;
  parent_id?: string | null;
  name: string;
  code: string;
  path?: string | null;
  icon?: string | null;
  sort_order?: number;
  permissions?: unknown;
}

interface MenuItemUpdate {
  group_id?: string;
  parent_id?: string | null;
  name?: string;
  code?: string;
  path?: string | null;
  icon?: string | null;
  sort_order?: number;
  status?: string;
  permissions?: unknown;
}

export const menuApi = {
  listGroups: (params: ListParams = {}): Promise<ApiResponse<MenuGroupList>> => {
    return apiClient.core.get('/menu/groups', { params });
  },

  getGroup: (id: string): Promise<ApiResponse<MenuGroup>> => {
    return apiClient.core.get(`/menu/groups/${id}`);
  },

  createGroup: (data: MenuGroupCreate): Promise<ApiResponse<MenuGroup>> => {
    return apiClient.core.post('/menu/groups', data);
  },

  updateGroup: (id: string, data: MenuGroupUpdate): Promise<ApiResponse<MenuGroup>> => {
    return apiClient.core.put(`/menu/groups/${id}`, data);
  },

  deleteGroup: (id: string): Promise<ApiResponse<string>> => {
    return apiClient.core.delete(`/menu/groups/${id}`);
  },

  listMenus: (
    params: ListParams & { group_id?: string; parent_id?: string } = {}
  ): Promise<ApiResponse<MenuItemList>> => {
    return apiClient.core.get('/menu/menus', { params });
  },

  getMenu: (id: string): Promise<ApiResponse<MenuItem>> => {
    return apiClient.core.get(`/menu/menus/${id}`);
  },

  createMenu: (data: MenuItemCreate): Promise<ApiResponse<MenuItem>> => {
    return apiClient.core.post('/menu/menus', data);
  },

  updateMenu: (id: string, data: MenuItemUpdate): Promise<ApiResponse<MenuItem>> => {
    return apiClient.core.put(`/menu/menus/${id}`, data);
  },

  deleteMenu: (id: string): Promise<ApiResponse<string>> => {
    return apiClient.core.delete(`/menu/menus/${id}`);
  },
};

export default menuApi;

// ──────────────────────────────────────────────────────────────────────────────
// 角色化菜单读取（DB 运行时权威）— 原 api/core/menus.ts，2026-11-30 并入本文件
// 后端 GET /api/core/menus 按当前用户 Claims 的权限裁剪，返回
// code/titleKey/path/order/visible/parentCode（含 children 树）。
// 前端只把它作为「可见性 / 顺序 / 路径」的权威来源；模块分组、图标与 i18n
// 仍复用 config 声明。与上方 menuApi（管理端 CRUD）同属 core 服务，故合并一处。
// ──────────────────────────────────────────────────────────────────────────────
export interface DbMenuItem {
  code: string;
  titleKey: string;
  title: string;
  path?: string;
  order: number;
  visible: boolean;
  parentCode?: string;
  icon?: string;
  /** DB 分组 code，如 `finance_business`；前端取后缀还原 `business` 语义分组。 */
  groupCode?: string;
  /** DB 分组展示名（中文兜底，当前仅透传）。 */
  groupName?: string;
  /** DB 分组排序（`core_menu_groups.sort_order`）。 */
  groupOrder?: number;
  children?: DbMenuItem[];
}

export interface DbMenuResponse {
  items: DbMenuItem[];
  total: number;
}

export const fetchMyMenus = async (): Promise<DbMenuResponse> => {
  const response = await apiClient.core.get<DbMenuResponse>('/menus');
  if (!response.success || !response.data) {
    throw new Error(response.message || '菜单接口返回失败');
  }
  return response.data;
};
