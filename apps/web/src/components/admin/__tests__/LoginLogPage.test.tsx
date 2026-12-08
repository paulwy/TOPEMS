import { render, screen, waitFor, fireEvent } from '@testing-library/react';
import { vi } from 'vitest';
import LoginLogPage from '@/components/admin/LoginLogPage';

const { loginLogApiMock } = vi.hoisted(() => ({
  loginLogApiMock: {
    list: vi.fn(),
    get: vi.fn(),
    remove: vi.fn(),
    batchRemove: vi.fn(),
  },
}));

vi.mock('@/api/admin/loginLogs', () => ({ loginLogApi: loginLogApiMock }));

const LOGS = [
  {
    id: 'log-1',
    tenant_id: 't-1',
    user_id: 'u-1',
    username: 'alice',
    ip_address: '10.0.0.1',
    user_agent: 'Chrome/120',
    status: 'success',
    error_message: null,
    login_time: '2026-12-08T01:00:00Z',
    created_at: '2026-12-08T01:00:00Z',
  },
  {
    id: 'log-2',
    tenant_id: 't-1',
    user_id: null,
    username: 'bob',
    ip_address: '10.0.0.2',
    user_agent: 'Firefox/121',
    status: 'failed',
    error_message: '密码错误',
    login_time: '2026-12-08T02:00:00Z',
    created_at: '2026-12-08T02:00:00Z',
  },
];

beforeEach(() => {
  loginLogApiMock.list.mockReset().mockResolvedValue({
    items: LOGS,
    total: 2,
    page: 1,
    page_size: 10,
  });
  loginLogApiMock.remove.mockReset().mockResolvedValue(undefined);
  loginLogApiMock.batchRemove.mockReset().mockResolvedValue(undefined);
});

describe('LoginLogPage', () => {
  it('renders login records from GET /login-log/logs', async () => {
    render(<LoginLogPage />);
    expect(await screen.findByText('alice')).toBeInTheDocument();
    expect(screen.getByText('bob')).toBeInTheDocument();
    expect(screen.getByText('10.0.0.1')).toBeInTheDocument();
    expect(loginLogApiMock.list).toHaveBeenCalledWith(
      expect.objectContaining({ page: 1, page_size: 10 })
    );
  });

  it('sends filters as backend query params', async () => {
    render(<LoginLogPage />);
    await screen.findByText('alice');

    fireEvent.change(screen.getByLabelText('用户名'), { target: { value: ' ali ' } });
    fireEvent.click(screen.getByRole('button', { name: '查询' }));

    await waitFor(() =>
      expect(loginLogApiMock.list).toHaveBeenLastCalledWith(
        expect.objectContaining({ username: 'ali', page: 1 })
      )
    );
  });

  it('deletes a single record via DELETE /login-log/logs/{id}', async () => {
    render(<LoginLogPage />);
    await screen.findByText('alice');

    fireEvent.click(screen.getAllByLabelText('删除')[0]);
    expect(await screen.findByText('删除登录记录')).toBeInTheDocument();
    fireEvent.click(screen.getAllByRole('button', { name: '删除' }).pop() as HTMLElement);

    await waitFor(() => expect(loginLogApiMock.remove).toHaveBeenCalledWith('log-1'));
  });

  it('batch deletes selected records via POST batch-delete', async () => {
    render(<LoginLogPage />);
    await screen.findByText('alice');

    // 第 0 个 checkbox 是表头全选，第 1 个是第一行
    fireEvent.click(screen.getAllByRole('checkbox')[1]);
    fireEvent.click(screen.getByRole('button', { name: '批量删除' }));

    expect(await screen.findByText('批量删除登录记录')).toBeInTheDocument();
    fireEvent.click(screen.getAllByRole('button', { name: '删除' }).pop() as HTMLElement);

    await waitFor(() => expect(loginLogApiMock.batchRemove).toHaveBeenCalledWith(['log-1']));
  });
});
