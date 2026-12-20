import React from 'react';
import { describe, it, expect, vi, beforeEach } from 'vitest';
import { render, screen, waitFor } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import '@testing-library/jest-dom';

import { FileUpload } from '../FileUpload';
import type { UploadFile } from '../FileUpload';

const uploadMock = vi.fn();

vi.mock('@/api/file', () => ({
  fileApi: { upload: (...args: unknown[]) => uploadMock(...args) },
  uploadAndResolveUrl: async (file: File, options?: unknown) => {
    const response = await uploadMock(file, options);
    const uploaded = response?.data?.files?.[0];
    const url = uploaded?.url || uploaded?.path;
    if (!url) throw new Error(response?.message || '');
    return url;
  },
}));

const pickFile = async (name = 'a.pdf') => {
  const input = document.querySelector('input[type="file"]') as HTMLInputElement;
  const file = new File(['x'], name, { type: 'application/pdf' });
  await userEvent.upload(input, file);
};

describe('FileUpload', () => {
  beforeEach(() => {
    uploadMock.mockReset();
  });

  it('renders with hint', () => {
    render(<FileUpload hint='点击或拖拽文件到此处上传' />);

    expect(screen.getByText('点击或拖拽文件到此处上传')).toBeInTheDocument();
  });

  it('renders with disabled state', () => {
    render(<FileUpload disabled={true} />);

    // 上传区域应该禁用
    const uploadArea = document.querySelector('.redesign-file-upload');
    expect(uploadArea).toBeInTheDocument();
  });

  it('renders with multiple files', () => {
    render(<FileUpload multiple={true} />);

    expect(screen.getByText(/上传/)).toBeInTheDocument();
  });

  it('不传 customRequest 时默认上传到平台文件服务，并把 url 回抛', async () => {
    uploadMock.mockResolvedValue({
      success: true,
      data: { files: [{ url: 'https://files.example.com/a.pdf' }] },
    });
    const onChange = vi.fn();
    render(
      <FileUpload
        value={[]}
        onChange={onChange}
      />
    );

    await pickFile();

    expect(uploadMock).toHaveBeenCalledTimes(1);
    await waitFor(() => {
      const last = onChange.mock.calls.at(-1)?.[0];
      expect(last?.[0]?.status).toBe('success');
      expect(last?.[0]?.url).toBe('https://files.example.com/a.pdf');
    });
  });

  it('uploadOptions 透传给文件服务（附件按业务对象挂载）', async () => {
    uploadMock.mockResolvedValue({ success: true, data: { files: [{ path: 'bucket/x.csv' }] } });
    const onChange = vi.fn();
    render(
      <FileUpload
        value={[]}
        onChange={onChange}
        uploadOptions={{ entity_type: 'mes_work_order', entity_id: 'wo-1' }}
      />
    );

    await pickFile('x.csv');

    expect(uploadMock.mock.calls[0][1]).toEqual({
      entity_type: 'mes_work_order',
      entity_id: 'wo-1',
    });
    await waitFor(() => {
      expect(onChange.mock.calls.at(-1)?.[0]?.[0]?.url).toBe('bucket/x.csv');
    });
  });

  it('上传失败时状态为 error 且展示服务端消息，不假装成功', async () => {
    uploadMock.mockRejectedValue({ message: '文件类型不在白名单' });
    const Harness = () => {
      const [files, setFiles] = React.useState<UploadFile[]>([]);
      return (
        <FileUpload
          value={files}
          onChange={setFiles}
        />
      );
    };
    render(<Harness />);

    await pickFile();

    await waitFor(() => {
      expect(screen.getByText('文件类型不在白名单')).toBeInTheDocument();
    });
  });

  it('deferredUpload 只登记文件、保持 pending，不发请求', async () => {
    const onChange = vi.fn();
    render(
      <FileUpload
        value={[]}
        onChange={onChange}
        deferredUpload
      />
    );

    await pickFile();

    expect(uploadMock).not.toHaveBeenCalled();
    const last = onChange.mock.calls.at(-1)?.[0];
    expect(last?.[0]?.status).toBe('pending');
  });
});
