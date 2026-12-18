import apiClient from '../client';
import type { ApiResponse } from '../client';
import { createCrudApi } from './utils';
import type {
  Barcode,
  BarcodeStats,
  CreateBarcodeRequest,
  UpdateBarcodeRequest,
  BarcodeType,
  PrintBarcodeRequest,
  BarcodeScanRecord,
  SampleTraceability,
  RfidTag,
  CreateRfidTagRequest,
  AssignRfidTagRequest,
  PrintConfig,
  ListParams,
  PaginatedResult,
} from './types';

export const barcodeApi = {
  ...createCrudApi<Barcode>('/barcodes'),

  listBarcodes: (params?: ListParams) => createCrudApi<Barcode>('/barcodes').list(params),

  getBarcodeStats: (params?: ListParams): Promise<ApiResponse<BarcodeStats>> =>
    apiClient.lims.get('/barcodes/stats', { params }),

  getBarcode: (id: string) => createCrudApi<Barcode>('/barcodes').get(id),

  generateBarcode: async (data: CreateBarcodeRequest): Promise<ApiResponse<Barcode[]>> => {
    return apiClient.lims.post('/barcodes/generate', data);
  },

  updateBarcode: (id: string, data: UpdateBarcodeRequest) =>
    createCrudApi<Barcode>('/barcodes').update(id, data),

  deleteBarcode: (id: string) => createCrudApi<Barcode>('/barcodes').delete(id),

  printBarcode: async (data: PrintBarcodeRequest): Promise<ApiResponse<boolean>> => {
    return apiClient.lims.post('/barcodes/print', data);
  },

  scanBarcode: async (barcode: string): Promise<ApiResponse<BarcodeScanRecord>> => {
    // 契约对齐：后端 POST /barcodes/scan（body: barcode + scan_type），登记一次扫描（默认盘点）
    return apiClient.lims.post('/barcodes/scan', { barcode, scan_type: 'check' });
  },

  getBarcodeTypes: async (): Promise<ApiResponse<BarcodeType[]>> => {
    return apiClient.lims.get('/barcodes/types');
  },

  traceSampleByBarcode: async (barcode: string): Promise<ApiResponse<SampleTraceability>> => {
    // 契约对齐：后端路由为 /barcodes/trace/{barcode}
    return apiClient.lims.get(`/barcodes/trace/${barcode}`);
  },
};

export const rfidTagApi = {
  listRfidTags: async (params?: ListParams): Promise<ApiResponse<PaginatedResult<RfidTag>>> => {
    return apiClient.lims.get('/rfid-tags', { params });
  },

  createRfidTag: async (data: CreateRfidTagRequest): Promise<ApiResponse<RfidTag>> => {
    // 后端 CreateRfidTagRequest 必填 tag_id；前端表单主字段叫 barcode，
    // 透传会 422 missing field `tag_id`
    const src = data as unknown as Record<string, unknown>;
    return apiClient.lims.post('/rfid-tags', {
      tag_id: (src.tag_id as string | undefined) ?? (src.barcode as string | undefined) ?? '',
      tag_type:
        (src.tag_type as string | undefined) ??
        (src.barcode_type as string | undefined) ??
        undefined,
    });
  },

  deleteRfidTag: async (id: string): Promise<ApiResponse<string>> => {
    return apiClient.lims.delete(`/rfid-tags/${id}`);
  },

  assignRfidTag: async (data: AssignRfidTagRequest): Promise<ApiResponse<RfidTag>> => {
    return apiClient.lims.post('/rfid-tags/assign', data);
  },

  unassignRfidTag: async (tagId: string): Promise<ApiResponse<RfidTag>> => {
    return apiClient.lims.post(`/rfid-tags/${tagId}/unassign`);
  },
};

export const printConfigApi = {
  listPrintConfigs: async (): Promise<ApiResponse<PrintConfig[]>> => {
    return apiClient.lims.get('/print-config');
  },

  getDefaultPrintConfig: async (): Promise<ApiResponse<PrintConfig>> => {
    return apiClient.lims.get('/print-config/default');
  },
};
