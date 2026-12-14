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
  employees: [{ id: 'e1', name: '张三', employee_no: 'E001' }],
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
          from_department: '',
          to_department: 'd2',
          from_location: '',
          to_location: '上海分部2楼',
          to_responsible_id: 'e1',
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
  // 三个下拉各自一个 useQuery：按 queryKey 里是否含 employees / departments 分流
  useQuery: ({ queryKey }: { queryKey?: unknown[] }) => {
    const key = Array.isArray(queryKey) ? queryKey.map(String).join('.') : String(queryKey);
    if (key.includes('employees')) {
      return { data: queryData.employees, isLoading: false, isError: false };
    }
    if (key.includes('departments')) {
      return { data: queryData.departments, isLoading: false, isError: false };
    }
    return { data: queryData.assets, isLoading: false, isError: false };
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
}));

// 页面只允许从这里拿调拨 API（旧的 @/api/asset/asset.assetTransferApi 指向已下线的
// /assets/transfers，404 缺口已在本批删除）
vi.mock('@/api/asset/transfer', () => ({
  assetTransferApi: {
    create: (...args: unknown[]) => createTransfer(...args),
  },
}));

vi.mock('@/api/hrm/department', () => ({
  departmentApi: {
    list: vi.fn().mockResolvedValue({ success: true, data: { items: queryData.departments } }),
  },
}));

vi.mock('@/api/hrm/employee', () => ({
  employeeApi: {
    list: vi.fn().mockResolvedValue({ success: true, data: { items: queryData.employees } }),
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
    expect(screen.getByRole('option', { name: '留空取资产当前值' })).toBeInTheDocument();
    expect(screen.getByText('调入部门')).toBeInTheDocument();
    expect(screen.getByRole('option', { name: '请选择调入部门' })).toBeInTheDocument();
    expect(screen.getByText('调出位置')).toBeInTheDocument();
    expect(screen.getByText('调入位置')).toBeInTheDocument();
    expect(screen.getByPlaceholderText('请输入调入位置')).toBeInTheDocument();
    expect(screen.getByText('调拨日期')).toBeInTheDocument();
    // 经办人文本假字段已换成真实员工选择器
    expect(screen.queryByLabelText('经办人')).not.toBeInTheDocument();
    expect(screen.getByText('调入责任人')).toBeInTheDocument();
    expect(screen.getByRole('option', { name: '请选择调入责任人' })).toBeInTheDocument();
    expect(screen.getByText('调拨原因')).toBeInTheDocument();
    expect(screen.getByPlaceholderText('请填写调拨原因')).toBeInTheDocument();
    expect(screen.getByText('备注')).toBeInTheDocument();
    expect(screen.getByPlaceholderText('请输入备注')).toBeInTheDocument();

    expect(screen.getByRole('button', { name: '提交调拨' })).toBeInTheDocument();
    expect(screen.queryByText('提交3')).not.toBeInTheDocument();
    expect(screen.queryByPlaceholderText('请输入...')).not.toBeInTheDocument();
  });

  it('loads real assets, departments and employees into the selects', () => {
    render(<TransferPage />);

    // 表单顺序：资产 / 调出部门 / 调入部门 / 调入责任人（后三者复用各自列表，按 select 作用域断言）
    const [assetSelect, fromDeptSelect, toDeptSelect, responsibleSelect] =
      screen.getAllByRole('combobox');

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
    expect(within(responsibleSelect).getByRole('option', { name: '张三' })).toBeInTheDocument();
  });

  it('submits a real transfer payload with resolved names and responsible id, then navigates', async () => {
    render(<TransferPage />);

    fireEvent.click(screen.getByRole('button', { name: '提交调拨' }));

    await waitFor(() => expect(createTransfer).toHaveBeenCalledTimes(1));

    expect(createTransfer).toHaveBeenCalledWith(
      expect.objectContaining({
        asset_id: 'a1',
        // 调出侧留空：不传 id/名称，由后端按资产现状回填
        from_department_id: undefined,
        from_department: undefined,
        from_location: undefined,
        to_department_id: 'd2',
        to_department: '市场部',
        to_location: '上海分部2楼',
        to_responsible_id: 'e1',
        transfer_date: '2026-12-14',
        reason: '部门调整',
        description: '备注',
      })
    );
    // 旧口径的假字段不允许再出现在请求里
    expect(createTransfer.mock.calls[0][0]).not.toHaveProperty('responsible_person');
    expect(createTransfer.mock.calls[0][0]).not.toHaveProperty('responsible_id');

    expect(addNotification).toHaveBeenCalledWith(expect.objectContaining({ type: 'success' }));
    expect(navigate).toHaveBeenCalled();
  });

  it('treats backend success:false as failure and does not navigate', async () => {
    createTransfer.mockResolvedValue({
      success: false,
      message: '调出与调入的部门或位置必须至少有一项不同',
    });

    render(<TransferPage />);
    fireEvent.click(screen.getByRole('button', { name: '提交调拨' }));

    await waitFor(() =>
      expect(addNotification).toHaveBeenCalledWith(expect.objectContaining({ type: 'error' }))
    );
    expect(navigate).not.toHaveBeenCalled();
  });
});
