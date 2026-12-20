import React from 'react';
import { describe, it, expect, vi, beforeEach, afterEach } from 'vitest';
import { render, screen, fireEvent, waitFor, within, cleanup } from '@testing-library/react';

import zhAsset from '@/i18n/locales/zh/asset.json';
import TransferPage from '@/components/asset/TransferPage';

const createTransfer = vi.fn();
const addNotification = vi.fn();
const navigate = vi.fn();

const queryData = vi.hoisted(() => ({
  assets: [
    { id: 'a1', asset_number: 'AST-001', name: '办公电脑-01' },
    { id: 'a2', asset_number: 'AST-002', name: '服务器-01' },
  ],
  departments: [
    { id: 'd1', name: '研发部' },
    { id: 'd2', name: '市场部' },
  ],
}));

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
    onSubmit,
  }: {
    sections: Array<{
      fields: Array<{
        name: string;
        label: string;
        placeholder?: string;
        type?: string;
        options?: Array<{ label: string; value: unknown }>;
      }>;
    }>;
    submitText: string;
    onSubmit?: (data: unknown) => void;
  }) => (
    <form
      onSubmit={(e) => {
        e.preventDefault();
        onSubmit?.({
          asset_id: 'a1',
          from_department: 'd1',
          to_department: 'd2',
          from_location: '北京总部3楼',
          to_location: '上海分部2楼',
          responsible_person: '张三',
          transfer_date: '2026-12-14',
          reason: '部门调整',
          description: '备注',
        });
      }}
    >
      {sections.flatMap((section) =>
        section.fields.map((field) =>
          field.type === 'select' ? (
            <div key={field.name}>
              <label htmlFor={field.name}>{field.label}</label>
              <select
                id={field.name}
                data-testid={`select-${field.name}`}
                defaultValue=''
              >
                <option value=''>{field.placeholder}</option>
                {(field.options ?? []).map((option) => (
                  <option
                    key={String(option.value)}
                    value={String(option.value)}
                  >
                    {option.label}
                  </option>
                ))}
              </select>
            </div>
          ) : (
            <div key={field.name}>
              <label htmlFor={field.name}>{field.label}</label>
              <input
                id={field.name}
                placeholder={field.placeholder}
                readOnly
              />
            </div>
          )
        )
      )}
      <button type='submit'>{submitText}</button>
    </form>
  ),
}));

vi.mock('react-router-dom', () => ({
  useNavigate: () => navigate,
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
  useQuery: ({ queryKey }: { queryKey?: unknown[] }) => {
    const key = Array.isArray(queryKey) ? queryKey.join('.') : String(queryKey);
    if (key.includes('assets')) {
      return { data: queryData.assets, isLoading: false };
    }
    return { data: queryData.departments, isLoading: false };
  },
  useMutation: (options: {
    mutationFn: (vars: unknown) => Promise<unknown>;
    onSuccess?: (data: unknown, vars: unknown) => void;
    onError?: (error: unknown, vars: unknown) => void;
  }) => ({
    mutateAsync: async (vars: unknown) => {
      try {
        const data = await options.mutationFn(vars);
        options.onSuccess?.(data, vars);
        return data;
      } catch (error) {
        options.onError?.(error, vars);
        throw error;
      }
    },
    isPending: false,
  }),
  useQueryClient: () => ({ invalidateQueries: vi.fn() }),
}));

vi.mock('@/store', () => ({
  useNotificationStore: () => ({ addNotification }),
}));

vi.mock('@/api/asset/asset', () => ({
  assetApi: {
    list: vi.fn().mockResolvedValue({ success: true, data: { items: queryData.assets } }),
  },
  assetTransferApi: {
    create: (...args: unknown[]) => createTransfer(...args),
  },
}));

vi.mock('@/api/hrm/department', () => ({
  departmentApi: {
    list: vi.fn().mockResolvedValue({ success: true, data: { items: queryData.departments } }),
  },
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

describe('Asset TransferPage', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    createTransfer.mockResolvedValue({ success: true, data: { id: 't1' } });
  });

  afterEach(() => {
    cleanup();
  });

  it('renders semantic labels, placeholders and submit action', () => {
    render(<TransferPage />);

    expect(screen.getByRole('heading', { name: '资产调拨' })).toBeInTheDocument();
    expect(screen.getByText('填写资产调拨信息')).toBeInTheDocument();

    expect(screen.getByText('资产')).toBeInTheDocument();
    expect(screen.getByRole('option', { name: '请选择资产' })).toBeInTheDocument();
    expect(screen.getByText('调出部门')).toBeInTheDocument();
    expect(screen.getByRole('option', { name: '请选择调出部门' })).toBeInTheDocument();
    expect(screen.getByText('调入部门')).toBeInTheDocument();
    expect(screen.getByRole('option', { name: '请选择调入部门' })).toBeInTheDocument();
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

  it('loads real assets and departments into the selects', () => {
    render(<TransferPage />);

    // 表单顺序：资产 / 调出部门 / 调入部门（后两者共用部门列表，需按 select 作用域断言）
    const [assetSelect, fromDeptSelect, toDeptSelect] = screen.getAllByRole('combobox');

    expect(
      within(assetSelect).getByRole('option', { name: 'AST-001 - 办公电脑-01' })
    ).toBeInTheDocument();
    expect(
      within(assetSelect).getByRole('option', { name: 'AST-002 - 服务器-01' })
    ).toBeInTheDocument();
    expect(within(fromDeptSelect).getByRole('option', { name: '研发部' })).toBeInTheDocument();
    expect(within(fromDeptSelect).getByRole('option', { name: '市场部' })).toBeInTheDocument();
    expect(within(toDeptSelect).getByRole('option', { name: '研发部' })).toBeInTheDocument();
    expect(within(toDeptSelect).getByRole('option', { name: '市场部' })).toBeInTheDocument();
  });

  it('submits a real transfer payload with resolved department names and navigates on success', async () => {
    render(<TransferPage />);

    fireEvent.click(screen.getByRole('button', { name: '提交调拨' }));

    await waitFor(() => expect(createTransfer).toHaveBeenCalledTimes(1));

    expect(createTransfer).toHaveBeenCalledWith(
      expect.objectContaining({
        asset_id: 'a1',
        from_department_id: 'd1',
        from_department: '研发部',
        to_department_id: 'd2',
        to_department: '市场部',
        from_location: '北京总部3楼',
        to_location: '上海分部2楼',
        responsible_person: '张三',
        transfer_date: '2026-12-14',
        reason: '部门调整',
        description: '备注',
      })
    );

    expect(addNotification).toHaveBeenCalledWith(expect.objectContaining({ type: 'success' }));
    expect(navigate).toHaveBeenCalled();
  });
});
