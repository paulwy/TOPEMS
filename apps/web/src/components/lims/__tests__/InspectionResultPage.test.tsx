import { describe, it, expect, vi, beforeEach } from 'vitest';
import { screen, waitFor } from '@testing-library/react';
import { renderWithProviders } from '@/__tests__/test-utils';
import InspectionResultPage from '../InspectionResultPage';

const { listMock, tMock } = vi.hoisted(() => {
  const messages: Record<string, string> = {
    'lims.inspection_result_page.k0': '检测结果',
    'lims.inspection_result_page.col_record_no': '记录编号',
    'lims.inspection_result_page.col_task_no': '任务编号',
    'lims.inspection_result_page.col_item_name': '项目名称',
    'lims.inspection_result_page.col_result': '结果',
    'lims.inspection_result_page.col_status': '检验结论',
    'lims.inspection_result_page.col_inspector': '检验员',
    'lims.inspection_result_page.col_inspection_date': '检验日期',
    'lims.inspection_result_page.empty': '暂无检测结果',
    'lims.inspection_result_page.load_failed': '检测结果加载失败',
  };

  return {
    listMock: vi.fn(),
    tMock: vi.fn((key: string) => messages[key] || key),
  };
});

vi.mock('@/api/lims', () => ({
  recordApi: {
    list: listMock,
  },
}));

vi.mock('@/schemas/lims/conclusion', () => ({
  conclusionLabel: (value?: string | null) => value || '-',
}));

vi.mock('react-i18next', () => ({
  useTranslation: () => ({
    t: tMock,
    i18n: { language: 'zh' },
  }),
}));

const arrayRecord = {
  id: 'record-1',
  record_no: 'REC-20260904-001',
  task_id: 'task-1',
  task_no: 'TASK-20260904-001',
  test_data: {
    step_id: 'step-1',
    step_name: '外观检查',
    result: '合格',
  },
  conclusion: 'qualified',
  recorded_by: 'inspector-1',
  recorded_at: '2026-09-04T00:00:00Z',
};

describe('InspectionResultPage', () => {
  beforeEach(() => {
    vi.clearAllMocks();
  });

  it('renders the backend array contract and maps test_data fields', async () => {
    listMock.mockResolvedValue({
      success: true,
      data: [arrayRecord],
    });

    renderWithProviders(<InspectionResultPage />);

    expect(await screen.findByText('REC-20260904-001')).toBeInTheDocument();
    expect(screen.getByText('TASK-20260904-001')).toBeInTheDocument();
    expect(screen.getByText('外观检查')).toBeInTheDocument();
    expect(screen.getByText('合格')).toBeInTheDocument();
    expect(screen.getByText('qualified')).toBeInTheDocument();
    expect(screen.getByText('inspector-1')).toBeInTheDocument();
    expect(screen.getByText(/2026-09-04/)).toBeInTheDocument();

    await waitFor(() => {
      expect(listMock).toHaveBeenCalledWith({ page: 1, page_size: 10 });
    });
  });

  it('supports the paginated envelope contract', async () => {
    listMock.mockResolvedValue({
      success: true,
      data: {
        items: [arrayRecord],
        total: 1,
      },
    });

    renderWithProviders(<InspectionResultPage />);

    expect(await screen.findByText('REC-20260904-001')).toBeInTheDocument();
    expect(screen.getByText('外观检查')).toBeInTheDocument();
  });

  it('shows an explicit empty state for an empty array', async () => {
    listMock.mockResolvedValue({
      success: true,
      data: [],
    });

    renderWithProviders(<InspectionResultPage />);

    expect(await screen.findByText('暂无检测结果')).toBeInTheDocument();
  });

  it('shows a load error instead of pretending the feature is under development', async () => {
    listMock.mockResolvedValue({
      success: false,
      message: 'internal error',
    });

    renderWithProviders(<InspectionResultPage />);

    expect(await screen.findByText('检测结果加载失败')).toBeInTheDocument();
    expect(screen.queryByText('检测结果功能开发中...')).not.toBeInTheDocument();
  });
});
