import { render, screen, waitFor, fireEvent } from '@testing-library/react';
import { vi } from 'vitest';
import CompanyScopeDialog from '@/components/iam/CompanyScopeDialog';

const { companyScopeApiMock, companyApiMock } = vi.hoisted(() => ({
  companyScopeApiMock: { get: vi.fn(), update: vi.fn() },
  companyApiMock: { list: vi.fn() },
}));

vi.mock('@/api/iam/companyScopes', () => ({ companyScopeApi: companyScopeApiMock }));
vi.mock('@/api/hrm/company', () => ({ companyApi: companyApiMock }));

const USER = { id: 'u-1', username: 'alice' };

const companies = {
  data: {
    items: [
      { id: 'c-1', tenant_id: 't-1', code: 'CN01', name: '华东公司' },
      { id: 'c-2', tenant_id: 't-1', code: 'CN02', name: '华南公司' },
    ],
    total: 2,
    page: 1,
    pagesize: 100,
    total_pages: 1,
  },
};

beforeEach(() => {
  companyScopeApiMock.get.mockReset();
  companyScopeApiMock.update.mockReset().mockResolvedValue({ success: true, data: null });
  companyApiMock.list.mockReset().mockResolvedValue(companies);
});

describe('CompanyScopeDialog', () => {
  it('loads existing scopes from GET company-scopes', async () => {
    companyScopeApiMock.get.mockResolvedValue({
      success: true,
      data: {
        user_id: 'u-1',
        tenant_id: 't-1',
        scopes: [
          {
            company_id: 'c-1',
            company_code: 'CN01',
            company_name: '华东公司',
            access_level: 'write',
          },
        ],
      },
    });

    render(
      <CompanyScopeDialog
        open
        user={USER}
        onClose={vi.fn()}
      />
    );

    expect(await screen.findByText('CN01')).toBeInTheDocument();
    expect(screen.getByText('华东公司')).toBeInTheDocument();
    expect(companyScopeApiMock.get).toHaveBeenCalledWith('u-1');
  });

  it('saves the full scope list via PUT', async () => {
    companyScopeApiMock.get.mockResolvedValue({
      success: true,
      data: {
        user_id: 'u-1',
        tenant_id: 't-1',
        scopes: [
          {
            company_id: 'c-1',
            company_code: 'CN01',
            company_name: '华东公司',
            access_level: 'read',
          },
        ],
      },
    });

    render(
      <CompanyScopeDialog
        open
        user={USER}
        onClose={vi.fn()}
      />
    );
    await screen.findByText('CN01');

    fireEvent.click(screen.getByRole('button', { name: '保存' }));

    await waitFor(() =>
      expect(companyScopeApiMock.update).toHaveBeenCalledWith('u-1', [
        { company_id: 'c-1', access_level: 'read' },
      ])
    );
  });

  it('warns about fail-closed when no scope is configured', async () => {
    companyScopeApiMock.get.mockResolvedValue({
      success: true,
      data: { user_id: 'u-1', tenant_id: 't-1', scopes: [] },
    });

    render(
      <CompanyScopeDialog
        open
        user={USER}
        onClose={vi.fn()}
      />
    );

    expect(await screen.findByText(/当前未配置任何主体范围/)).toBeInTheDocument();
    expect(screen.getByText('尚未配置主体范围')).toBeInTheDocument();
  });
});
