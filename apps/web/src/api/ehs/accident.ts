import apiClient from '../client';
import type { ApiResponse } from '../client';
import type {
  Accident,
  AccidentDetail,
  CreateAccidentRequest,
  CreateInvestigationRequest,
  CreateReviewRequest,
  CreateTreatmentRequest,
  Investigation,
  ListQueryParams,
  PaginatedResponse,
  Review,
  Treatment,
  TreatmentAction,
} from './types';

export const accidentApi = {
  listAccidents: async (
    params?: ListQueryParams
  ): Promise<ApiResponse<PaginatedResponse<Accident>>> => {
    const queryParams = new URLSearchParams();
    if (params?.page) queryParams.append('page', params.page.toString());
    if (params?.page_size) queryParams.append('page_size', params.page_size.toString());
    if (params?.search) queryParams.append('search', params.search);
    if (params?.status) queryParams.append('status', params.status);

    return apiClient.ehs.get<PaginatedResponse<Accident>>(`/accidents?${queryParams.toString()}`);
  },

  getAccident: async (id: string): Promise<ApiResponse<AccidentDetail>> => {
    return apiClient.ehs.get<AccidentDetail>(`/incidents/${id}`);
  },

  createAccident: async (data: CreateAccidentRequest): Promise<ApiResponse<Accident>> => {
    // /incidents 的 DTO（CreateAccidentRequest）字段是 accident_type/severity/
    // occurred_at/economic_loss，而事故表单用的是 category/level/accident_date/
    // direct_loss —— 直接透传会 422 missing field `severity`
    const src = data as unknown as Record<string, unknown>;
    return apiClient.ehs.post<Accident>('/incidents', {
      title: data.title,
      description: data.description ?? undefined,
      accident_type: data.accident_type ?? (src.category as string | undefined) ?? undefined,
      severity: data.severity ?? String(src.level ?? ''),
      location: data.location ?? undefined,
      occurred_at: data.occurred_at ?? (src.accident_date as string | undefined),
      casualties: data.casualties ?? undefined,
      economic_loss: data.economic_loss ?? (src.direct_loss as number | undefined),
      reported_by: data.reported_by ?? undefined,
    });
  },

  updateAccident: async (
    id: string,
    data: Partial<CreateAccidentRequest>
  ): Promise<ApiResponse<Accident>> => {
    return apiClient.ehs.put<Accident>(`/incidents/${id}`, data);
  },

  deleteAccident: async (id: string): Promise<ApiResponse<void>> => {
    return apiClient.ehs.delete<void>(`/incidents/${id}`);
  },

  startInvestigation: async (
    accidentId: string,
    data: CreateInvestigationRequest
  ): Promise<ApiResponse<Investigation>> => {
    return apiClient.ehs.post<Investigation>(`/incidents/${accidentId}/investigation`, data);
  },

  updateInvestigation: async (
    accidentId: string,
    data: Partial<CreateInvestigationRequest>
  ): Promise<ApiResponse<Investigation>> => {
    return apiClient.ehs.put<Investigation>(`/incidents/${accidentId}/investigation`, data);
  },

  completeInvestigation: async (accidentId: string): Promise<ApiResponse<Investigation>> => {
    return apiClient.ehs.post<Investigation>(`/incidents/${accidentId}/investigation/complete`, {});
  },

  createTreatment: async (
    accidentId: string,
    data: CreateTreatmentRequest
  ): Promise<ApiResponse<Treatment>> => {
    return apiClient.ehs.post<Treatment>(`/incidents/${accidentId}/treatment`, data);
  },

  updateTreatmentAction: async (
    accidentId: string,
    actionId: string,
    data: { status?: string; completed_at?: string }
  ): Promise<ApiResponse<TreatmentAction>> => {
    return apiClient.ehs.put<TreatmentAction>(
      `/incidents/${accidentId}/treatment/actions/${actionId}`,
      data
    );
  },

  completeTreatment: async (accidentId: string): Promise<ApiResponse<Treatment>> => {
    return apiClient.ehs.post<Treatment>(`/incidents/${accidentId}/treatment/complete`, {});
  },

  createReview: async (
    accidentId: string,
    data: CreateReviewRequest
  ): Promise<ApiResponse<Review>> => {
    return apiClient.ehs.post<Review>(`/incidents/${accidentId}/review`, data);
  },

  closeAccident: async (id: string): Promise<ApiResponse<Accident>> => {
    return apiClient.ehs.post<Accident>(`/incidents/${id}/close`, {});
  },
};

export default accidentApi;
