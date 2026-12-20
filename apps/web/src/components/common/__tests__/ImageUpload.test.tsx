import { describe, it, expect, vi, beforeEach, beforeAll } from 'vitest';
import { screen, fireEvent, waitFor } from '@testing-library/react';
import '@testing-library/jest-dom';
import React from 'react';

import ImageUpload from '../ImageUpload';
import { renderWithProviders } from '@/__tests__/test-utils';

const i18nMap = vi.hoisted(
  () =>
    ({
      'shared.image_upload.k0': '拖拽图片或点击上传',
      'shared.image_upload.k1': '松开以上传',
      'shared.image_upload.k4': '删除',
      'shared.image_upload.k5': '关闭',
      'shared.image_upload.k7': '旋转',
      'shared.image_upload.k9': '取消',
      'shared.image_upload.preview': '预览',
      'shared.image_upload.crop': '裁剪',
      'shared.image_upload.confirm_crop': '确认裁剪',
      'shared.image_upload.zoom': '缩放',
      'shared.image_upload.rotate': '旋转角度',
      'shared.image_upload.limit_hint': '最多 {{maxCount}} 张，单张不超过 {{maxSize}}MB',
      'shared.image_upload.uploading': '上传中',
      'shared.image_upload.failed': '上传失败',
      'shared.image_upload.upload_failed': '图片上传失败',
      'shared.image_upload.no_url': '上传成功但未返回图片地址',
      'shared.image_upload.crop_failed': '裁剪失败',
      'shared.image_upload.crop_blocked': '无法裁剪外部图片',
      'shared.image_upload.type_error': '{{name}} 不是图片类型',
      'shared.image_upload.size_error': '{{name}} 超过 {{maxSize}}MB 限制',
    }) as Record<string, string>
);

vi.mock('@/i18n', () => ({
  default: {
    t: (key: string, options?: Record<string, unknown>) => {
      let result = i18nMap[key] ?? key;
      if (options && typeof options === 'object') {
        for (const [k, v] of Object.entries(options)) {
          result = result.replace(`{{${k}}}`, String(v));
        }
      }
      return result;
    },
  },
}));

const fileServiceUpload = vi.hoisted(() => vi.fn());

vi.mock('@/api/file', () => ({
  fileApi: { upload: fileServiceUpload },
  attachmentApi: {},
}));

vi.mock('@/utils/logger', () => ({
  logger: {
    debug: vi.fn(),
    info: vi.fn(),
    warn: vi.fn(),
    error: vi.fn(),
  },
}));

/** 文件选择用：jsdom 的 File 构造即可 */
const createImage = (name = 'pic.png'): File => new File(['binary'], name, { type: 'image/png' });

/** 画布被裁剪时会被真正调用，这里给一个可断言的 2D 上下文替身 */
const contextStub = {
  fillStyle: '',
  fillRect: vi.fn(),
  translate: vi.fn(),
  scale: vi.fn(),
  rotate: vi.fn(),
  drawImage: vi.fn(),
};

let objectUrlSeed = 0;

beforeAll(() => {
  if (!URL.createObjectURL) {
    URL.createObjectURL = vi.fn(() => `blob:preview-${++objectUrlSeed}`);
  }
  if (!URL.revokeObjectURL) {
    URL.revokeObjectURL = vi.fn();
  }
  // jsdom 不实现 canvas 2D 与 toBlob，给最小实现
  HTMLCanvasElement.prototype.getContext = vi.fn(
    () => contextStub
  ) as unknown as HTMLCanvasElement['getContext'];
  HTMLCanvasElement.prototype.toBlob = function toBlob(callback: BlobCallback) {
    callback(new Blob(['cropped'], { type: 'image/jpeg' }));
  } as HTMLCanvasElement['toBlob'];

  // 组件用 document.createElement('img') 载入原图，jsdom 不会真的去解码图片，
  // 这里在原型上让 src 赋值异步触发 onload 并给出原始尺寸
  let imageSrc = '';
  Object.defineProperty(HTMLImageElement.prototype, 'src', {
    configurable: true,
    get: () => imageSrc,
    set(this: HTMLImageElement, value: string) {
      imageSrc = value;
      setTimeout(() => this.onload?.(new Event('load')), 0);
    },
  });
  Object.defineProperty(HTMLImageElement.prototype, 'naturalWidth', {
    configurable: true,
    get: () => 800,
  });
  Object.defineProperty(HTMLImageElement.prototype, 'naturalHeight', {
    configurable: true,
    get: () => 600,
  });
});

