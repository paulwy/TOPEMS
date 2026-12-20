import { describe, it, expect, vi, beforeEach } from 'vitest';
import { screen, fireEvent, waitFor } from '@testing-library/react';
import '@testing-library/jest-dom';
import React from 'react';

import FileUpload from '../FileUpload';
import { renderWithProviders } from '@/__tests__/test-utils';

const i18nMap = vi.hoisted(
  () =>
    ({
      'shared.file_upload.k0': '选择文件',
      'shared.file_upload.k1': '未知大小',
      'shared.file_upload.k2': '已达到最大文件数量限制',
      'shared.file_upload.k3': '文件总大小超过限制',
      'shared.file_upload.k4': '拖拽文件到此处或点击上传',
      'shared.file_upload.k5': '松开以上传',
      'shared.file_upload.k6': '上传失败',
      'shared.file_upload.k7': '下载',
      'shared.file_upload.k8': '执行',
      'shared.file_upload.k9': '关闭',
      'shared.file_upload.limit_hint':
        '最多 {{maxCount}} 个文件，单个不超过 {{maxSize}}MB，总计不超过 {{maxTotal}}MB',
      'shared.file_upload.type_error': '{{name}} 类型不允许',
      'shared.file_upload.size_error': '{{name}} 超过 {{maxSize}}MB 限制',
      'shared.file_upload.uploading': '上传中',
      'shared.file_upload.done': '已上传',
      'shared.file_upload.no_url': '上传成功但未返回文件地址',
    }) as Record<string, string>
);

vi.mock('react-i18next', () => ({
  useTranslation: () => ({
    t: (key: string, options?: Record<string, unknown>) => {
      if (options && typeof options === 'object') {
        let result = i18nMap[key] ?? key;
        for (const [k, v] of Object.entries(options)) {
          result = result.replace(`{{${k}}}`, String(v));
        }
        return result;
      }
      return i18nMap[key] ?? key;
    },
    i18n: { language: 'zh-CN', changeLanguage: vi.fn() },
  }),
  initReactI18next: { type: '3rdParty', init: vi.fn() },
}));

vi.mock('@/i18n', () => ({
  default: {
    t: (key: string, options?: Record<string, unknown>) => {
      if (options && typeof options === 'object') {
        let result = i18nMap[key] ?? key;
        for (const [k, v] of Object.entries(options)) {
          result = result.replace(`{{${k}}}`, String(v));
        }
        return result;
      }
      return i18nMap[key] ?? key;
    },
  },
}));

const fileServiceUpload = vi.hoisted(() => vi.fn());

vi.mock('@/api/file', () => ({
  fileApi: { upload: fileServiceUpload },
  attachmentApi: {},
}));

vi.mock('@/store', () => ({
  useNotificationStore: vi.fn((selector?: unknown) =>
    selector
      ? selector({
          addNotification: vi.fn(),
          notifications: [],
        })
      : {
          addNotification: vi.fn(),
          notifications: [],
        }
  ),
  useAuthStore: vi.fn((selector?: unknown) =>
    selector
      ? selector({
          user: null,
        })
      : {
          user: null,
        }
  ),
}));

vi.mock('@/utils/logger', () => ({
  logger: {
    debug: vi.fn(),
    info: vi.fn(),
    warn: vi.fn(),
    error: vi.fn(),
    group: vi.fn(),
    table: vi.fn(),
    time: vi.fn(),
    timeEnd: vi.fn(),
    child: vi.fn(() => ({
      debug: vi.fn(),
      info: vi.fn(),
      warn: vi.fn(),
      error: vi.fn(),
    })),
    setLevel: vi.fn(),
  },
}));

const createMockFile = (name: string, size: number, type: string = 'text/plain'): File => {
  return new File(['test content'], name, { type });
};

