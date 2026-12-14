import React from 'react';
import { describe, expect, it, vi } from 'vitest';
import { fireEvent, renderWithProviders, screen, waitFor } from '@/__tests__/test-utils';

// 本文件验证真实 ListPageTemplate 的分页契约，解除 setup-mocks 的全局替身。
vi.unmock('@/components/templates/ListPageTemplate');

import { ListPageTemplate } from '@/components/templates/ListPageTemplate';
import { Pagination } from '@/components/ui/data/Pagination';

interface Row {
  id: string;
  name: string;
}

const columns = [{ id: 'name', label: '名称' }];
const rows: Row[] = Array.from({ length: 10 }, (_, index) => ({
  id: String(index + 1),
  name: `记录 ${index + 1}`,
}));

describe('ListPageTemplate 分页契约', () => {
  it('1-based：首屏显示第一页，点击下一页回传 2', () => {
    const onPageChange = vi.fn();
    renderWithProviders(
      <ListPageTemplate<Row>
        columns={columns}
        data={rows}
        pagination={{
          page: 1,
          pageSize: 10,
          total: 25,
          pageBase: 1,
          onPageChange,
        }}
      />
    );

    // 旧缺陷会把 page=1 显示成 -9-0，这里直接守住该回归。
    expect(screen.queryByText(/-9/)).toBeNull();
    expect(screen.getByText(/1.*10/)).toBeInTheDocument();

    fireEvent.click(screen.getByLabelText('下一页'));
    expect(onPageChange).toHaveBeenCalledWith(2);
  });

  it('0-based：首屏显示第一页，点击下一页回传 1', () => {
    const onPageChange = vi.fn();
    renderWithProviders(
      <ListPageTemplate<Row>
        columns={columns}
        data={rows}
        pagination={{
          page: 0,
          pageSize: 10,
          total: 25,
          pageBase: 0,
          onPageChange,
        }}
      />
    );

    expect(screen.queryByText(/-9/)).toBeNull();
    fireEvent.click(screen.getByLabelText('下一页'));
    expect(onPageChange).toHaveBeenCalledWith(1);
  });

  it('第一页 / 最后一页按钮回传正确的 1-based 页码', () => {
    const onPageChange = vi.fn();
    renderWithProviders(
      <ListPageTemplate<Row>
        columns={columns}
        data={rows}
        pagination={{
          page: 2,
          pageSize: 10,
          total: 25,
          pageBase: 1,
          onPageChange,
        }}
      />
    );

    fireEvent.click(screen.getByLabelText('第一页'));
    fireEvent.click(screen.getByLabelText('最后一页'));

    expect(onPageChange).toHaveBeenNthCalledWith(1, 1);
    expect(onPageChange).toHaveBeenNthCalledWith(2, 3);
  });

  it('删除后总数变少：越界页码自动收敛到最后一页', async () => {
    const onPageChange = vi.fn();
    renderWithProviders(
      <ListPageTemplate<Row>
        columns={columns}
        data={[]}
        pagination={{
          page: 3,
          pageSize: 10,
          total: 20,
          pageBase: 1,
          onPageChange,
        }}
      />
    );

    await waitFor(() => expect(onPageChange).toHaveBeenCalledWith(2));
  });

  it('当前页没有数据但总数大于 0 时分页条仍然渲染', () => {
    renderWithProviders(
      <ListPageTemplate<Row>
        columns={columns}
        data={[]}
        pagination={{
          page: 3,
          pageSize: 10,
          total: 25,
          pageBase: 1,
          onPageChange: vi.fn(),
        }}
      />
    );

    expect(screen.getByLabelText('下一页')).toBeInTheDocument();
  });
});

describe('自定义 Pagination 越界收敛', () => {
  it('current 超过 total 时自动回传最后一页', async () => {
    const onChange = vi.fn();
    renderWithProviders(
      <Pagination
        current={3}
        total={2}
        totalItems={20}
        onChange={onChange}
      />
    );

    await waitFor(() => expect(onChange).toHaveBeenCalledWith(2));
  });

  it('切换页码请求中 totalItems=0 时不把页码重置回第一页', () => {
    const onChange = vi.fn();
    renderWithProviders(
      <Pagination
        current={2}
        total={1}
        totalItems={0}
        onChange={onChange}
      />
    );

    expect(onChange).not.toHaveBeenCalled();
  });
});
