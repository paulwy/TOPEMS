import React from 'react';
import { describe, it, expect, vi, beforeAll, beforeEach } from 'vitest';

import { renderWithProviders, screen, waitFor } from '@/__tests__/test-utils';

import RsMaterialListPage from '../RsMaterialListPage';
import i18n, { ensureNamespacesLoaded, i18nReady } from '@/i18n';
import schemaZh from '@/i18n/locales/zh/schema.json';
import { materialSchema, getMaterialCategoryLabel, getMaterialStockStatus } from '@/schemas/rd';

vi.unmock('@/i18n');
vi.unmock('react-i18next');
vi.unmock('i18next');

vi.mock('@/api/rd', () => ({
  materialApi: {
    listMaterials: vi.fn().mockResolvedValue({
      success: true,
      code: 0,
      message: '',
      data: {
        items: [
          {
            id: 'M001',
            code: 'MAT-001',
            name: '钛白粉',
            category: 'consumable',
            stock_quantity: 800,
            unit: 'kg',
            status: 'active',
            specification: 'AR级',
            supplier: '某供应商',
            safety_stock: 50,
            max_stock: 1000,
            location: 'A-01',
          },
          {
            id: 'M002',
            code: 'MAT-002',
            name: '电缆',
            category: 'cable',
            unit: '米',
            status: 'active',
            safety_stock: 10,
          },
        ],
        total: 2,
      },
    }),
    createMaterial: vi.fn(),
    updateMaterial: vi.fn(),
    deleteMaterial: vi.fn(),
    importMaterials: vi.fn(),
  },
}));

describe('RsMaterialListPage', () => {
  beforeAll(async () => {
    await i18nReady;
    i18n.changeLanguage('zh');
    i18n.addResourceBundle('zh', 'schema', schemaZh, true, true);
    await ensureNamespacesLoaded(['rd']);
  });

  beforeEach(() => {
    vi.clearAllMocks();
  });

  it('renders localized subtitle, stock stats and missing-data notice', async () => {
    expect(i18n.t('rd.material_list_page.subtitle')).toBe('管理研发物料、库存监控、物料申请');
    expect(i18n.t('rd.material_list_page.subtitle')).not.toBe('副标题');

    renderWithProviders(<RsMaterialListPage />);

    await waitFor(() => {
      expect(screen.getByText('物料总数')).toBeInTheDocument();
    });
    expect(screen.getByText('库存充足')).toBeInTheDocument();
    expect(screen.getByText('库存不足')).toBeInTheDocument();
    expect(screen.getByText('库存数据缺失')).toBeInTheDocument();
    expect(screen.getByTestId('rd-material-stock-contract-notice')).toBeInTheDocument();
  });
});

describe('RD material stock contract helpers', () => {
  it('does not treat missing stock as normal', () => {
    expect(getMaterialStockStatus({})).toBe('unknown');
    expect(getMaterialStockStatus({ stock_quantity: null })).toBe('unknown');
    expect(getMaterialStockStatus({ stock_quantity: 10 })).toBe('unknown');
  });

  it('calculates stock level from max stock or safety stock', () => {
    expect(getMaterialStockStatus({ stock_quantity: 800, max_stock: 1000 })).toBe('sufficient');
    expect(getMaterialStockStatus({ stock_quantity: 0, safety_stock: 50 })).toBe('insufficient');
  });

  it('localizes known categories and preserves unknown codes', () => {
    expect(getMaterialCategoryLabel('consumable')).toBe('易耗件');
    expect(getMaterialCategoryLabel('standard_part')).toBe('标准件');
    expect(getMaterialCategoryLabel('electrical')).toBe('电气');
    expect(getMaterialCategoryLabel('cable')).toBe('线缆');
    expect(getMaterialCategoryLabel('structural')).toBe('结构件');
    expect(getMaterialCategoryLabel('legacy_category')).toBe('legacy_category');
    expect(getMaterialCategoryLabel('')).toBe('-');
  });

  it('does not send derived stock levels as ERP lifecycle status filters', () => {
    const filterIds = materialSchema.list?.filters?.map((filter) => filter.id) ?? [];
    expect(filterIds).toEqual(['category']);
  });
});
