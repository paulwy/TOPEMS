import React from 'react';
import { describe, expect, it, vi, beforeEach } from 'vitest';
import { render, screen, waitFor } from '@testing-library/react';
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { BrowserRouter } from 'react-router-dom';
import LimsProficiencyTestingPage from '../LimsProficiencyTestingPage';
import { ptPlanApi } from '@/api/lims/proficiencyTesting';

vi.mock('@/components/common', () => ({
  PageContainer: ({ children }: { children: React.ReactNode }) => <div>{children}</div>,
}));

vi.mock('@/components/templates/CrudPage', () => ({
  default: ({ headerContent }: { headerContent?: React.ReactNode | (() => React.ReactNode) }) => (
    <div data-testid='crud-page'>
      {typeof headerContent === 'function' ? headerContent() : headerContent}
    </div>
  ),
}));

vi.mock('@/api/lims/proficiencyTesting', async (importOriginal) => {
  const actual = await importOriginal<typeof import('@/api/lims/proficiencyTesting')>();
  return {
    ...actual,
    ptPlanApi: {
      ...actual.ptPlanApi,
      getPtPlanStats: vi.fn(),
    },
  };
});

describe('LimsProficiencyTestingPage statistics', () => {
  beforeEach(() => {
    vi.clearAllMocks();
  });

  it('renders global status counts from the stats endpoint', async () => {
    vi.mocked(ptPlanApi.getPtPlanStats).mockResolvedValue({
      success: true,
      data: {
        total: 5,
        planning: 1,
        sample_received: 2,
        testing: 1,
        evaluated: 1,
        other: 0,
      },
    } as never);

    const queryClient = new QueryClient({
      defaultOptions: { queries: { retry: false } },
    });

    render(
      <QueryClientProvider client={queryClient}>
        <BrowserRouter>
          <LimsProficiencyTestingPage />
        </BrowserRouter>
      </QueryClientProvider>
    );

    await waitFor(() => expect(screen.getByText('5')).toBeInTheDocument());
    expect(screen.getByText('2')).toBeInTheDocument();
    expect(screen.getAllByText('1')).toHaveLength(3);
    expect(screen.getByText('待执行')).toBeInTheDocument();
    expect(screen.getByText('已收样')).toBeInTheDocument();
    expect(screen.getByText('检测中')).toBeInTheDocument();
    expect(screen.getByText('已评价')).toBeInTheDocument();
    expect(ptPlanApi.getPtPlanStats).toHaveBeenCalledTimes(1);
  });
});
