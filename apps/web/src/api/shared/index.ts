import apiClient from '../client';
import type { ApiResponse } from '../client';
import { attachmentApi } from '../file';
import type { Attachment, UploadOptions } from '../file';

// ============== Attachment API ==============
// A3（2026-11-30）：实现已归位到 api/file/（file 虚拟服务的唯一入口），这里只再导出，
// 保持 `import { attachmentApi, type Attachment } from '@/api/shared'` 的调用方不变。
export { attachmentApi };
export type { Attachment, UploadOptions };
// ============== Comment API ==============
export interface Comment {
  id: string;
  content: string;
  author_id: string;
  author_name: string;
  entity_type: string;
  entity_id: string;
  parentId?: string;
  replies?: Comment[];
  created_at: string;
  updated_at?: string;
}

export interface CreateCommentRequest {
  content: string;
  entity_type: string;
  entity_id: string;
  parentId?: string;
}

interface UpdateCommentRequest {
  content: string;
}

export const commentApi = {
  async list(entityType: string, entityId: string): Promise<ApiResponse<Comment[]>> {
    return apiClient.core.get(`/comments?entity_type=${entityType}&entity_id=${entityId}`);
  },

  async create(data: CreateCommentRequest): Promise<ApiResponse<Comment>> {
    return apiClient.core.post('/comments', data);
  },

  async update(id: string, data: UpdateCommentRequest): Promise<ApiResponse<Comment>> {
    return apiClient.core.put(`/comments/${id}`, data);
  },

  async delete(id: string): Promise<ApiResponse<string>> {
    return apiClient.core.delete(`/comments/${id}`);
  },
};

// ============== Favorite API ==============
export interface Favorite {
  id: string;
  entity_type: string;
  entity_id: string;
  entity_name: string;
  user_id: string;
  created_at: string;
}

interface AddFavoriteRequest {
  entity_type: string;
  entity_id: string;
  entity_name: string;
}

export const favoriteApi = {
  async list(): Promise<ApiResponse<Favorite[]>> {
    return apiClient.core.get('/favorites');
  },

  async add(data: AddFavoriteRequest): Promise<ApiResponse<Favorite>> {
    return apiClient.core.post('/favorites', data);
  },

  async remove(id: string): Promise<ApiResponse<string>> {
    return apiClient.core.delete(`/favorites/${id}`);
  },

  async check(entityType: string, entityId: string): Promise<ApiResponse<boolean>> {
    return apiClient.core.get(`/favorites/check?entity_type=${entityType}&entity_id=${entityId}`);
  },
};

// ============== Global Search API ==============
export interface SearchResult {
  id: string;
  type: string;
  title: string;
  description?: string;
  url: string;
  highlights?: string;
  score: number;
}

export interface SearchResponse {
  results: SearchResult[];
  total: number;
  page: number;
  page_size: number;
  aggregations?: Record<string, number>;
}

export const searchApi = {
  async search(
    query: string,
    params?: {
      types?: string[];
      page?: number;
      page_size?: number;
    }
  ): Promise<ApiResponse<SearchResponse>> {
    const searchParams = new URLSearchParams();
    // svc/search 真搜索参数为 keyword（S1：由 apiClient.core stub 改指 apiClient.search 真服务）
    searchParams.set('keyword', query);
    if (params?.page) searchParams.set('page', params.page.toString());
    if (params?.page_size) searchParams.set('page_size', params.page_size.toString());
    if (params?.types?.length) searchParams.set('modules', params.types.join(','));
    return apiClient.search.get(`?${searchParams.toString()}`);
  },

  async getSuggestions(query: string): Promise<ApiResponse<string[]>> {
    return apiClient.search.get(`/suggestions?q=${encodeURIComponent(query)}`);
  },

  async getRecentSearches(): Promise<ApiResponse<string[]>> {
    return apiClient.search.get('/recent');
  },

  async clearRecentSearches(): Promise<ApiResponse<string>> {
    return apiClient.search.delete('/recent');
  },
};

// ============== Export all ==============
const sharedApi = {
  attachment: attachmentApi,
  comment: commentApi,
  favorite: favoriteApi,
  search: searchApi,
};

export default sharedApi;