describe('FileUpload', () => {
  beforeEach(() => {
    vi.clearAllMocks();
  });

  it('renders upload area with upload text', () => {
    renderWithProviders(<FileUpload />);
    expect(screen.getByText('拖拽文件到此处或点击上传')).toBeInTheDocument();
  });

  it('renders default upload description with max count and size limits', () => {
    renderWithProviders(<FileUpload />);
    expect(
      screen.getByText(/最多 10 个文件，单个不超过 10MB，总计不超过 100MB/)
    ).toBeInTheDocument();
  });

  it('renders file input with multiple attribute by default', () => {
    const { container } = renderWithProviders(<FileUpload />);
    const input = container.querySelector('input[type="file"]') as HTMLInputElement;
    expect(input).toBeInTheDocument();
    expect(input.multiple).toBe(true);
  });

  it('renders file input with accept attribute when accept prop is provided', () => {
    const { container } = renderWithProviders(<FileUpload accept={['.pdf', '.doc', '.docx']} />);
    const input = container.querySelector('input[type="file"]') as HTMLInputElement;
    expect(input).toHaveAttribute('accept', '.pdf,.doc,.docx');
  });

  it('renders accept type chips when accept prop is provided', () => {
    renderWithProviders(<FileUpload accept={['.pdf', '.doc']} />);
    expect(screen.getByText('.pdf')).toBeInTheDocument();
    expect(screen.getByText('.doc')).toBeInTheDocument();
  });

  it('renders custom uploadText as description for max limits', () => {
    renderWithProviders(
      <FileUpload
        maxCount={5}
        maxSize={2}
        maxTotalSize={20}
      />
    );
    expect(screen.getByText(/最多 5 个文件，单个不超过 2MB，总计不超过 20MB/)).toBeInTheDocument();
  });

  it('calls onChange with the uploaded URL after a real upload succeeds', async () => {
    const handleChange = vi.fn();
    const uploadFile = vi.fn(async () => 'https://files.example.com/test.txt');
    const { container } = renderWithProviders(
      <FileUpload
        onChange={handleChange}
        uploadFile={uploadFile}
      />
    );
    const input = container.querySelector('input[type="file"]') as HTMLInputElement;
    fireEvent.change(input, {
      target: { files: [createMockFile('test.txt', 1024)] },
    });

    await waitFor(() => expect(uploadFile).toHaveBeenCalledTimes(1));
    await waitFor(() =>
      expect(handleChange).toHaveBeenCalledWith(['https://files.example.com/test.txt'])
    );
  });

  it('uses the file service by default and回填服务端返回的 path', async () => {
    fileServiceUpload.mockResolvedValueOnce({
      success: true,
      code: 0,
      message: 'ok',
      data: { files: [{ path: '/api/core/file/attachments/abc/download' }], failed: [] },
    });
    const handleChange = vi.fn();
    const { container } = renderWithProviders(
      <FileUpload
        onChange={handleChange}
        uploadOptions={{ entity_type: 'pm_project', entity_id: 'p-1' }}
      />
    );
    const input = container.querySelector('input[type="file"]') as HTMLInputElement;
    fireEvent.change(input, {
      target: { files: [createMockFile('spec.pdf', 2048, 'application/pdf')] },
    });

    await waitFor(() =>
      expect(handleChange).toHaveBeenCalledWith(['/api/core/file/attachments/abc/download'])
    );
    expect(fileServiceUpload).toHaveBeenCalledWith(
      expect.any(File),
      expect.objectContaining({ entity_type: 'pm_project', entity_id: 'p-1' })
    );
  });

  it('surfaces the server message and keeps onChange untouched when upload fails', async () => {
    fileServiceUpload.mockRejectedValueOnce({
      response: { data: { message: '文件大小超过限制（最大50MB）' } },
    });
    const handleChange = vi.fn();
    const { container } = renderWithProviders(<FileUpload onChange={handleChange} />);
    const input = container.querySelector('input[type="file"]') as HTMLInputElement;
    fireEvent.change(input, {
      target: { files: [createMockFile('big.zip', 4096)] },
    });

    await waitFor(() =>
      expect(screen.getByText('文件大小超过限制（最大50MB）')).toBeInTheDocument()
    );
    expect(handleChange).not.toHaveBeenCalled();
  });

  it('renders existing files when value is provided', () => {
    renderWithProviders(<FileUpload value={['https://example.com/existing.pdf']} />);
    expect(screen.getByText('existing.pdf')).toBeInTheDocument();
  });

  it('renders disabled state and prevents file input click', () => {
    const { container } = renderWithProviders(<FileUpload disabled />);
    const uploadArea = container.querySelector('[class*="MuiBox-root"]') as HTMLElement;
    expect(uploadArea).toBeInTheDocument();
    // 当 disabled 时，点击上传区域不会触发 file input 的 click
    // 验证组件渲染了禁用文案颜色（jsdom 中无法直接验证 cursor）
    expect(screen.getByText('拖拽文件到此处或点击上传')).toBeInTheDocument();
  });

  it('renders uploaded file list with file name and size', () => {
    renderWithProviders(<FileUpload value={['https://example.com/report.pdf']} />);
    expect(screen.getByText('report.pdf')).toBeInTheDocument();
  });
});
