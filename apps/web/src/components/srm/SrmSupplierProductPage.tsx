import React from 'react';
import CrudPage from '@/components/templates/CrudPage';
import type { CrudApiAdapter } from '@/components/templates/CrudPage';
import { supplierProductSchema } from '@/schemas/srm';
import { Box, Card, CardContent, Typography, useTheme } from '@mui/material';
import { Package } from 'lucide-react';
import { designTokens } from '@/theme/tokens';
import i18n from '@/i18n';
import { supplierProductApi } from '@/api/srm/supplierProduct';
import type {
  CreateSupplierProductRequest,
  SupplierProduct,
  UpdateSupplierProductRequest,
} from '@/api/srm/supplierProduct';

const toNumberOrUndefined = (value: unknown): number | undefined => {
  if (value === '' || value == null) return undefined;
  const num = typeof value === 'number' ? value : Number(value);
  return Number.isFinite(num) ? num : undefined;
};

const toOptionalText = (value: unknown): string | undefined => {
  if (typeof value !== 'string') return undefined;
  const trimmed = value.trim();
  return trimmed ? trimmed : undefined;
};

/** 真实后端（srm.supplier_products）适配器：列表返回 { products, total, page, page_size } */
const supplierProductApiAdapter: CrudApiAdapter = {
  list: async (params) => {
    const res = await supplierProductApi.listProducts({
      page: params?.page ?? 1,
      page_size: params?.pageSize ?? 10,
      search: typeof params?.search === 'string' ? params.search : undefined,
      status: typeof params?.status === 'string' ? params.status : undefined,
      category: typeof params?.category === 'string' ? params.category : undefined,
    });
    const payload = res?.data;
    const rows = payload?.products ?? [];
    return {
      data: rows as unknown as Record<string, unknown>[],
      total: payload?.total ?? rows.length,
    };
  },
  get: async (id) => {
    const res = await supplierProductApi.getProduct(id);
    if (!res.success || !res.data) {
      throw new Error(res.message || i18n.t('srm.supplier_product.k39'));
    }
    return res.data as unknown as Record<string, unknown>;
  },
  create: async (data) => {
    const payload: CreateSupplierProductRequest = {
      product_no: String(data.product_no ?? '').trim(),
      supplier_id: String(data.supplier_id ?? '').trim(),
      name: String(data.name ?? '').trim(),
      currency: String(data.currency ?? 'CNY').trim() || 'CNY',
      status: String(data.status ?? 'active').trim() || 'active',
      category: toOptionalText(data.category),
      unit: toOptionalText(data.unit),
      unit_price: toNumberOrUndefined(data.unit_price),
      min_order_qty: toNumberOrUndefined(data.min_order_qty),
      lead_time_days: toNumberOrUndefined(data.lead_time_days),
      specifications: toOptionalText(data.specifications),
      description: toOptionalText(data.description),
    };
    const res = await supplierProductApi.createProduct(payload);
    if (!res.success || !res.data) {
      throw new Error(res.message || i18n.t('srm.supplier_product.k45'));
    }
    return res.data as unknown as Record<string, unknown>;
  },
  update: async (id, data) => {
    const payload: UpdateSupplierProductRequest = {
      product_no: toOptionalText(data.product_no),
      supplier_id: toOptionalText(data.supplier_id),
      name: toOptionalText(data.name),
      currency: toOptionalText(data.currency),
      status: toOptionalText(data.status),
      category: toOptionalText(data.category),
      unit: toOptionalText(data.unit),
      unit_price: toNumberOrUndefined(data.unit_price),
      min_order_qty: toNumberOrUndefined(data.min_order_qty),
      lead_time_days: toNumberOrUndefined(data.lead_time_days),
      specifications: toOptionalText(data.specifications),
      description: toOptionalText(data.description),
    };
    const res = await supplierProductApi.updateProduct(id, payload);
    if (!res.success || !res.data) {
      throw new Error(res.message || i18n.t('srm.supplier_product.k46'));
    }
    return res.data as unknown as Record<string, unknown>;
  },
  delete: async (id) => {
    const res = await supplierProductApi.deleteProduct(id);
    if (res.success === false) {
      throw new Error(res.message || i18n.t('srm.supplier_product.k47'));
    }
  },
};

const SupplierProductStats: React.FC<{ rows: SupplierProduct[] }> = ({ rows }) => {
  const theme = useTheme();
  const stats = React.useMemo(
    () => ({
      total: rows.length,
      active: rows.filter((r) => r.status === 'active').length,
      pending: rows.filter((r) => r.status === 'pending').length,
      totalValue: rows.reduce((sum, r) => sum + (r.unit_price || 0), 0),
    }),
    [rows]
  );

  const statCards = [
    {
      label: i18n.t('pages.srm_supplier_product_page.k33'),
      value: stats.total,
      color: theme.palette.purple[500],
      bgColor: 'secondary.light',
    },
    {
      label: i18n.t('pages.srm_supplier_product_page.k34'),
      value: stats.active,
      color: 'success.700',
      bgColor: 'success.50',
    },
    {
      label: i18n.t('pages.srm_supplier_product_page.k35'),
      value: stats.pending,
      color: 'warning.700',
      bgColor: 'warning.50',
    },
    {
      label: i18n.t('pages.srm_supplier_product_page.k36'),
      value: `¥${stats.totalValue.toLocaleString()}`,
      color: 'primary.700',
      bgColor: 'primary.50',
    },
  ];

  return (
    <Box
      sx={{
        display: 'grid',
        gridTemplateColumns: { xs: 'repeat(1, 1fr)', md: 'repeat(4, 1fr)' },
        gap: 2,
        mb: 4,
      }}
    >
      {statCards.map((card) => (
        <Card key={card.label}>
          <CardContent sx={{ p: 2 }}>
            <Box sx={{ display: 'flex', alignItems: 'center', gap: 1.5 }}>
              <Box
                sx={{
                  width: 40,
                  height: 40,
                  bgcolor: card.bgColor,
                  borderRadius: 'var(--radius-lg, 12px)',
                  display: 'flex',
                  alignItems: 'center',
                  justifyContent: 'center',
                }}
              >
                <Package sx={{ width: 20, height: 20, color: card.color }} />
              </Box>
              <Box>
                <Typography
                  variant='body2'
                  sx={{
                    color: 'text.secondary',
                    fontSize: designTokens.typography.fontSize.scale['0.875rem'],
                  }}
                >
                  {card.label}
                </Typography>
                <Typography
                  variant='h5'
                  sx={{ fontWeight: 700, color: 'slate.900' }}
                >
                  {card.value}
                </Typography>
              </Box>
            </Box>
          </CardContent>
        </Card>
      ))}
    </Box>
  );
};

const SrmSupplierProductPage: React.FC = () => {
  return (
    <CrudPage
      schema={supplierProductSchema}
      apiAdapter={supplierProductApiAdapter}
      breadcrumbs={[{ label: 'SRM' }, { label: i18n.t('pages.srm_supplier_product_page.k37') }]}
      headerContent={(rows) => <SupplierProductStats rows={rows as SupplierProduct[]} />}
    />
  );
};

export default SrmSupplierProductPage;
