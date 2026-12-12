import { describe, it, expect } from 'vitest';
import { render, screen } from '@testing-library/react';
import '@testing-library/jest-dom';

import { Pagination } from '../Pagination';

describe('Pagination', () => {
  it('renders with current page and total pages', () => {
    render(
      <Pagination
        current={1}
        total={10}
        onChange={() => {}}
      />
    );

    expect(screen.getByText('1')).toBeInTheDocument();
  });

  it('renders with total items', () => {
    render(
      <Pagination
        current={1}
        total={10}
        totalItems={100}
        showTotal={true}
        onChange={() => {}}
      />
    );

    expect(screen.getByText(/共/)).toBeInTheDocument();
    expect(screen.getByText(/100/)).toBeInTheDocument();
  });

  it('renders with page size changer', () => {
    render(
      <Pagination
        current={1}
        total={10}
        pageSize={10}
        showSizeChanger={true}
        onPageSizeChange={() => {}}
        onChange={() => {}}
      />
    );

    // 每页条数选择器现在共用 PageSizeSelect（MUI Select），
    // 不再渲染原生 <select>，按 combobox 角色断言。
    const sizeSelect = screen.getByRole('combobox');
    expect(sizeSelect).toBeInTheDocument();
    // 展示当前档位（默认 10）；选项列表在 MUI Select 打开时才挂到 portal，
    // 这里只断言选择器本体与当前值，不依赖弹层渲染。
    expect(sizeSelect).toHaveTextContent('10');
  });
});
