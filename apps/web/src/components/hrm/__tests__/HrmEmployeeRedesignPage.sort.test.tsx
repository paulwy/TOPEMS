import React from 'react';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { fireEvent, render, screen, waitFor } from '@testing-library/react';
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { MemoryRouter } from 'react-router-dom';

import HrmEmployeeRedesignPage from '../HrmEmployeeRedesignPage';

const { listMock, statsMock } = vi.hoisted(() => ({
  listMock: vi.fn(),
  statsMock: vi.fn(),
}));

vi.mock('@/api/hrm/employee', () => ({
  employeeApi: {
    list: listMock,
    stats: statsMock,
    create: vi.fn(),
    update: vi.fn(),
    delete: vi.fn(),
  },
}));

vi.mock('@/api/hrm/department', () => ({
  departmentApi: {
    list: vi.fn(async () => ({ code: 200, data: { items: [], total: 0 } })),
  },
}));

const employees = [
  {
    id: 'e1',
    emp_no: 'EMP-001',
    name: '张三',
    department_name: '技术部',
    status: 'active',
  },
  {
    id: 'e2',
    emp_no: 'EMP-002',
    name: '李四',
    department_name: '技术部',
    status: 'active',
  },
];

const renderPage = () => {
  const queryClient = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  return render(
    <QueryClientProvider client={queryClient}>
      <MemoryRouter>
        <HrmEmployeeRedesignPage />
      </MemoryRouter>
    </QueryClientProvider>
  );
};

describe('员工管理列表排序', () => {
  beforeEach(() => {
    listMock.mockReset();
    statsMock.mockReset();
    listMock.mockResolvedValue({ code: 200, data: { items: employees, total: employees.length } });
    statsMock.mockResolvedValue({
      code: 200,
      data: { total: 2, active: 2, probation: 0, resigned: 0, monthly_salary_total: 0 },
    });
  });

  it('首屏请求默认带工号升序，且不做前端重排', async () => {
    renderPage();

    await waitFor(() => expect(listMock).toHaveBeenCalledTimes(1));
    // 默认口径：sort_by=employee_number & sort_order=asc
    expect(listMock.mock.calls[0][0]).toMatchObject({
      page: 1,
      sort_by: 'employee_number',
      sort_order: 'asc',
    });

    // 顺序完全由后端给（服务端排序），页面不二次排序
    const empNoCells = await screen.findAllByText(/EMP-00\d/);
    expect(empNoCells.map((cell) => cell.textContent)).toEqual(['EMP-001', 'EMP-002']);
  });

  it('点击工号列头切换为降序，并回到第 1 页重新请求', async () => {
    renderPage();

    await waitFor(() => expect(listMock).toHaveBeenCalledTimes(1));

    const [empNoHeader] = screen.getAllByRole('columnheader');
    fireEvent.click(empNoHeader);

    await waitFor(() => expect(listMock).toHaveBeenCalledTimes(2));
    expect(listMock.mock.calls[1][0]).toMatchObject({
      page: 1,
      sort_by: 'employee_number',
      sort_order: 'desc',
    });
  });
});
