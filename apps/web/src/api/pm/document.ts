import { apiClient } from '../client';
import type { DocumentFolder } from './types';

export const documentApi = {
  list: async (projectId: string) => {
    return apiClient.pm.get(`/projects/${projectId}/documents`);
  },

  get: async (id: string) => {
    return apiClient.pm.get(`/documents/${id}`);
  },

  folders: async (projectId: string) => {
    return apiClient.pm.get<DocumentFolder[]>(`/projects/${projectId}/folders`);
  },

  createFolder: async (
    projectId: string,
    data: { parent_id?: string; folder_name: string; description?: string }
  ) => {
    return apiClient.pm.post(`/projects/${projectId}/folders`, {
      ...data,
      parent_id: data.parent_id || null,
    });
  },

  create: async (
    projectId: string,
    data: {
      document_code?: string;
      document_name: string;
      document_type: string;
      file_path: string;
      filesize: number;
      file_hash?: string;
      description?: string;
      tags?: string[];
      created_by?: string;
    }
  ) => {
    return apiClient.pm.post(`/projects/${projectId}/documents`, data);
  },

  update: async (
    id: string,
    data: {
      document_name?: string;
      document_type?: string;
      status?: string;
      description?: string;
      tags?: string[];
    }
  ) => {
    return apiClient.pm.put(`/documents/${id}`, data);
  },

  delete: async (id: string) => {
    return apiClient.pm.delete(`/documents/${id}`);
  },
};

export default documentApi;
