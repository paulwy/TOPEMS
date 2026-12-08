import React from 'react';
import { describe, it, expect, vi, beforeEach } from 'vitest';
import { fireEvent, renderWithProviders, screen, waitFor } from '@/__tests__/test-utils';

import { IntegrationErpMappingsDialog } from '../IntegrationErpMappingsDialog';

// 映射弹窗：公司映射 / 实体映射两张表，读写都走 externalErpMappingsApi
const listCompanyMappings = vi.fn();
const createCompanyMapping = vi.fn();
const listEntityMappings = vi.fn();

vi.mock('@/api/integration/externalErpMappings', () => ({
  externalErpMappingsApi: {
    listCompanyMappings: (...args: unknown[]) => listCompanyMappings(...args),
    createCompanyMapping: (...args: unknown[]) => createCompanyMapping(...args),
    updateCompanyMapping: vi.fn(),
    deleteCompanyMapping: vi.fn(),
    listEntityMappings: (...args: unknown[]) => listEntityMappings(...args),
    createEntityMapping: vi.fn(),
    updateEntityMapping: vi.fn(),
    deleteEntityMapping: vi.fn(),
    batchEntityMappings: vi.fn(),
  },
}));

describe('IntegrationErpMappingsDialog', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    listCompanyMappings.mockResolvedValue({
      success: true,
      data: [
        {
          id: 'm1',
          local_code: 'L001',
          local_name: '总部',
          external_code: 'E001',
          external_name: 'Headquarter',
        },
      ],
    });
    listEntityMappings.mockResolvedValue({ success: true, data: [] });
  });

  it('打开时加载公司映射并渲染表格行', async () => {
    renderWithProviders(
      <IntegrationErpMappingsDialog
        open
        connectionId='c1'
        connectionName='SAP 生产'
        onClose={() => {}}
      />
    );

    await waitFor(() => expect(listCompanyMappings).toHaveBeenCalledWith('c1'));
    expect(await screen.findByText('L001')).toBeInTheDocument();
    expect(screen.getByText('Headquarter')).toBeInTheDocument();
  });

  it('切到实体映射后按实体拉取', async () => {
    renderWithProviders(
      <IntegrationErpMappingsDialog
        open
        connectionId='c1'
        onClose={() => {}}
      />
    );
    await waitFor(() => expect(listCompanyMappings).toHaveBeenCalled());

    fireEvent.click(screen.getByRole('tab', { name: '实体映射' }));
    await waitFor(() => expect(listEntityMappings).toHaveBeenCalledWith('c1', 'customers'));
  });

  it('新增映射提交后重新加载', async () => {
    createCompanyMapping.mockResolvedValue({ success: true, data: { id: 'm2' } });
    renderWithProviders(
      <IntegrationErpMappingsDialog
        open
        connectionId='c1'
        onClose={() => {}}
      />
    );
    await waitFor(() => expect(listCompanyMappings).toHaveBeenCalledTimes(1));

    fireEvent.click(screen.getByRole('button', { name: '新增映射' }));
    const [localCode, , externalCode] = screen.getAllByRole('textbox');
    fireEvent.change(localCode, { target: { value: 'L002' } });
    fireEvent.change(externalCode, { target: { value: 'E002' } });
    fireEvent.click(screen.getByRole('button', { name: '保存' }));

    await waitFor(() =>
      expect(createCompanyMapping).toHaveBeenCalledWith(
        'c1',
        expect.objectContaining({ local_code: 'L002' })
      )
    );
    await waitFor(() => expect(listCompanyMappings).toHaveBeenCalledTimes(2));
  });
});
