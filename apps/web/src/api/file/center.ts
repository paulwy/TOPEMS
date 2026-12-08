import apiClient from '../client';
import type { ApiResponse } from '../client';
import { fileApi, type Attachment, type UploadOptions } from './index';

export interface FileInfo {
  id: string;
  name: string;
  original_filename: string;
  filename: string;
  size: number;
  mime_type: string;
  path: string;
  folder_id?: string;
  uploader_id: string;
  created_at: string;
  updated_at: string;
}

export interface FileListResult {
  files: FileInfo[];
  total: number;
  page: number;
  page_size: number;
}

export interface FileStats {
  total_count: number;
  total_size: number;
  by_type: Array<{ mime_type?: string; count: number; size: number }>;
}

export interface SharedFile extends FileInfo {
  permission: string;
}

export interface FilePermission {
  id: string;
  user_id: string;
  permission: string;
  created_at?: string;
}

export interface ExportManifest {
  files: Array<FileInfo & { download_url: string }>;
  missing_ids: string[];
  count: number;
}

export const fileCenterApi = {
  list: (params?: { page?: number; page_size?: number; search?: string; folder_id?: string }) =>
    apiClient.file.get<FileListResult>('/files', { params }),
  get: (id: string): Promise<ApiResponse<FileInfo>> => apiClient.file.get(`/files/${id}`),
  update: (
    id: string,
    data: { name?: string; folder_id?: string }
  ): Promise<ApiResponse<FileInfo>> => apiClient.file.put(`/files/${id}`, data),
  move: (id: string, folderId: string | null): Promise<ApiResponse<FileInfo>> =>
    apiClient.file.post(`/files/${id}/move`, { folder_id: folderId }),
  copy: (id: string, folderId: string | null): Promise<ApiResponse<FileInfo>> =>
    apiClient.file.post(`/files/${id}/copy`, { folder_id: folderId }),
  remove: (id: string): Promise<ApiResponse<null>> => apiClient.file.delete(`/files/${id}`),
  upload: <T = Attachment>(file: File, options?: UploadOptions): Promise<ApiResponse<T>> =>
    fileApi.upload<T>(file, options),
  download: (id: string): Promise<Blob> => fileApi.downloadAttachment(id),
  preview: (id: string): Promise<Blob> =>
    apiClient.file.get(`/preview/${id}`, { responseType: 'blob' }) as unknown as Promise<Blob>,
  stats: (): Promise<ApiResponse<FileStats>> => apiClient.file.get('/files/stats'),
  shared: (): Promise<ApiResponse<SharedFile[]>> => apiClient.file.get('/files/shared'),
  search: (keyword: string): Promise<ApiResponse<FileInfo[]>> =>
    apiClient.file.get('/files/search', { params: { search: keyword } }),
  listPermissions: (id: string): Promise<ApiResponse<FilePermission[]>> =>
    apiClient.file.get(`/files/${id}/permissions`),
  setPermission: (
    id: string,
    userId: string,
    permission: 'read' | 'write' | 'delete'
  ): Promise<ApiResponse<unknown>> =>
    apiClient.file.post(`/files/${id}/permissions`, { user_id: userId, permission }),
  exportManifest: (fileIds: string[]): Promise<ApiResponse<ExportManifest>> =>
    apiClient.file.post('/files/export', { file_ids: fileIds }),
};

export type { Attachment, UploadOptions };
