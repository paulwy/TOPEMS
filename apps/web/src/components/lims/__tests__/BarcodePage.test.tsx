import React from 'react';
import { describe, expect, it, vi, beforeEach } from 'vitest';
import { render, screen, waitFor } from '@testing-library/react';
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { BrowserRouter } from 'react-router-dom';
import BarcodePage from '../BarcodePage';

const mocks = vi.hoisted(() => ({
  getBarcodeStats: vi.fn(),
  listBarcodes: vi.fn(),
  captureAdapter: null as null | {
    list: (params?: Record<string, unknown>) => Promise<{ data: unknown[]; total: number }>;
  },
}));

vi.mock('@/components/common', () => ({
  PageContainer: ({ children }: { children: React.ReactNode }) => <div>{children}</div>,
}));

vi.mock('@/components/templates/CrudPage', () => ({
  default: ({
    apiAdapter,
    headerContent,
  }: {
    apiAdapter: typeof mocks.captureAdapter;
    headerContent?: React.ReactNode | (() => React.ReactNode);
  }) => {
    mocks.captureAdapter = apiAdapter;
    return (
      <div data-testid='crud-page'>
        {typeof headerContent === 'function' ? headerContent() : headerContent}
      </div>
    );
  },
}));

vi.mock('@/api/lims', () => ({
  limsApi: {
    getBarcodeStats: mocks.getBarcodeStats,
    listBarcodes: mocks.listBarcodes,
    generateBarcode: vi.fn(),
    updateBarcode: vi.fn(),
    deleteBarcode: vi.fn(),
    printBarcode: vi.fn(),
    scanBarcode: vi.fn(),
  },
}));

vi.mock('@/store', () => ({
  useNotificationStore: (selector: (state: unknown) => unknown) =>
    selector({ addNotification: vi.fn() }),
}));

describe('BarcodePage statistics and list contract', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    mocks.captureAdapter = null;
  });

  it('renders server-side active/disabled/printed/scanned counts', async () => {
    mocks.getBarcodeStats.mockResolvedValue({
      success: true,
      data: { total: 12, active: 8, disabled: 2, printed: 5, scanned: 3 },
    });

    const queryClient = new QueryClient({
      defaultOptions: { queries: { retry: false } },
    });

    render(
      <QueryClientProvider client={queryClient}>
        <BrowserRouter>
          <BarcodePage />
        </BrowserRouter>
      </QueryClientProvider>
    );

    await waitFor(() => expect(screen.getByText('12')).toBeInTheDocument());
    expect(screen.getByText('8')).toBeInTheDocument();
    expect(screen.getByText('2')).toBeInTheDocument();
    expect(screen.getByText('5')).toBeInTheDocument();
    expect(screen.getByText('3')).toBeInTheDocument();
    expect(screen.getByText('条码总数')).toBeInTheDocument();
    expect(screen.getByText('正常')).toBeInTheDocument();
    expect(screen.getByText('停用')).toBeInTheDocument();
    expect(screen.getByText('已打印')).toBeInTheDocument();
    expect(screen.getByText('已扫描')).toBeInTheDocument();
  });

  it('uses filtered stats total and sends search to the list endpoint', async () => {
    mocks.listBarcodes.mockResolvedValue({
      success: true,
      data: [{ id: 'barcode-1', barcode: 'BC-001' }],
    });
    mocks.getBarcodeStats.mockResolvedValue({
      success: true,
      data: { total: 37, active: 30, disabled: 7, printed: 11, scanned: 4 },
    });

    const queryClient = new QueryClient({
      defaultOptions: { queries: { retry: false } },
    });

    render(
      <QueryClientProvider client={queryClient}>
        <BrowserRouter>
          <BarcodePage />
        </BrowserRouter>
      </QueryClientProvider>
    );

    await waitFor(() => expect(mocks.captureAdapter).not.toBeNull());
    const result = await mocks.captureAdapter!.list({
      page: 2,
      pageSize: 10,
      search: '  样品A  ',
      status: 'all',
      barcode_type: 'all',
    });

    expect(mocks.listBarcodes).toHaveBeenCalledWith({
      page: 2,
      page_size: 10,
      search: '样品A',
      status: undefined,
      barcode_type: undefined,
    });
    expect(mocks.getBarcodeStats).toHaveBeenCalledWith({
      page: 2,
      page_size: 10,
      search: '样品A',
      status: undefined,
      barcode_type: undefined,
    });
    expect(result.total).toBe(37);
    expect(result.data).toHaveLength(1);
  });
});
