import apiClient, { downloadBlob } from '../client';
import type { ApiResponse } from '../client';
import config from '../../config/runtime';
import { createCrudApi } from './utils';
import type {
  Sample,
  CreateSampleRequest,
  UpdateSampleRequest,
  LifecycleStage,
  SampleLifecycleRecord,
  CreateLifecycleEventRequest,
  TransitionStageRequest,
  SampleTraceability,
  BatchCreateSamplesRequest,
  BatchDeleteSamplesRequest,
  BatchOperationResult,
  ListParams,
} from './types';

export const sampleApi = {
  ...createCrudApi<Sample>('/samples'),

  listSamples: (params?: ListParams) => createCrudApi<Sample>('/samples').list(params),

  getSample: (id: string) => createCrudApi<Sample>('/samples').get(id),

  // 后端 CreateSampleRequest 必填 sample_name；前端表单叫 name，透传会 422
  createSample: (data: CreateSampleRequest) => {
    const src = data as unknown as Record<string, unknown>;
    return createCrudApi<Sample>('/samples').create({
      sample_name:
        (src.sample_name as string | undefined) ?? (src.name as string | undefined) ?? '',
      sample_type: (src.sample_type as string | undefined) ?? undefined,
      source: (src.source as string | undefined) ?? undefined,
      quantity: (src.quantity as number | undefined) ?? undefined,
      unit: (src.unit as string | undefined) ?? undefined,
    } as unknown as Record<string, unknown>);
  },

  updateSample: (id: string, data: UpdateSampleRequest) =>
    createCrudApi<Sample>('/samples').update(id, data),

  deleteSample: (id: string) => createCrudApi<Sample>('/samples').delete(id),

  batchCreateSamples: async (
    data: BatchCreateSamplesRequest
  ): Promise<ApiResponse<BatchOperationResult>> => {
    return apiClient.lims.post('/samples/batch', data);
  },

  batchDeleteSamples: async (
    data: BatchDeleteSamplesRequest
  ): Promise<ApiResponse<BatchOperationResult>> => {
    return apiClient.lims.delete('/samples/batch', { data });
  },

  exportSamples: async (): Promise<Blob> => {
    const baseURL = apiClient.lims.defaults?.baseURL || config.services.lims;
    return downloadBlob(baseURL, '/samples/export');
  },

  importSamples: async (file: File): Promise<ApiResponse<BatchOperationResult>> => {
    const content = await file.text();
    return apiClient.lims.post('/samples/import', content, {
      headers: {
        'Content-Type': 'text/csv',
      },
    });
  },

  getSampleLifecycle: async (
    sampleId: string
  ): Promise<ApiResponse<SampleLifecycleRecord[]>> => {
    // 契约对齐：后端 GET /samples/{id}/lifecycle 返回 SampleLifecycleRecord
    return apiClient.lims.get(`/samples/${sampleId}/lifecycle`);
  },

  recordLifecycleEvent: async (
    data: CreateLifecycleEventRequest
  ): Promise<ApiResponse<SampleLifecycleRecord>> => {
    // 契约对齐：后端真实路由为 POST /samples/lifecycle（此前写成 /samples/lifecycle-event，实测 404）；
    // 请求体按 CreateLifecycleRecordRequest 映射：stage→lifecycle_stage、description→stage_description、remarks→notes
    return apiClient.lims.post('/samples/lifecycle', {
      sample_id: data.sample_id,
      lifecycle_stage: data.stage,
      stage_description: data.description,
      operator: data.operator,
      notes: data.remarks,
      location: data.location,
    });
  },

  transitionSampleStage: async (
    sampleId: string,
    data: TransitionStageRequest
  ): Promise<ApiResponse<Sample>> => {
    // 契约对齐：后端路由为 POST /samples/{id}/stage/{to_stage}
    return apiClient.lims.post(`/samples/${sampleId}/stage/${data.target_stage}`, {
      operator: data.operator,
      notes: data.remarks,
    });
  },

  getSampleTraceability: async (sampleId: string): Promise<ApiResponse<SampleTraceability>> => {
    return apiClient.lims.get(`/samples/${sampleId}/traceability`);
  },
};

export const lifecycleStageApi = {
  listLifecycleStages: async (params?: ListParams): Promise<ApiResponse<LifecycleStage[]>> => {
    return apiClient.lims.get('/lifecycle-stages', { params });
  },

  getLifecycleStage: async (id: string): Promise<ApiResponse<LifecycleStage>> => {
    return apiClient.lims.get(`/lifecycle-stages/${id}`);
  },
};
