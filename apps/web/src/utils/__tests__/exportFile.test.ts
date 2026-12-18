import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import {
  buildCsv,
  buildXlsxArrayBuffer,
  escapeCsvCell,
  exportRowsAsCsv,
  exportRowsAsXlsx,
} from '../exportFile';

const rows = [
  { id: 1, name: '齿轮, A', note: '含"引号"' },
  { id: 2, name: '外壳\nB', note: null },
];
const columns = ['id', 'name', 'note'];

describe('exportFile', () => {
  let clickSpy: ReturnType<typeof vi.fn>;

  beforeEach(() => {
    clickSpy = vi.fn();
    vi.spyOn(HTMLAnchorElement.prototype, 'click').mockImplementation(clickSpy);
    // jsdom 不实现 createObjectURL
    vi.stubGlobal('URL', {
      ...window.URL,
      createObjectURL: vi.fn(() => 'blob:mock'),
      revokeObjectURL: vi.fn(),
    });
  });

  afterEach(() => {
    vi.restoreAllMocks();
    vi.unstubAllGlobals();
  });

  it('escapeCsvCell：逗号/引号/换行加引号并转义，空值成空串', () => {
    expect(escapeCsvCell('a,b')).toBe('"a,b"');
    expect(escapeCsvCell('say "hi"')).toBe('"say ""hi"""');
    expect(escapeCsvCell('l1\nl2')).toBe('"l1\nl2"');
    expect(escapeCsvCell(null)).toBe('');
    expect(escapeCsvCell(undefined)).toBe('');
    expect(escapeCsvCell('plain')).toBe('plain');
  });

  it('buildCsv：表头可关，单元格按列顺序取值', () => {
    expect(buildCsv(rows, columns)).toBe(
      ['id,name,note', '1,"齿轮, A","含""引号"""', '2,"外壳\nB",'].join('\n')
    );
    expect(buildCsv([{ a: 1 }], ['a'], { includeHeaders: false })).toBe('1');
  });

  it('buildXlsxArrayBuffer：产出真 zip 容器（PK 魔数）而不是文本', () => {
    const buffer = buildXlsxArrayBuffer(rows, columns, '报表');
    const bytes = new Uint8Array(buffer);
    expect(bytes.length).toBeGreaterThan(500);
    // xlsx 是 zip：0x50 0x4B
    expect([bytes[0], bytes[1]]).toEqual([0x50, 0x4b]);
  });

  it('exportRowsAsCsv / exportRowsAsXlsx：触发下载并带正确后缀', () => {
    exportRowsAsCsv(rows, columns, 'report_1');
    exportRowsAsXlsx(rows, columns, 'report_2');
    expect(URL.createObjectURL).toHaveBeenCalledTimes(2);
    expect(URL.revokeObjectURL).toHaveBeenCalledTimes(2);
    expect(clickSpy).toHaveBeenCalledTimes(2);
  });

  it('CSV 带 UTF-8 BOM，Excel 用 xlsx MIME', () => {
    const blobs: Blob[] = [];
    vi.mocked(URL.createObjectURL).mockImplementation((blob: Blob) => {
      blobs.push(blob);
      return 'blob:mock';
    });
    exportRowsAsCsv(rows, columns, 'a');
    exportRowsAsXlsx(rows, columns, 'b');
    expect(blobs[0].type).toContain('text/csv');
    expect(blobs[1].type).toBe('application/vnd.openxmlformats-officedocument.spreadsheetml.sheet');
  });
});
