import React from 'react';
import { describe, it, expect, vi, beforeEach } from 'vitest';
import { renderWithProviders, screen, waitFor, fireEvent } from '@/__tests__/test-utils';
import ReportPage from '../ReportPage';
import { reportApi } from '@/api/bi/report';
import i18n from '@/i18n';

// 全局 setup-mocks 把 ReportViewerTemplate 换成 children-only 桩，桩会丢掉
// statsHeader/filterBar/tabs/content，导致本文件的页面级断言只能看到页头。
// 报表中心主内容（列表/统计/筛选）必须实测，因此这里解除对该模板的 mock。
vi.unmock('@/components/templates/ReportViewerTemplate');

vi.mock('@/api/bi/report', () => ({
  reportApi: {
    listReports: vi.fn(),
    getReport: vi.fn(),
    createReport: vi.fn(),
    createReportFromTemplate: vi.fn(),
    updateReport: vi.fn(),
    deleteReport: vi.fn(),
    exportReport: vi.fn(),
    runReport: vi.fn(),
    listTemplates: vi.fn(),
    getTemplate: vi.fn(),
    createTemplate: vi.fn(),
    updateTemplate: vi.fn(),
    deleteTemplate: vi.fn(),
    listSchedules: vi.fn(),
    getSchedule: vi.fn(),
    createSchedule: vi.fn(),
    updateSchedule: vi.fn(),
    deleteSchedule: vi.fn(),
    executeSchedule: vi.fn(),
    getExecutionHistory: vi.fn(),
    listSubscriptions: vi.fn(),
    getSubscription: vi.fn(),
    createSubscription: vi.fn(),
    updateSubscription: vi.fn(),
    deleteSubscription: vi.fn(),
    toggleSubscription: vi.fn(),
    getUserSubscriptions: vi.fn(),
    getReportsCenterStats: vi.fn(),
    exportStatsReport: vi.fn(),
  },
}));

const mockedListReports = vi.mocked(reportApi.listReports);
const mockedListTemplates = vi.mocked(reportApi.listTemplates);
const mockedStats = vi.mocked(reportApi.getReportsCenterStats);

describe('ReportPage 数据可用性判定', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    mockedListReports.mockResolvedValue({ success: true, data: [] } as never);
    mockedListTemplates.mockResolvedValue({ success: true, data: [] } as never);
    mockedStats.mockResolvedValue({ success: true, data: {} } as never);
  });

  it('不再探测 /bi/health，也不再请求结果被丢弃的 reports-center/stats', async () => {
    const fetchSpy = vi.spyOn(globalThis, 'fetch');

    renderWithProviders(<ReportPage />);

    await waitFor(() => {
      expect(mockedListReports).toHaveBeenCalled();
    });
    const healthCalls = fetchSpy.mock.calls.filter(([input]) => String(input).includes('/health'));
    expect(healthCalls).toHaveLength(0);
    expect(mockedStats).not.toHaveBeenCalled();
    fetchSpy.mockRestore();
  });
});

describe('ReportPage 模块筛选认可库内未登记类型', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    mockedListTemplates.mockResolvedValue({ success: true, data: [] } as never);
  });

  it('未登记且无模块前缀的 report_type 归入「未归类」，既不被标成 RS 也不会在筛选里消失', async () => {
    // 后端 bi.reports.report_type 是自由文本，迁移种子里就有 'summary' 这种无模块前缀的取值
    mockedListReports.mockResolvedValue({
      success: true,
      data: [
        { id: 'r1', name: '月度汇总', report_type: 'summary', row_count: 3 },
        { id: 'r2', name: '项目进度', report_type: 'rs_project_progress', row_count: 5 },
      ],
    } as never);

    renderWithProviders(<ReportPage />);

    // 两条报表都渲染出来
    await waitFor(() => {
      expect(screen.getByText('月度汇总')).toBeInTheDocument();
    });
    expect(screen.getByText('项目进度')).toBeInTheDocument();
    // 主内容区（列表头 + 统计卡）必须真实渲染：模板曾因 children 早退分支把它们整块丢掉
    expect(screen.getAllByText(i18n.t('pages.report_list.k7')).length).toBeGreaterThan(0);

    // 'summary' 不能被标成 RS：目录里的 RS 报表只有一条（项目进度），chip 中 RS 只出现一次
    expect(screen.getAllByText('RS')).toHaveLength(1);

    // 模块筛选里出现「未归类」项（MUI Select 的选项在弹层里，需先展开）
    const unclassified = i18n.t('pages.report_page.module_unclassified');
    fireEvent.mouseDown(screen.getByRole('combobox'));
    const option = await screen.findByText(unclassified);
    fireEvent.click(option);

    // 选中「未归类」后只剩未登记类型的那条报表
    await waitFor(() => {
      expect(screen.queryByText('项目进度')).not.toBeInTheDocument();
    });
    expect(screen.getByText('月度汇总')).toBeInTheDocument();
  });
});
