import apiClient from '../client';
import type { ApiResponse } from '../client';
import type {
  CreateHazardousMaterialCategoryRequest,
  CreateHazardousMaterialInventoryRequest,
  CreateHazardousMaterialMovementRequest,
  CreateHazardousMaterialRequest,
  CreateMSDSRequest,
  HazardousMaterial,
  HazardousMaterialCategory,
  HazardousMaterialInventory,
  HazardousMaterialInventoryListQueryParams,
  HazardousMaterialListQueryParams,
  HazardousMaterialMovement,
  HazardousMaterialMovementListQueryParams,
  ListQueryParams,
  MSDS,
  PaginatedResponse,
  UpdateHazardousMaterialCategoryRequest,
  UpdateHazardousMaterialInventoryRequest,
  UpdateHazardousMaterialMovementRequest,
  UpdateHazardousMaterialRequest,
  UpdateMSDSRequest,
} from './types';

export const hazardousMaterialApi = {
  listHazardousMaterials: async (
    params?: HazardousMaterialListQueryParams
  ): Promise<ApiResponse<PaginatedResponse<HazardousMaterial>>> => {
    const queryParams = new URLSearchParams();
    if (params?.page) queryParams.append('page', params.page.toString());
    if (params?.page_size) queryParams.append('page_size', params.page_size.toString());
    if (params?.search) queryParams.append('search', params.search);
    if (params?.category) queryParams.append('category', params.category);
    if (params?.hazard_class) queryParams.append('hazard_class', params.hazard_class);
    if (params?.status) queryParams.append('status', params.status);

    return apiClient.ehs.get<PaginatedResponse<HazardousMaterial>>(
      `/hazardous-materials?${queryParams.toString()}`
    );
  },

  getHazardousMaterial: async (id: string): Promise<ApiResponse<HazardousMaterial>> => {
    return apiClient.ehs.get<HazardousMaterial>(`/hazardous-materials/${id}`);
  },

  createHazardousMaterial: async (
    data: CreateHazardousMaterialRequest
  ): Promise<ApiResponse<HazardousMaterial>> => {
    return apiClient.ehs.post<HazardousMaterial>('/hazardous-materials', data);
  },

  updateHazardousMaterial: async (
    id: string,
    data: Partial<UpdateHazardousMaterialRequest>
  ): Promise<ApiResponse<HazardousMaterial>> => {
    return apiClient.ehs.put<HazardousMaterial>(`/hazardous-materials/${id}`, data);
  },

  deleteHazardousMaterial: async (id: string): Promise<ApiResponse<void>> => {
    return apiClient.ehs.delete<void>(`/hazardous-materials/${id}`);
  },

  searchHazardousMaterials: async (
    query: string
  ): Promise<ApiResponse<PaginatedResponse<HazardousMaterial>>> => {
    const params = new URLSearchParams();
    params.append('search', query);
    return apiClient.ehs.get<PaginatedResponse<HazardousMaterial>>(
      `/hazardous-materials/search?${params.toString()}`
    );
  },

  listHazardousMaterialCategories: async (): Promise<ApiResponse<HazardousMaterialCategory[]>> => {
    return apiClient.ehs.get<HazardousMaterialCategory[]>('/hazardous-materials/categories');
  },

  createHazardousMaterialCategory: async (
    data: CreateHazardousMaterialCategoryRequest
  ): Promise<ApiResponse<HazardousMaterialCategory>> => {
    return apiClient.ehs.post<HazardousMaterialCategory>('/hazardous-materials/categories', data);
  },

  updateHazardousMaterialCategory: async (
    id: string,
    data: Partial<UpdateHazardousMaterialCategoryRequest>
  ): Promise<ApiResponse<HazardousMaterialCategory>> => {
    return apiClient.ehs.put<HazardousMaterialCategory>(
      `/hazardous-materials/categories/${id}`,
      data
    );
  },

  deleteHazardousMaterialCategory: async (id: string): Promise<ApiResponse<void>> => {
    return apiClient.ehs.delete<void>(`/hazardous-materials/categories/${id}`);
  },

  listHazardousMaterialInventory: async (
    params?: HazardousMaterialInventoryListQueryParams
  ): Promise<ApiResponse<PaginatedResponse<HazardousMaterialInventory>>> => {
    const queryParams = new URLSearchParams();
    if (params?.page) queryParams.append('page', params.page.toString());
    if (params?.page_size) queryParams.append('page_size', params.page_size.toString());
    if (params?.search) queryParams.append('search', params.search);
    if (params?.material_id) queryParams.append('material_id', params.material_id);
    if (params?.warehouse) queryParams.append('warehouse', params.warehouse);
    if (params?.status) queryParams.append('status', params.status);

    return apiClient.ehs.get<PaginatedResponse<HazardousMaterialInventory>>(
      `/hazardous-materials/inventory?${queryParams.toString()}`
    );
  },

  getHazardousMaterialInventory: async (
    id: string
  ): Promise<ApiResponse<HazardousMaterialInventory>> => {
    return apiClient.ehs.get<HazardousMaterialInventory>(`/hazardous-materials/inventory/${id}`);
  },

  createHazardousMaterialInventory: async (
    data: CreateHazardousMaterialInventoryRequest
  ): Promise<ApiResponse<HazardousMaterialInventory>> => {
    return apiClient.ehs.post<HazardousMaterialInventory>('/hazardous-materials/inventory', data);
  },

  updateHazardousMaterialInventory: async (
    id: string,
    data: Partial<UpdateHazardousMaterialInventoryRequest>
  ): Promise<ApiResponse<HazardousMaterialInventory>> => {
    return apiClient.ehs.put<HazardousMaterialInventory>(
      `/hazardous-materials/inventory/${id}`,
      data
    );
  },

  deleteHazardousMaterialInventory: async (id: string): Promise<ApiResponse<void>> => {
    return apiClient.ehs.delete<void>(`/hazardous-materials/inventory/${id}`);
  },

  listHazardousMaterialMovements: async (params?: {
    search?: string;
    material_id?: string;
    record_type?: string;
  }): Promise<ApiResponse<HazardousMaterialMovement[]>> => {
    const queryParams = new URLSearchParams();
    if (params?.search) queryParams.append('search', params.search);
    if (params?.material_id) queryParams.append('material_id', params.material_id);
    if (params?.record_type) queryParams.append('record_type', params.record_type);

    const qs = queryParams.toString();
    return apiClient.ehs.get<HazardousMaterialMovement[]>(
      `/hazardous-materials/movements${qs ? `?${qs}` : ''}`
    );
  },

  getHazardousMaterialMovement: async (
    id: string
  ): Promise<ApiResponse<HazardousMaterialMovement>> => {
    return apiClient.ehs.get<HazardousMaterialMovement>(`/hazardous-materials/movements/${id}`);
  },

  createHazardousMaterialMovement: async (
    data: CreateHazardousMaterialMovementRequest
  ): Promise<ApiResponse<HazardousMaterialMovement>> => {
    return apiClient.ehs.post<HazardousMaterialMovement>('/hazardous-materials/movements', data);
  },

  updateHazardousMaterialMovement: async (
    id: string,
    data: Partial<UpdateHazardousMaterialMovementRequest>
  ): Promise<ApiResponse<HazardousMaterialMovement>> => {
    return apiClient.ehs.put<HazardousMaterialMovement>(
      `/hazardous-materials/movements/${id}`,
      data
    );
  },

  deleteHazardousMaterialMovement: async (id: string): Promise<ApiResponse<void>> => {
    return apiClient.ehs.delete<void>(`/hazardous-materials/movements/${id}`);
  },

  listMSDS: async (params?: {
    search?: string;
    material_id?: string;
  }): Promise<ApiResponse<MSDS[]>> => {
    const queryParams = new URLSearchParams();
    if (params?.search) queryParams.append('search', params.search);
    if (params?.material_id) queryParams.append('material_id', params.material_id);

    const qs = queryParams.toString();
    return apiClient.ehs.get<MSDS[]>(`/hazardous-materials/msds${qs ? `?${qs}` : ''}`);
  },

  getMSDS: async (id: string): Promise<ApiResponse<MSDS>> => {
    return apiClient.ehs.get<MSDS>(`/hazardous-materials/msds/${id}`);
  },

  getMSDSByMaterialId: async (materialId: string): Promise<ApiResponse<MSDS>> => {
    return apiClient.ehs.get<MSDS>(`/hazardous-materials/${materialId}/msds`);
  },

  createMSDS: async (
    materialId: string,
    data: CreateMSDSRequest
  ): Promise<ApiResponse<MSDS>> => {
    return apiClient.ehs.post<MSDS>(`/hazardous-materials/${materialId}/msds`, data);
  },

  updateMSDS: async (id: string, data: Partial<UpdateMSDSRequest>): Promise<ApiResponse<MSDS>> => {
    return apiClient.ehs.put<MSDS>(`/hazardous-materials/msds/${id}`, data);
  },

  deleteMSDS: async (id: string): Promise<ApiResponse<void>> => {
    return apiClient.ehs.delete<void>(`/hazardous-materials/msds/${id}`);
  },
};

export default hazardousMaterialApi;
