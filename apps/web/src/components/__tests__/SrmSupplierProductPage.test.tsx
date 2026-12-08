import React from 'react';
import { describe, it, expect, vi, beforeEach } from 'vitest';
import { render, screen } from '@testing-library/react';
import SrmSupplierProductPage from '../srm/SrmSupplierProductPage';

vi.mock('@/i18n', () => ({
  default: {
    t: (key: string) => {
      const translations: Record<string, string> = {
        'pages.srm_supplier_product_page.k37': '供应商产品',
        'srm.supplier_product.k39': '供应商产品详情',
      };
      return translations[key] ?? key;
    },
    exists: () => true,
  },
}));

const mockCrudPage = vi.hoisted(() => vi.fn());

vi.mock('react-i18next', () => ({
  useTranslation: () => ({
    t: (key: string) => key,
  }),
}));

vi.mock('@/components/templates/CrudPage', () => ({
  default: (props: Record<string, unknown>) => {
    mockCrudPage(props);
    return <div data-testid='crud-page'>crud-page</div>;
  },
}));

vi.mock('@/schemas/srm', () => ({
  supplierProductSchema: { name: 'supplierProductSchema' },
}));

const apiMocks = vi.hoisted(() => ({
  listProducts: vi.fn(),
  getProduct: vi.fn(),
  createProduct: vi.fn(),
  updateProduct: vi.fn(),
  deleteProduct: vi.fn(),
}));

vi.mock('@/api/srm/supplierProduct', () => ({
  supplierProductApi: apiMocks,
  default: apiMocks,
}));

const sampleRow = {
  id: 'p-1',
  product_no: 'SP-001',
  supplier_id: 'sup-1',
  supplier_name: '供应商一',
  name: '冷轧钢板',
  category: 'raw',
  unit: 'pcs',
  unit_price: 12.5,
  currency: 'CNY',
  min_order_qty: 10,
  lead_time_days: 7,
  status: 'active',
  created_at: '2026-12-09T00:00:00Z',
  updated_at: '2026-12-09T00:00:00Z',
};

describe('SrmSupplierProductPage', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    apiMocks.listProducts.mockResolvedValue({
      success: true,
      data: { products: [sampleRow], total: 1, page: 1, page_size: 10 },
    });
    apiMocks.getProduct.mockResolvedValue({ success: true, data: sampleRow });
    apiMocks.createProduct.mockResolvedValue({ success: true, data: sampleRow });
    apiMocks.updateProduct.mockResolvedValue({ success: true, data: sampleRow });
    apiMocks.deleteProduct.mockResolvedValue({ success: true, data: true });
  });

  it('renders through CrudPage with product schema and breadcrumbs', () => {
    render(<SrmSupplierProductPage />);

    expect(screen.getByTestId('crud-page')).toBeInTheDocument();
    expect(mockCrudPage).toHaveBeenCalledWith(
      expect.objectContaining({
        schema: { name: 'supplierProductSchema' },
        breadcrumbs: [{ label: 'SRM' }, { label: '供应商产品' }],
      })
    );
  });

  it('maps backend list payload { products, total } to CrudPage rows', async () => {
    render(<SrmSupplierProductPage />);
    const props = mockCrudPage.mock.calls[0][0];

    const result = await props.apiAdapter.list({ page: 1, pageSize: 10, search: 'SP' });

    expect(apiMocks.listProducts).toHaveBeenCalledWith({
      page: 1,
      page_size: 10,
      search: 'SP',
      status: undefined,
      category: undefined,
    });
    expect(result.total).toBe(1);
    expect(result.data).toHaveLength(1);
    expect(result.data[0].product_no).toBe('SP-001');
  });

  it('creates with backend field names (product_no / unit_price / min_order_qty)', async () => {
    render(<SrmSupplierProductPage />);
    const props = mockCrudPage.mock.calls[0][0];

    await props.apiAdapter.create({
      product_no: 'SP-100',
      supplier_id: 'sup-1',
      name: 'New Product',
      category: 'component',
      unit: 'pcs',
      unit_price: 99,
      currency: 'USD',
      min_order_qty: 5,
      lead_time_days: 14,
      status: 'active',
    });

    expect(apiMocks.createProduct).toHaveBeenCalledWith({
      product_no: 'SP-100',
      supplier_id: 'sup-1',
      name: 'New Product',
      currency: 'USD',
      status: 'active',
      category: 'component',
      unit: 'pcs',
      unit_price: 99,
      min_order_qty: 5,
      lead_time_days: 14,
      specifications: undefined,
      description: undefined,
    });
  });

  it('throws when the backend rejects create', async () => {
    apiMocks.createProduct.mockResolvedValueOnce({ success: false, message: '产品编号已存在' });
    render(<SrmSupplierProductPage />);
    const props = mockCrudPage.mock.calls[0][0];

    await expect(
      props.apiAdapter.create({
        product_no: 'SP-001',
        supplier_id: 'sup-1',
        name: 'dup',
        currency: 'CNY',
        status: 'active',
      })
    ).rejects.toThrow('产品编号已存在');
  });

  it('updates through PUT and deletes through DELETE', async () => {
    render(<SrmSupplierProductPage />);
    const props = mockCrudPage.mock.calls[0][0];

    await props.apiAdapter.update('p-1', { name: 'Renamed', unit_price: 15.5 });
    expect(apiMocks.updateProduct).toHaveBeenCalledWith(
      'p-1',
      expect.objectContaining({ name: 'Renamed', unit_price: 15.5 })
    );

    await props.apiAdapter.delete('p-1');
    expect(apiMocks.deleteProduct).toHaveBeenCalledWith('p-1');
  });
});