describe('ImageUpload', () => {
  beforeEach(() => {
    vi.clearAllMocks();
  });

  it('上传成功后只把服务端地址回抛给表单，不回抛本地 blob', async () => {
    const onChange = vi.fn();
    const uploadFile = vi.fn(async () => 'https://cdn.example.com/pic.png');
    const { container } = renderWithProviders(
      <ImageUpload
        onChange={onChange}
        uploadFile={uploadFile}
      />
    );

    const input = container.querySelector('input[type="file"]') as HTMLInputElement;
    fireEvent.change(input, { target: { files: [createImage()] } });

    await waitFor(() => expect(onChange).toHaveBeenCalledWith(['https://cdn.example.com/pic.png']));
    const emitted = onChange.mock.calls.flat(2) as string[];
    expect(emitted.every((value) => !value.startsWith('blob:'))).toBe(true);
  });

  it('上传失败时展示服务端原因，且不把任何地址写进表单', async () => {
    const onChange = vi.fn();
    const uploadFile = vi.fn(async () => {
      throw Object.assign(new Error('request failed'), {
        response: { data: { message: '存储空间不足' } },
      });
    });
    const { container } = renderWithProviders(
      <ImageUpload
        onChange={onChange}
        uploadFile={uploadFile}
      />
    );

    const input = container.querySelector('input[type="file"]') as HTMLInputElement;
    fireEvent.change(input, { target: { files: [createImage()] } });

    await waitFor(() => expect(screen.getByText('上传失败')).toBeInTheDocument());
    expect(screen.getByText('上传失败').closest('[title]')).toHaveAttribute(
      'title',
      '存储空间不足'
    );
    expect(onChange).not.toHaveBeenCalled();
  });

  it('确认裁剪后用裁出的新图重新上传并替换原地址', async () => {
    const onChange = vi.fn();
    const uploadFile = vi.fn(async () => 'https://cdn.example.com/cropped.jpg');
    renderWithProviders(
      <ImageUpload
        value={['https://cdn.example.com/original.png']}
        onChange={onChange}
        uploadFile={uploadFile}
        cropAspect={1}
      />
    );

    fireEvent.click(screen.getByLabelText('裁剪'));
    expect(await screen.findByText('确认裁剪')).toBeInTheDocument();
    fireEvent.click(screen.getByText('确认裁剪'));

    await waitFor(() => expect(uploadFile).toHaveBeenCalledTimes(1));
    const croppedFile = uploadFile.mock.calls[0]?.[0] as unknown as File;
    expect(croppedFile.name.startsWith('cropped-')).toBe(true);
    expect(contextStub.drawImage).toHaveBeenCalled();
    await waitFor(() =>
      expect(onChange).toHaveBeenCalledWith(['https://cdn.example.com/cropped.jpg'])
    );
  });

  it('默认走文件服务上传，并回填服务端返回的 path', async () => {
    fileServiceUpload.mockResolvedValueOnce({
      success: true,
      code: 0,
      message: 'ok',
      data: { files: [{ path: '/api/core/file/attachments/img-1/download' }], failed: [] },
    });
    const onChange = vi.fn();
    const { container } = renderWithProviders(
      <ImageUpload
        onChange={onChange}
        uploadOptions={{ entity_type: 'pm_project', entity_id: 'p-1' }}
      />
    );

    const input = container.querySelector('input[type="file"]') as HTMLInputElement;
    fireEvent.change(input, { target: { files: [createImage()] } });

    await waitFor(() =>
      expect(onChange).toHaveBeenCalledWith(['/api/core/file/attachments/img-1/download'])
    );
    expect(fileServiceUpload).toHaveBeenCalledWith(
      expect.any(File),
      expect.objectContaining({ entity_type: 'pm_project', entity_id: 'p-1' })
    );
  });

  it('已有图片按 value 渲染，且不会因为重复渲染再次回抛', () => {
    const onChange = vi.fn();
    const { container } = renderWithProviders(
      <ImageUpload
        value={['https://cdn.example.com/a.png']}
        onChange={onChange}
      />
    );
    expect(container.querySelector('img[src="https://cdn.example.com/a.png"]')).toBeInTheDocument();
    expect(onChange).not.toHaveBeenCalled();
  });
});
