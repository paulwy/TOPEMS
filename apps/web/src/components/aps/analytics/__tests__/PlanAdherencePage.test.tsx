import React from 'react';
import { describe, it, expect, vi, beforeEach } from 'vitest';
import { renderWithProviders, screen, waitFor } from '@/__tests__/test-utils';
import { apsApi } from '@/api/mes/aps';
import PlanAdherencePage from '../PlanAdherencePage';

vi.mock('@/api/mes/aps', () => ({
  apsApi: {
    listPlans: vi.fn(),
  },
}));

describe('PlanAdherencePage', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    (apsApi.listPlans as vi.Mock).mockResolvedValue({
      success: true,
      data: { items: [] },
    });
  });

  it('renders the localized estimation note instead of a hardcoded English sentence', async () => {
    renderWithProviders(<PlanAdherencePage />);

    await waitFor(() => {
      expect(
        screen.getByText(/实际产量按计划状态估算|Actual output is estimated from plan status/i)
      ).toBeInTheDocument();
    });

    expect(
      screen.queryByText(/Actual quantity is estimated based on plan status/i)
    ).not.toBeInTheDocument();
    expect(screen.queryByText(/completed=100%/i)).not.toBeInTheDocument();
  });
});
