import React from 'react';
import { describe, expect, it, vi } from 'vitest';
import { fireEvent, renderWithProviders, screen } from '@/__tests__/test-utils';

// 验证真实模板/选择器，避免 setup-mocks 的全局替身掩盖分页契约。
vi.unmock('@/components/templates/ListPageTemplate');
vi.unmock('@/components/templates/CardListTemplate');
vi.unmock('@/components/templates/MasterDetailPageTemplate');
vi.unmock('@/components/ui/data/PageSizeSelect');

import { ListPageTemplate } from '@/components/templates/ListPageTemplate';
import { CardListTemplate } from '@/components/templates/CardListTemplate';
import { MasterDetailPageTemplate } from '@/components/templates/MasterDetailPageTemplate';
import { PageSizeSelect } from '@/components/ui/data/PageSizeSelect';

interface Row {
  id: string;
  name: string;
}

const rows: Row[] = [{ id: '1', name: '记录 1' }];
const columns = [{ id: 'name', label: '名称' }];

describe('每页条数契约', () => {
  it('ListPageTemplate 未传 onPageSizeChange 时不渲染选择器', () => {
    renderWithProviders(
      <ListPageTemplate<Row>
        columns={columns}
        data={rows}
        pagination={{ page: 1, pageSize: 10, total: 25, onPageChange: vi.fn() }}
      />
    );

    expect(screen.queryByRole('combobox')).toBeNull();
  });

  it('ListPageTemplate 传入 onPageSizeChange 时渲染选择器', () => {
    renderWithProviders(
      <ListPageTemplate<Row>
        columns={columns}
        data={rows}
        pagination={{
          page: 1,
          pageSize: 10,
          total: 25,
          onPageChange: vi.fn(),
          onPageSizeChange: vi.fn(),
        }}
      />
    );

    expect(screen.getByRole('combobox')).toBeInTheDocument();
  });

  it('ListPageTemplate 改每页条数时回到第一页（不靠 clamp 落最后一页）', () => {
    const onPageSizeChange = vi.fn();
    const onPageChange = vi.fn();
    renderWithProviders(
      <ListPageTemplate<Row>
        columns={columns}
        data={rows}
        pagination={{
          page: 3,
          pageSize: 10,
          total: 500,
          pageBase: 0,
          onPageChange,
          onPageSizeChange,
        }}
      />
    );

    const combobox = screen.getByRole('combobox');
    fireEvent.mouseDown(combobox);
    const option = screen
      .getAllByRole('option')
      .find((el) => /50/.test(el.textContent ?? ''));
    expect(option).toBeDefined();
    fireEvent.click(option as HTMLElement);

    expect(onPageSizeChange).toHaveBeenCalledWith(50);
    expect(onPageChange).toHaveBeenCalledWith(0);
  });

  it('CardListTemplate 未传 onPageSizeChange 时不渲染选择器', () => {
    renderWithProviders(
      <CardListTemplate
        data={rows as unknown as Record<string, unknown>[]}
        cardConfig={{ title: (row) => String(row.name), description: () => '' }}
        pagination={{ page: 1, pageSize: 10, total: 25, onPageChange: vi.fn() }}
      />
    );

    expect(screen.queryByRole('combobox')).toBeNull();
  });

  it('CardListTemplate 传入 onPageSizeChange 时渲染并回传新条数', async () => {
    const onPageSizeChange = vi.fn();
    const onPageChange = vi.fn();
    renderWithProviders(
      <CardListTemplate
        data={rows as unknown as Record<string, unknown>[]}
        cardConfig={{ title: (row) => String(row.name), description: () => '' }}
        pagination={{
          page: 1,
          pageSize: 10,
          total: 25,
          onPageChange,
          onPageSizeChange,
        }}
      />
    );

    fireEvent.mouseDown(screen.getByRole('combobox'));
    fireEvent.click(
      screen.getAllByRole('option').find((option) => option.getAttribute('data-value') === '20')!
    );
    expect(onPageSizeChange).toHaveBeenCalledWith(20);
    expect(onPageChange).toHaveBeenCalledWith(1);
  });

  it('MasterDetailPageTemplate 未传 onPageSizeChange 时不渲染选择器', () => {
    renderWithProviders(
      <MasterDetailPageTemplate<Row>
        title='Test'
        items={rows}
        columns={[{ field: 'name', headerName: '名称' }]}
        getRowId={(row) => row.id}
        pagination={{ page: 0, pageSize: 10, total: 25, onPageChange: vi.fn() }}
        renderDetail={() => <div>detail</div>}
      />
    );

    expect(screen.queryByRole('combobox')).toBeNull();
  });

  it('MasterDetailPageTemplate 传入 onPageSizeChange 时渲染并回传新条数', async () => {
    const onPageSizeChange = vi.fn();
    const onPageChange = vi.fn();
    renderWithProviders(
      <MasterDetailPageTemplate<Row>
        title='Test'
        items={rows}
        columns={[{ field: 'name', headerName: '名称' }]}
        getRowId={(row) => row.id}
        pagination={{ page: 0, pageSize: 10, total: 25, onPageChange, onPageSizeChange }}
        renderDetail={() => <div>detail</div>}
      />
    );

    fireEvent.mouseDown(screen.getByRole('combobox'));
    fireEvent.click(
      screen.getAllByRole('option').find((option) => option.getAttribute('data-value') === '20')!
    );
    expect(onPageSizeChange).toHaveBeenCalledWith(20);
    expect(onPageChange).toHaveBeenCalledWith(0);
  });
});

describe('PageSizeSelect', () => {
  it('选择条数时回传数字', async () => {
    const onChange = vi.fn();
    renderWithProviders(
      <PageSizeSelect
        value={10}
        onChange={onChange}
      />
    );

    fireEvent.mouseDown(screen.getByRole('combobox'));
    fireEvent.click(
      screen.getAllByRole('option').find((option) => option.getAttribute('data-value') === '20')!
    );
    expect(onChange).toHaveBeenCalledWith(20);
  });
});
