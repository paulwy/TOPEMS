import apiClient, { downloadBlob } from '../client';
import { fileApi } from '../file';
import type { ApiResponse } from '../client';
import config from '../../config/runtime';

import { docWorkspaceApi } from './workspace';
import type {
  DocWorkspace,
  CreateWorkspaceRequest,
  UpdateWorkspaceRequest,
  DocTreeNode,
  MoveItemsRequest,
  CopyItemsRequest,
  TrashItem,
  WorkspaceStats,
} from './workspace';

import { docCollaborationApi } from './collaboration';
import type {
  CollaboratorPermission,
  Collaborator,
  AddCollaboratorRequest,
  UpdateCollaboratorRequest,
  Comment,
  CreateCommentRequest,
  ActivityRecord,
  ShareLink,
  CreateShareLinkRequest,
} from './collaboration';

import { docVersionApi } from './versionControl';
import type {
  DocumentStatus,
  DocumentVersion,
  CreateVersionRequest as CreateDocVersionRequest,
  UpdateVersionRequest as UpdateDocVersionRequest,
  DocumentDiff,
  DocumentLock,
} from './versionControl';

export interface FileMetadata {
  id: string;
  name: string;
  folder_id: string | null;
  size: number;
  content_type: string;
  created_at: string;
  updated_at: string;
  created_by: string;
  version?: number;
}

/**
 * 文档版本记录：字段与 unified-core `public.core_doc_document_versions` 一一对应。
 * 版本表没有文件大小/下载地址概念，正文以 `content` 快照返回。
 */
export interface FileVersion {
  id: string;
  document_id: string;
  version: number;
  content: string;
  summary: string | null;
  created_by: string;
  created_at: string;
}

interface FileListResponse {
  files?: FileMetadata[];
  items?: FileMetadata[];
  total: number;
  page: number;
  page_size: number;
}

/**
 * 正文文档：字段对齐 unified-core `Document`（public.core_doc_documents）。
 * 与 {@link FileMetadata}（文件元数据/上传场景）区分，供知识库正文文档读写使用。
 */
export interface CoreDocDocument {
  id: string;
  title: string;
  folder_id: string | null;
  template_id: string | null;
  content: string | null;
  content_type: string | null;
  status: string | null;
  version: number | null;
  tags: string[] | null;
  description: string | null;
  file_name: string | null;
  file_size: number | null;
  created_by: string | null;
  created_at: string | null;
  updated_at: string | null;
}

/** 对齐后端 CreateDocumentRequest（title 必填）。 */
export interface CreateCoreDocRequest {
  title: string;
  folder_id?: string | null;
  template_id?: string | null;
  content?: string | null;
  content_type?: string | null;
  status?: string | null;
  tags?: string[];
  description?: string | null;
}

/** 对齐后端 UpdateDocumentRequest（全部可选，仅提交需变更字段）。 */
export interface UpdateCoreDocRequest {
  title?: string;
  folder_id?: string | null;
  content?: string | null;
  tags?: string[];
  description?: string | null;
}

export interface Folder {
  id: string;
  name: string;
  parentId: string | null;
  created_at: string;
  updated_at: string;
  created_by: string;
}

interface ListFoldersData {
  folders?: Folder[];
  items?: Folder[];
  total: number;
  page: number;
  page_size: number;
}

interface CreateFolderRequest {
  name: string;
  parentId?: string;
}

export interface DocDashboardStats {
  total_documents: number;
  published_documents: number;
  draft_documents: number;
  archived_documents: number;
  total_folders: number;
  total_templates: number;
  active_templates: number;
  this_month_created: number;
  this_month_updated: number;
}

