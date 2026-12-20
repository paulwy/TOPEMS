import { describe, expect, it, vi, afterEach } from 'vitest';
import type { DocumentVersion } from '@/api/pdm/document';
import { isPreviewable, openDocumentUrl, pickCurrentVersion } from '../documentFile';

const version = (id: string, number: string, file_type?: string): DocumentVersion => ({
  id,
  document_id: 'd1',
  version_number: number,
  title: `v${number}`,
  status: 'draft',
  changes: [],
  created_by: 'u1',
  created_at: '2026-12-19T00:00:00Z',
  file_type,
});

describe('documentFile', () => {
  afterEach(() => vi.restoreAllMocks());

  it('pickCurrentVersion：按版本号精确命中，回退首条，空列表 null', () => {
    const list = [version('a', '1.0'), version('b', '2.0')];
    expect(pickCurrentVersion(list, '2.0')?.id).toBe('b');
    expect(pickCurrentVersion(list, '9.9')?.id).toBe('a');
    expect(pickCurrentVersion([], '1.0')).toBeNull();
    expect(pickCurrentVersion(undefined, '1.0')).toBeNull();
  });

  it('isPreviewable：MIME 优先，其次扩展名', () => {
    expect(isPreviewable('application/pdf')).toBe(true);
    expect(isPreviewable('image/png')).toBe(true);
    expect(isPreviewable('text/plain')).toBe(true);
    expect(isPreviewable('application/octet-stream', 'data:application/pdf;base64,xx')).toBe(false);
    expect(isPreviewable('pdf')).toBe(true);
    expect(isPreviewable('docx')).toBe(false);
    expect(isPreviewable(undefined, 'https://x/y/图纸.DWG')).toBe(false);
    expect(isPreviewable(undefined, 'https://x/y/a.csv?sig=1')).toBe(true);
  });

  it('openDocumentUrl：预览走 window.open，下载走 a[download]', () => {
    const openSpy = vi.spyOn(window, 'open').mockImplementation(() => null);
    const clickSpy = vi.fn();
    vi.spyOn(HTMLAnchorElement.prototype, 'click').mockImplementation(clickSpy);

    openDocumentUrl('https://cdn/x.pdf', 'f', true);
    expect(openSpy).toHaveBeenCalledWith('https://cdn/x.pdf', '_blank', 'noopener,noreferrer');
    expect(clickSpy).not.toHaveBeenCalled();

    openDocumentUrl('https://cdn/x.pdf', 'f.pdf', false);
    expect(clickSpy).toHaveBeenCalledTimes(1);

    // data: URI 不能 window.open（部分浏览器会直接阻塞），必须落到 a[download]
    openDocumentUrl('data:application/pdf;base64,AAA', 'f.pdf', true);
    expect(clickSpy).toHaveBeenCalledTimes(2);

    openDocumentUrl('', 'f', false);
    expect(clickSpy).toHaveBeenCalledTimes(2);
  });
});
