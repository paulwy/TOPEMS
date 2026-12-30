import { describe, it, expect, vi, beforeEach } from 'vitest';
import { renderHook, act } from '@testing-library/react';

import { useListExport } from '../useListExport';

const { addNotification, exportRowsAsCsv, exportRowsAsXlsx, downloadBlob, loggerWarn } = vi.hoisted(
  () => ({
    addNotification: vi.fn(),
    exportRowsAsCsv: vi.fn(),
    exportRowsAsXlsx: vi.fn(),
    downloadBlob: vi.fn(),
    loggerWarn: vi.fn(),
  })
);

vi.mock('@/store/notificationStore', () => ({
  useNotificationStore: { getState: () => ({ addNotification }) },
}));

vi.mock('@/utils/logger', () => ({
  logger: { warn: loggerWarn, error: vi.fn(), info: vi.fn(), debug: vi.fn() },
}));

vi.mock('@/utils/exportFile', () => ({
  exportRowsAsCsv,
  exportRowsAsXlsx,
  downloadBlob,
}));

type Row = { id: string; name: string };

const rows: Row[] = [
  { id: '1', name: '甲' },
  { id: '2', name: '乙' },
];

const buildHook = (overrides: Record<string, unknown> = {}) => {
  const setExporting = vi.fn();
  const setExportAnchorEl = vi.fn();
  const setExportComplete = vi.fn();
  const hook = renderHook(() =>
    useListExport<Row>({
      exportable: true,
      exportFileName: 'orders',
      exportColumns: ['id', 'name'],
      data: rows,
      visibleColumns: [
        { id: 'id', label: '编号' },
        { id: 'name', label: '名称' },
      ],
      effectiveSelectedIds: ['2'],
      exporting: false,
      setExporting,
      setExportAnchorEl,
      setExportComplete,
      ...overrides,
    })
  );
  return { hook, setExporting, setExportAnchorEl, setExportComplete };
};

describe('useListExport', () => {
  beforeEach(() => {
    vi.clearAllMocks();
  });

  it('选 Excel 产出真正的 xlsx 工作簿，而不是带 .xls 后缀的 CSV 文本', async () => {
    const { hook, setExportComplete } = buildHook();

    await act(async () => {
      await hook.result.current.handleExport('excel', 'current');
    });

    expect(exportRowsAsXlsx).toHaveBeenCalledTimes(1);
    const [exportedRows, columns, filename, sheetName, options] = exportRowsAsXlsx.mock.calls[0];
    expect(exportedRows).toEqual(rows);
    expect(columns).toEqual(['id', 'name']);
    expect(filename).toMatch(/^orders-\d{4}-\d{2}-\d{2}$/);
    expect(sheetName).toBe('orders');
    // 未显式声明 exportIncludeHeader 时沿用旧行为（不写表头）
    expect(options).toEqual({ includeHeaders: false });
    expect(exportRowsAsCsv).not.toHaveBeenCalled();
    expect(setExportComplete).toHaveBeenCalledWith(true);
  });

  it('选 CSV 走通用 CSV 构建器，并按 exportIncludeHeader 决定是否写表头', async () => {
    const { hook } = buildHook({ exportIncludeHeader: true });

    await act(async () => {
      await hook.result.current.handleExport('csv', 'current');
    });

    expect(exportRowsAsCsv).toHaveBeenCalledTimes(1);
    expect(exportRowsAsCsv.mock.calls[0][1]).toEqual(['id', 'name']);
    expect(exportRowsAsCsv.mock.calls[0][3]).toEqual({ includeHeaders: true });
    expect(exportRowsAsXlsx).not.toHaveBeenCalled();
  });

  it('选 JSON 用同一套下载口，扩展名为 .json', async () => {
    const { hook } = buildHook();

    await act(async () => {
      await hook.result.current.handleExport('json', 'current');
    });

    expect(downloadBlob).toHaveBeenCalledTimes(1);
    expect(downloadBlob.mock.calls[0][1]).toMatch(/^orders-\d{4}-\d{2}-\d{2}\.json$/);
  });

  it('「导出已选」只导出勾选行', async () => {
    const { hook } = buildHook();

    await act(async () => {
      await hook.result.current.handleExport('csv', 'selected');
    });

    expect(exportRowsAsCsv.mock.calls[0][0]).toEqual([rows[1]]);
  });

  it('导出范围只有当前与已选两项，不再提供取不到全量的 all', () => {
    const { hook } = buildHook({ exportScopes: undefined });

    expect(hook.result.current.resolvedExportScopes).toEqual(['current', 'selected']);
  });

  it('导出失败必须提示用户，而不是只写 console', async () => {
    exportRowsAsXlsx.mockImplementationOnce(() => {
      throw new Error('boom');
    });
    const { hook, setExporting } = buildHook();

    await act(async () => {
      await hook.result.current.handleExport('excel', 'current');
    });

    expect(addNotification).toHaveBeenCalledWith(
      expect.objectContaining({ type: 'error', message: expect.stringContaining('导出失败') })
    );
    expect(setExporting).toHaveBeenLastCalledWith(false);
  });

  it('无数据时不生成文件，只告警', async () => {
    const { hook } = buildHook({ data: [] });

    await act(async () => {
      await hook.result.current.handleExport('csv', 'current');
    });

    expect(exportRowsAsCsv).not.toHaveBeenCalled();
    expect(exportRowsAsXlsx).not.toHaveBeenCalled();
    expect(loggerWarn).toHaveBeenCalled();
  });
});
