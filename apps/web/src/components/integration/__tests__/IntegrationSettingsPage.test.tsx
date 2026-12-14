import React from 'react';
import { describe, it, expect, vi, beforeEach } from 'vitest';
import { renderWithProviders, screen, waitFor, fireEvent } from '@/__tests__/test-utils';

import IntegrationSettingsPage from '../IntegrationSettingsPage';
import type { ErpConnection } from '@/api/integration/types';

// 页面已接真实 API（connectionApi），这里只替换传输层，断言「哪条数据被渲染 / 哪个动作调了哪个接口」。
const listConnections = vi.fn();
const toggleConnection = vi.fn();
const testConnection = vi.fn();

vi.mock('@/api/integration/connection', () => ({
  connectionApi: {
    listConnections: (...args: unknown[]) => listConnections(...args),
    toggleConnection: (...args: unknown[]) => toggleConnection(...args),
    testConnection: (...args: unknown[]) => testConnection(...args),
  },
}));

const connection: ErpConnection = {
  id: 'conn-1',
  tenant_id: 't-1',
  type: 'sap',
  name: 'SAP 生产库',
  api_url: 'https://sap.internal.example.com/api',
  api_version: 'v2',
  app_key: 'key-1',
  secret_masked: 'sk-****1234',
  sync_direction: 'pull',
  sync_mode: 'scheduled',
  sync_interval: 30,
  status: 'active',
  isactive: true,
  last_sync_at: '2026-12-13T08:00:00Z',
  created_at: '2026-12-01T00:00:00Z',
  updated_at: '2026-12-13T08:00:00Z',
};

describe('IntegrationSettingsPage（真实连接数据）', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    listConnections.mockResolvedValue({ success: true, data: [connection] });
    toggleConnection.mockResolvedValue({ success: true, data: connection });
    testConnection.mockResolvedValue({
      success: true,
      data: { success: true, response_time_ms: 42 },
    });
  });

  it('渲染 integration.erp_connections 的真实连接，而不是硬编码示例系统', async () => {
    renderWithProviders(<IntegrationSettingsPage />);

    expect(await screen.findByText('SAP 生产库')).toBeInTheDocument();
    expect(screen.getByText('https://sap.internal.example.com/api')).toBeInTheDocument();
    expect(screen.queryByText('ERP系统')).not.toBeInTheDocument();
    expect(listConnections).toHaveBeenCalledTimes(1);
  });

  it('无连接时给出创建入口提示，不再显示假卡片', async () => {
    listConnections.mockResolvedValue({ success: true, data: [] });
    renderWithProviders(<IntegrationSettingsPage />);

    expect(await screen.findByText('暂无集成连接，请先在「连接管理」中创建')).toBeInTheDocument();
  });

  it('测试连接调用真实探测接口并展示耗时', async () => {
    renderWithProviders(<IntegrationSettingsPage />);
    await screen.findByText('SAP 生产库');

    fireEvent.click(screen.getByRole('button', { name: '测试' }));

    await waitFor(() =>
      expect(testConnection).toHaveBeenCalledWith({
        api_url: 'https://sap.internal.example.com/api',
      })
    );
    expect(await screen.findByText(/测试通过/)).toBeInTheDocument();
  });

  it('启停开关调用 toggle 接口并按目标状态传参', async () => {
    const { container } = renderWithProviders(<IntegrationSettingsPage />);
    await screen.findByText('SAP 生产库');

    const toggleInput = container.querySelector('input[type="checkbox"]');
    expect(toggleInput).not.toBeNull();
    fireEvent.click(toggleInput as Element);

    await waitFor(() => expect(toggleConnection).toHaveBeenCalledWith('conn-1', false));
  });
});
