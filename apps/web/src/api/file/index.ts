import apiClient from '../client';
import type { ApiResponse } from '../client';

/**
 * 文件/附件客户端（`file` 虚拟服务）
 *
 * 基址来自 `runtime.ts` 的 `file` 键（默认 `/api/core/file`，可被 `VITE_FILE_SERVICE_URL`
 * 覆盖）——它是 unified-core 暴露的虚拟子服务，不是独立后端域，所以在门禁
 * `check-api-domain-uniqueness` 的 ALLOWLIST 里登记，而不是硬塞进某个业务目录。
 *
 * 历史（A3，2026-11-30）：附件五连（上传/列表/详情/删除/下载）原先写在
 * `api/shared/index.ts` 里直接调 `apiClient.file`，文档上传也各自直调。
 * 直连让 `file` 服务出现"第二个入口"，P1-4 的"一个后端服务 = 一个 api 目录"归一不彻底。
 * 现在全部收在这里，`api/shared` 只做再导出保持调用方不变。
 */

export interface Attachment {
  id: string;
  file_name: string;
  file_size: number;
  file_type: string;
  file_url: string;
  uploaded_by: string;
  uploaded_at: string;
  entity_type?: string;
  entity_id?: string;
}

export interface UploadOptions {
  /** 归属业务对象（附件按对象挂载） */
  entity_type?: string;
  entity_id?: string;
  /** 归属目录（文档中心上传） */
  folder_id?: string;
}

export interface AttachmentListParams {
  entity_type?: string;
  entity_id?: string;
}

/** 上传响应里的文件引用（不同场景字段名有 url / path 两种） */
export interface UploadedFileRef {
  url?: string;
  path?: string;
}

/**
 * 上传单个文件并解析出可持久化的地址：优先 `url`，回落 `path`。
 *
 * 用于所有「表单要存一个地址」的场景——不要再把 `URL.createObjectURL(file)`
 * 或空 Blob 的地址写进业务字段（那是浏览器会话内死链）。
 * 解析不出地址时抛错，让调用方按失败处理，而不是静默落一个空字符串。
 */
export async function uploadAndResolveUrl(
  file: File,
  options: UploadOptions = {}
): Promise<string> {
  const response = await fileApi.upload<{ files?: UploadedFileRef[] }>(file, options);
  const uploaded = response.data?.files?.[0];
  const url = uploaded?.url || uploaded?.path;
  if (!url) {
    throw new Error(response.message || '');
  }
  return url;
}

export const fileApi = {
  /**
   * 上传。返回值形状取决于调用场景（业务附件是 `Attachment`，文档中心是
   * `FileMetadata`），所以返回类型用泛型交给调用方声明，而不是这里硬绑一种。
   */
  async upload<T = Attachment>(file: File, options: UploadOptions = {}): Promise<ApiResponse<T>> {
    const formData = new FormData();
    formData.append('file', file);
    if (options.entity_type) formData.append('entity_type', options.entity_type);
    if (options.entity_id) formData.append('entity_id', options.entity_id);
    if (options.folder_id) formData.append('folder_id', options.folder_id);

    return apiClient.file.post<T>('/upload', formData, {
      headers: { 'Content-Type': 'multipart/form-data' },
    });
  },

  async listAttachments(params?: AttachmentListParams): Promise<ApiResponse<Attachment[]>> {
    const searchParams = new URLSearchParams();
    if (params?.entity_type) searchParams.set('entity_type', params.entity_type);
    if (params?.entity_id) searchParams.set('entity_id', params.entity_id);
    const queryString = searchParams.toString();
    return apiClient.file.get(`/attachments${queryString ? `?${queryString}` : ''}`);
  },

  async getAttachment(id: string): Promise<ApiResponse<Attachment>> {
    return apiClient.file.get(`/attachments/${id}`);
  },

  async deleteAttachment(id: string): Promise<ApiResponse<string>> {
    return apiClient.file.delete(`/attachments/${id}`);
  },

  async downloadAttachment(id: string): Promise<Blob> {
    const response = await apiClient.file.get(`/attachments/${id}/download`, {
      responseType: 'blob',
    });
    return response as unknown as Blob;
  },
};

/**
 * 业务附件视图：`attachmentApi.upload(file, entityType, entityId)` 是历史签名，
 * 页面（AttachmentsPage 等）按位置参数调用，这里保留薄适配，不再各自拼 FormData。
 */
export const attachmentApi = {
  upload: (file: File, entityType?: string, entityId?: string) =>
    fileApi.upload<Attachment>(file, { entity_type: entityType, entity_id: entityId }),
  list: (params?: AttachmentListParams) => fileApi.listAttachments(params),
  get: (id: string) => fileApi.getAttachment(id),
  delete: (id: string) => fileApi.deleteAttachment(id),
  download: (id: string) => fileApi.downloadAttachment(id),
};

export default fileApi;
