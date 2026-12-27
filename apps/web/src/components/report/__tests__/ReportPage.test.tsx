import React from 'react';
import { describe, it, expect, vi, beforeEach } from 'vitest';
import { renderWithProviders, screen, waitFor, fireEvent } from '@/__tests__/test-utils';
import ReportPage from '../ReportPage';
import { reportApi } from '@/api/bi/report';
import i18n from '@/i18n';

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
