import { describe, it, expect, vi, beforeEach } from 'vitest';
import type { CreateCoreDocRequest, UpdateCoreDocRequest } from '../index';

vi.mock('../../client', () => {
  const mockDocClient = {
    get: vi.fn(),
    post: vi.fn(),
    put: vi.fn(),
    delete: vi.fn(),
  };
  return {
    apiClient: { doc: mockDocClient },
    default: { doc: mockDocClient },
  };
});

describe('docApi 正文文档写链路封装', () => {
  beforeEach(() => {
    vi.clearAllMocks();
  });

  it('createDocument 应 POST /documents 并携带正文文档请求体', async () => {
    const { docApi } = await import('../index');
    const request: CreateCoreDocRequest = {
      title: '新文档',
      folder_id: 'fld-001',
      content: '# 正文',
      content_type: 'text/html',
      status: 'draft',
      tags: ['手册'],
      description: '文档说明',
    };

    await docApi.createDocument(request);

    const { apiClient } = await import('../../client');
    expect(apiClient.doc.post).toHaveBeenCalledWith('/documents', request);
  });

  it('updateDocument 应 PUT /documents/:id 并携带变更字段', async () => {
    const { docApi } = await import('../index');
    const request: UpdateCoreDocRequest = {
      title: '改标题',
      tags: ['已更新'],
    };

    await docApi.updateDocument('doc-001', request);

    const { apiClient } = await import('../../client');
    expect(apiClient.doc.put).toHaveBeenCalledWith('/documents/doc-001', request);
  });
});
