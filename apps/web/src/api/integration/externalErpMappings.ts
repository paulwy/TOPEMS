/**
 * 外部 ERP 映射 API — company-mappings（公司级编码映射）与 mappings/{entity}（实体映射）
 *
 * 对应 svc/integration/src/external_erp.rs：
 *   GET/POST      /api/integration/external-erp/connections/{id}/company-mappings
 *   PUT/DELETE    /api/integration/external-erp/connections/{id}/company-mappings/{mapping_id}
 *   GET/POST      /api/integration/external-erp/connections/{id}/mappings/{entity}
 *   POST          /api/integration/external-erp/connections/{id}/mappings/{entity}/batch
 *   PUT/DELETE    /api/integration/external-erp/connections/{id}/mappings/{entity}/{mapping_id}
 *
 * 注意与 api/integration/mapping.ts 区分：那个走 /erp/mappings（通用字段映射，
 * 由 IntegrationMappingsPage 使用），本文件这一套是「外部 ERP 实体 ↔ 本系统编码」的专用映射。
 */
import apiClient from '../client';
import type { ApiResponse } from '../client';

const BASE = '/external-erp/connections';

export interface ExternalErpMapping {
  id: string;
  connection_id?: string | null;
  mapping_type?: string | null;
  local_id?: string | null;
  local_code?: string | null;
  local_name?: string | null;
  external_code?: string | null;
  external_name?: string | null;
  direction?: string | null;
  isactive?: boolean | null;
  priority?: number | null;
  created_at?: string;
  updated_at?: string;
}

export interface MappingUpsertBody {
  local_code?: string;
  local_name?: string;
  external_code?: string;
  external_name?: string;
  direction?: string;
  isactive?: boolean;
  priority?: number;
}

export const externalErpMappingsApi = {
  // ---- 公司映射 ----
  listCompanyMappings: async (connectionId: string): Promise<ApiResponse<ExternalErpMapping[]>> => {
    return apiClient.integration.get<ExternalErpMapping[]>(
      `${BASE}/${connectionId}/company-mappings`
    );
  },

  createCompanyMapping: async (
    connectionId: string,
    body: MappingUpsertBody
  ): Promise<ApiResponse<ExternalErpMapping>> => {
    return apiClient.integration.post<ExternalErpMapping>(
      `${BASE}/${connectionId}/company-mappings`,
      body
    );
  },

  updateCompanyMapping: async (
    connectionId: string,
    mappingId: string,
    body: MappingUpsertBody
  ): Promise<ApiResponse<ExternalErpMapping>> => {
    return apiClient.integration.put<ExternalErpMapping>(
      `${BASE}/${connectionId}/company-mappings/${mappingId}`,
      body
    );
  },

  deleteCompanyMapping: async (connectionId: string, mappingId: string): Promise<void> => {
    await apiClient.integration.delete<void>(
      `${BASE}/${connectionId}/company-mappings/${mappingId}`
    );
  },

  // ---- 实体映射 ----
  listEntityMappings: async (
    connectionId: string,
    entity: string
  ): Promise<ApiResponse<ExternalErpMapping[]>> => {
    return apiClient.integration.get<ExternalErpMapping[]>(
      `${BASE}/${connectionId}/mappings/${entity}`
    );
  },

  createEntityMapping: async (
    connectionId: string,
    entity: string,
    body: MappingUpsertBody
  ): Promise<ApiResponse<ExternalErpMapping>> => {
    return apiClient.integration.post<ExternalErpMapping>(
      `${BASE}/${connectionId}/mappings/${entity}`,
      body
    );
  },

  updateEntityMapping: async (
    connectionId: string,
    entity: string,
    mappingId: string,
    body: MappingUpsertBody
  ): Promise<ApiResponse<ExternalErpMapping>> => {
    return apiClient.integration.put<ExternalErpMapping>(
      `${BASE}/${connectionId}/mappings/${entity}/${mappingId}`,
      body
    );
  },

  deleteEntityMapping: async (
    connectionId: string,
    entity: string,
    mappingId: string
  ): Promise<void> => {
    await apiClient.integration.delete<void>(
      `${BASE}/${connectionId}/mappings/${entity}/${mappingId}`
    );
  },

  /** 批量导入实体映射：body {items: [{local_code, local_name, external_code, external_name}]} */
  batchEntityMappings: async (
    connectionId: string,
    entity: string,
    items: MappingUpsertBody[]
  ): Promise<ApiResponse<Record<string, unknown>>> => {
    return apiClient.integration.post<Record<string, unknown>>(
      `${BASE}/${connectionId}/mappings/${entity}/batch`,
      { items }
    );
  },
};

export default externalErpMappingsApi;