export const docApi = {
  // ==================== 核心 CRUD ====================

  list: async (folderId?: string): Promise<ApiResponse<FileListResponse>> => {
    const params = folderId ? { folder_id: folderId } : {};
    return apiClient.doc.get<FileListResponse>('/documents', { params });
  },

  get: async (id: string): Promise<ApiResponse<FileMetadata>> => {
    return apiClient.doc.get<FileMetadata>(`/documents/${id}`);
  },

  upload: async (file: File, folderId?: string): Promise<ApiResponse<FileMetadata>> => {
    // A3（2026-11-30）：上传归 api/file/ 统一承接，不再在这里自己拼 FormData 直调 apiClient.file
    return fileApi.upload<FileMetadata>(file, { folder_id: folderId });
  },

  download: async (id: string): Promise<Blob> => {
    return downloadBlob(config.services.file, `/download/${id}`);
  },

  preview: async (id: string): Promise<string> => {
    return `${config.services.file}/files/${id}/preview`;
  },

  delete: async (id: string): Promise<ApiResponse<void>> => {
    return apiClient.doc.delete<void>(`/documents/${id}`);
  },

  createDocument: async (request: CreateCoreDocRequest): Promise<ApiResponse<CoreDocDocument>> => {
    return apiClient.doc.post<CoreDocDocument>('/documents', request);
  },

  updateDocument: async (
    id: string,
    request: UpdateCoreDocRequest
  ): Promise<ApiResponse<CoreDocDocument | null>> => {
    return apiClient.doc.put<CoreDocDocument | null>(`/documents/${id}`, request);
  },

  // ==================== 文件夹 ====================

  listFolders: async (parentId?: string): Promise<ApiResponse<ListFoldersData>> => {
    const params = parentId ? { parentId } : {};
    return apiClient.doc.get<ListFoldersData>('/folders', { params });
  },

  createFolder: async (request: CreateFolderRequest): Promise<ApiResponse<Folder>> => {
    return apiClient.doc.post<Folder>('/folders', request);
  },

  getFolder: async (id: string): Promise<ApiResponse<Folder>> => {
    return apiClient.doc.get<Folder>(`/folders/${id}`);
  },

  updateFolder: async (id: string, request: CreateFolderRequest): Promise<ApiResponse<Folder>> => {
    return apiClient.doc.put<Folder>(`/folders/${id}`, request);
  },

  deleteFolder: async (id: string): Promise<ApiResponse<void>> => {
    return apiClient.doc.delete<void>(`/folders/${id}`);
  },

  // ==================== 版本（兼容保留） ====================

  getVersions: async (fileId: string): Promise<ApiResponse<FileVersion[]>> => {
    return apiClient.doc.get<FileVersion[]>(`/documents/${fileId}/versions`);
  },

  getVersion: async (fileId: string, version: number): Promise<ApiResponse<FileVersion>> => {
    return apiClient.doc.get<FileVersion>(`/documents/${fileId}/versions/${version}`);
  },

  restoreVersion: async (fileId: string, version: number): Promise<ApiResponse<FileMetadata>> => {
    return apiClient.doc.post<FileMetadata>(`/documents/${fileId}/versions/${version}/restore`);
  },

  // ==================== 子域：工作区 ====================

  workspaces: docWorkspaceApi,

  // ==================== 子域：协作 ====================

  collaboration: docCollaborationApi,

  // ==================== 子域：版本控制 ====================

  versionControl: docVersionApi,

  // ==================== 顶层快捷方法 ====================

  // 工作区快捷方法
  listWorkspaces: docWorkspaceApi.listWorkspaces,
  createWorkspace: docWorkspaceApi.createWorkspace,
  getWorkspaceTree: docWorkspaceApi.getWorkspaceTree,
  moveItems: docWorkspaceApi.moveItems,
  emptyTrash: docWorkspaceApi.emptyTrash,
  searchWorkspace: docWorkspaceApi.searchWorkspace,

  // 协作快捷方法
  addCollaborators: docCollaborationApi.addCollaborators,
  listComments: docCollaborationApi.listComments,
  createComment: docCollaborationApi.createComment,
  createShareLink: docCollaborationApi.createShareLink,
  listActivities: docCollaborationApi.listActivities,

  // 版本控制快捷方法
  listDocVersions: docVersionApi.listVersions,
  createDocVersion: docVersionApi.createVersion,
  publishVersion: docVersionApi.publishVersion,
  getDiff: docVersionApi.getDiff,
  acquireLock: docVersionApi.acquireLock,
  releaseLock: docVersionApi.releaseLock,

  // ==================== 仪表盘 ====================

  health: async (): Promise<ApiResponse<string>> => {
    return apiClient.doc.get<string>('/health');
  },

  getDashboard: async (): Promise<ApiResponse<DocDashboardStats>> => {
    return apiClient.doc.get<DocDashboardStats>('/dashboard');
  },
};

// ==================== 类型导出 ====================

export type {
  DocWorkspace,
  CreateWorkspaceRequest,
  UpdateWorkspaceRequest,
  DocTreeNode,
  MoveItemsRequest,
  CopyItemsRequest,
  TrashItem,
  WorkspaceStats,
  CollaboratorPermission,
  Collaborator,
  AddCollaboratorRequest,
  UpdateCollaboratorRequest,
  Comment,
  CreateCommentRequest,
  ActivityRecord,
  ShareLink,
  CreateShareLinkRequest,
  DocumentStatus,
  DocumentVersion,
  CreateDocVersionRequest,
  UpdateDocVersionRequest,
  DocumentDiff,
  DocumentLock,
};

export default docApi;
