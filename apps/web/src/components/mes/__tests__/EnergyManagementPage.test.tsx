import React, { act } from 'react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { renderWithProviders, waitFor } from '@/__tests__/test-utils';
import { energyManagementApi } from '@/api/mes/energyManagement';
import EnergyManagementPage from '../EnergyManagementPage';

const statsTemplateMock = vi.hoisted(() => vi.fn(() => null));

const energyError = {
  response: {
    status: 501,
    data: {
      message: '能耗数据源未接入（degraded）：请等待能耗采集表落地后重试。',
    },
  },
};

vi.mock('@/api/mes/energyManagement', () => ({
  energyManagementApi: {
    getRealTimeConsumption: vi.fn(),
    getEnergyReport: vi.fn(),
    getEnergyForecast: vi.fn(),
    getEnergyAlerts: vi.fn(),
    exportEnergyReport: vi.fn(),
  },
}));

vi.mock('@/components/templates/StatsPageTemplate', () => ({
  StatsPageTemplate: statsTemplateMock,
  default: statsTemplateMock,
}));

describe('EnergyManagementPage', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    energyManagementApi.getEnergyReport.mockResolvedValue({ data: null });
    energyManagementApi.getEnergyForecast.mockResolvedValue({ data: null });
    energyManagementApi.getEnergyAlerts.mockResolvedValue({ data: null });
  });

  afterEach(() => {
    vi.useRealTimers();
  });

  it('passes the backend unavailable message to the page empty state', async () => {
    energyManagementApi.getRealTimeConsumption.mockRejectedValue(energyError);

    renderWithProviders(<EnergyManagementPage />);

    await waitFor(() => {
      const props = statsTemplateMock.mock.calls.at(-1)?.[0];
      expect(props?.emptyState).toMatchObject({
        emoji: '🔌',
        title: '能耗数据源未接入',
        description: '能耗数据源未接入（degraded）：请等待能耗采集表落地后重试。',
      });
    });
  });

  it('stops realtime polling after a 501 degraded response', async () => {
    vi.useFakeTimers();
    energyManagementApi.getRealTimeConsumption.mockRejectedValue(energyError);

    renderWithProviders(<EnergyManagementPage />);
    await act(async () => {
      await vi.advanceTimersByTimeAsync(100);
    });

    expect(energyManagementApi.getRealTimeConsumption).toHaveBeenCalledTimes(1);

    await act(async () => {
      await vi.advanceTimersByTimeAsync(15000);
    });

    expect(energyManagementApi.getRealTimeConsumption).toHaveBeenCalledTimes(1);
  });
});
