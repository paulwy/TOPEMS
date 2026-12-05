import apiClient from '../client';
import type { ApiResponse } from '../client';
import type {
  TrainingPlan,
  TrainingCourse,
  TrainingRecord,
  ListParams,
  PaginatedResult,
} from './types';
import { buildQueryString } from './types';

export const trainingPlanApi = {
  list: async (params?: ListParams): Promise<ApiResponse<PaginatedResult<TrainingPlan>>> => {
    const queryString = buildQueryString(params);
    return apiClient.hrm.get(`/training-plans${queryString}`);
  },

  get: async (id: string): Promise<ApiResponse<TrainingPlan>> => {
    return apiClient.hrm.get(`/training-plans/${id}`);
  },

  create: async (data: Partial<TrainingPlan>): Promise<ApiResponse<TrainingPlan>> => {
    return apiClient.hrm.post('/training-plans', data);
  },

  update: async (id: string, data: Partial<TrainingPlan>): Promise<ApiResponse<TrainingPlan>> => {
    return apiClient.hrm.put(`/training-plans/${id}`, data);
  },

  delete: async (id: string): Promise<ApiResponse<string>> => {
    return apiClient.hrm.delete(`/training-plans/${id}`);
  },

  activate: async (id: string): Promise<ApiResponse<TrainingPlan>> => {
    return apiClient.hrm.put(`/training-plans/${id}/activate`);
  },

  deactivate: async (id: string): Promise<ApiResponse<TrainingPlan>> => {
    return apiClient.hrm.put(`/training-plans/${id}/deactivate`);
  },
};

export const trainingCourseApi = {
  list: async (params?: ListParams): Promise<ApiResponse<PaginatedResult<TrainingCourse>>> => {
    const queryString = buildQueryString(params);
    return apiClient.hrm.get(`/training-courses${queryString}`);
  },

  get: async (id: string): Promise<ApiResponse<TrainingCourse>> => {
    return apiClient.hrm.get(`/training-courses/${id}`);
  },

  create: async (data: Partial<TrainingCourse>): Promise<ApiResponse<TrainingCourse>> => {
    return apiClient.hrm.post('/training-courses', data);
  },

  update: async (
    id: string,
    data: Partial<TrainingCourse>
  ): Promise<ApiResponse<TrainingCourse>> => {
    return apiClient.hrm.put(`/training-courses/${id}`, data);
  },

  delete: async (id: string): Promise<ApiResponse<string>> => {
    return apiClient.hrm.delete(`/training-courses/${id}`);
  },
};

export const trainingRecordApi = {
  list: async (params?: ListParams): Promise<ApiResponse<PaginatedResult<TrainingRecord>>> => {
    const queryString = buildQueryString(params);
    return apiClient.hrm.get(`/training-records${queryString}`);
  },

  get: async (id: string): Promise<ApiResponse<TrainingRecord>> => {
    return apiClient.hrm.get(`/training-records/${id}`);
  },

  create: async (data: Partial<TrainingRecord>): Promise<ApiResponse<TrainingRecord>> => {
    return apiClient.hrm.post('/training-records', data);
  },

  update: async (
    id: string,
    data: Partial<TrainingRecord>
  ): Promise<ApiResponse<TrainingRecord>> => {
    return apiClient.hrm.put(`/training-records/${id}`, data);
  },

  delete: async (id: string): Promise<ApiResponse<string>> => {
    return apiClient.hrm.delete(`/training-records/${id}`);
  },

  enroll: async (course_id: string, employee_id: string): Promise<ApiResponse<TrainingRecord>> => {
    // 后端 EnrollRequest 仅接收 employee_id；course_id 经 Path 传递，body 不冗余提交
    return apiClient.hrm.post(`/training-courses/${course_id}/enroll`, {
      employee_id,
    });
  },

  complete: async (
    id: string,
    data: Partial<TrainingRecord>
  ): Promise<ApiResponse<TrainingRecord>> => {
    return apiClient.hrm.put(`/training-records/${id}/complete`, data);
  },
};

export default trainingPlanApi;
