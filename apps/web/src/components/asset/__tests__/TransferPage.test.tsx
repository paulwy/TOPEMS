import React from 'react';
import { describe, it, expect, vi } from 'vitest';
import { render, screen } from '@testing-library/react';

import zhAsset from '@/i18n/locales/zh/asset.json';
import TransferPage from '@/components/asset/TransferPage';

vi.mock('@/components/common', () => ({
  PageContainer: ({
    title,
    subtitle,
    children,
  }: {
    title: string;
    subtitle?: string;
    children: React.ReactNode;
  }) => (
    <div>
      <h1>{title}</h1>
      {subtitle ? <p>{subtitle}</p> : null}
      {children}
    </div>
  ),
}));

vi.mock('@/components/templates/FormPageTemplate', () => ({
  default: ({
    sections,
    submitText,
  }: {
    sections: Array<{ fields: Array<{ name: string; label: string; placeholder?: string }> }>;
    submitText: string;
  }) => (
    <form>
      {sections.flatMap((section) =>
        section.fields.map((field) => (
          <div key={field.name}>
            <label htmlFor={field.name}>{field.label}</label>
            <input
              id={field.name}
              placeholder={field.placeholder}
              readOnly
            />
          </div>
        ))
      )}
      <button type='submit'>{submitText}</button>
    </form>
  ),
}));

vi.mock('react-router-dom', () => ({
  useNavigate: () => vi.fn(),
}));

vi.mock('@tanstack/react-query', () => ({
  QueryCache: class {
    constructor() {
      this.findAll = () => [];
    }
  },
  MutationCache: class {},
  QueryClient: class {
    constructor() {
      this.defaultOptions = {};
      this.queryCache = { findAll: () => [] };
      this.mutationCache = {};
      this.invalidateQueries = vi.fn();
    }
  },
  useMutation: () => ({ mutateAsync: vi.fn(), isPending: false }),
  // 页面现在用 useQuery 拉真实资产/部门；这里只断言文案，查询返回空即可。
  useQuery: () => ({ data: undefined, isLoading: false }),
  useQueryClient: () => ({ invalidateQueries: vi.fn() }),
}));

vi.mock('@/api/erp/core/fixedAsset', () => ({
  fixedAssetApi: {
    list: vi.fn(async () => ({ success: true, data: { items: [], total: 0 } })),
    transfer: vi.fn(async () => ({ success: true, data: {} })),
  },
}));

vi.mock('@/api/erp/core/hrProxy', () => ({
  hrProxyApi: {
    listDepartments: vi.fn(async () => ({ success: true, data: { items: [], total: 0 } })),
  },
}));

vi.mock('@/store', () => ({
  useNotificationStore: () => ({ addNotification: vi.fn() }),
}));

vi.mock('lucide-react', () => ({
  Building2: () => <span>building</span>,
  MapPin: () => <span>pin</span>,
  Calendar: () => <span>calendar</span>,
}));

const translate = (key: string): string => {
  if (key.startsWith('asset:')) {
    const path = key.slice('asset:'.length).split('.');
    let value: unknown = zhAsset;
    for (const part of path) {
      value = (value as Record<string, unknown> | undefined)?.[part];
    }
    return typeof value === 'string' ? value : key;
  }
  return zhAsset[key as keyof typeof zhAsset] ?? key;
};

vi.mock('react-i18next', () => ({
  useTranslation: () => ({ t: translate }),
}));

describe('Asset TransferPage copy', () => {
  it('renders semantic labels, placeholders and submit action', () => {
    render(<TransferPage />);

    expect(screen.getByRole('heading', { name: '资产调拨' })).toBeInTheDocument();
    expect(screen.getByText('填写资产调拨信息')).toBeInTheDocument();

    expect(screen.getByText('资产')).toBeInTheDocument();
    expect(screen.getByPlaceholderText('请选择资产')).toBeInTheDocument();
    expect(screen.getByText('调出部门')).toBeInTheDocument();
    expect(screen.getByPlaceholderText('请选择调出部门')).toBeInTheDocument();
    expect(screen.getByText('调入部门')).toBeInTheDocument();
    expect(screen.getByPlaceholderText('请选择调入部门')).toBeInTheDocument();
    expect(screen.getByText('调出位置')).toBeInTheDocument();
    expect(screen.getByPlaceholderText('请输入调出位置')).toBeInTheDocument();
    expect(screen.getByText('调入位置')).toBeInTheDocument();
    expect(screen.getByPlaceholderText('请输入调入位置')).toBeInTheDocument();
    expect(screen.getByText('调拨日期')).toBeInTheDocument();
    expect(screen.getByText('经办人')).toBeInTheDocument();
    expect(screen.getByPlaceholderText('请输入经办人')).toBeInTheDocument();
    expect(screen.getByText('调拨原因')).toBeInTheDocument();
    expect(screen.getByPlaceholderText('请填写调拨原因')).toBeInTheDocument();
    expect(screen.getByText('备注')).toBeInTheDocument();
    expect(screen.getByPlaceholderText('请输入备注')).toBeInTheDocument();

    expect(screen.getByRole('button', { name: '提交调拨' })).toBeInTheDocument();
    expect(screen.queryByText('提交3')).not.toBeInTheDocument();
    expect(screen.queryByPlaceholderText('请输入...')).not.toBeInTheDocument();
  });
});
