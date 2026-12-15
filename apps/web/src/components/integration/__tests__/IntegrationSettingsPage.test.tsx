import React from 'react';
import { describe, it, expect, vi, beforeEach } from 'vitest';
import { renderWithProviders, screen } from '@/__tests__/test-utils';

import IntegrationSettingsPage from '../IntegrationSettingsPage';

// 2026-12-15：页面改为读真实 connectionApi（/api/integration/external-erp/connections），
// 此前断言的 MOCK_CONFIGS 假连接（ERP系统/CRM系统/WMS系统）已删除，测试同步改为
// 「空态 / 有数据 / 加载失败」三态，避免测试继续给假数据背书。
const { listConnections } = vi.hoisted(() => ({ listConnections: vi.fn() }));

vi.mock('@/api/integration/connection', () => ({
  connectionApi: {
    listConnections: (...args: unknown[]) => listConnections(...args),
    testConnection: vi.fn(),
    toggleConnection: vi.fn(),
  },
}));

const buildConnection = (overrides: Record<string, unknown> = {}) => ({
  id: 'conn-1',
  tenant_id: 'tenant-1',
  type: 'kingdee',
  name: '金蝶云星空',
  api_url: 'https://kingdee.internal/api',
  app_key: 'ak-1',
  sync_direction: 'inbound',
  sync_mode: 'scheduled',
  sync_interval: 15,
  status: 'connected',
  isactive: true,
  last_sync_at: '2026-12-15T02:00:00Z',
  created_at: '2026-12-01T00:00:00Z',
  updated_at: '2026-12-15T02:00:00Z',
  ...overrides,
});

describe('IntegrationSettingsPage', () => {
  beforeEach(() => {
    listConnections.mockReset();
  });

  it('renders the connection section heading', () => {
    listConnections.mockResolvedValue({ success: true, data: [] });
    renderWithProviders(<IntegrationSettingsPage />);
    expect(screen.getByText('系统连接配置')).toBeInTheDocument();
  });

  it('shows an empty state instead of fake connections when the tenant has none', async () => {
    listConnections.mockResolvedValue({ success: true, data: [] });
    renderWithProviders(<IntegrationSettingsPage />);

    expect(await screen.findByText('暂无已配置的系统连接')).toBeInTheDocument();
    expect(screen.getByText('前往连接管理')).toBeInTheDocument();
    expect(screen.queryByText('ERP系统')).not.toBeInTheDocument();
    expect(screen.queryByText('CRM系统')).not.toBeInTheDocument();
  });

  it('renders the connections returned by the API', async () => {
    listConnections.mockResolvedValue({
      success: true,
      data: [
        buildConnection(),
        buildConnection({
          id: 'conn-2',
          name: '用友NC',
          api_url: 'https://yonyou.internal/api',
          isactive: false,
        }),
      ],
    });
    renderWithProviders(<IntegrationSettingsPage />);

    expect(await screen.findByText('金蝶云星空')).toBeInTheDocument();
    expect(screen.getByText('用友NC')).toBeInTheDocument();
    expect(screen.getByDisplayValue('https://kingdee.internal/api')).toBeInTheDocument();
    expect(screen.getAllByText('启用').length).toBeGreaterThan(0);
  });

  it('surfaces a load failure with a retry action instead of an empty list', async () => {
    listConnections.mockRejectedValue(new Error('连接服务不可用'));
    renderWithProviders(<IntegrationSettingsPage />);

    expect(await screen.findByText('连接服务不可用')).toBeInTheDocument();
    expect(screen.getByText('重试')).toBeInTheDocument();
    expect(screen.queryByText('暂无已配置的系统连接')).not.toBeInTheDocument();
  });
});
