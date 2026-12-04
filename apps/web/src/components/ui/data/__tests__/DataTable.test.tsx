import { describe, it, expect, vi } from 'vitest';
import { fireEvent, render, screen } from '@testing-library/react';
import '@testing-library/jest-dom';

import { DataTable, type DataTableColumn } from '../DataTable';

interface TestRow {
  id: string;
  name: string;
  status: 'active' | 'inactive';
}

const columns: DataTableColumn<TestRow>[] = [
  {
    key: 'name',
    header: '姓名',
  },
  {
    key: 'status',
    header: '状态',
    render: (row) => row.status,
  },
];

const data: TestRow[] = [
  { id: '1', name: '张三', status: 'active' },
  { id: '2', name: '李四', status: 'inactive' },
];

describe('DataTable', () => {
  it('renders table with data', () => {
    render(
      <DataTable
        columns={columns}
        data={data}
        rowKey='id'
      />
    );

    expect(screen.getByText('姓名')).toBeInTheDocument();
    expect(screen.getByText('状态')).toBeInTheDocument();
    expect(screen.getByText('张三')).toBeInTheDocument();
    expect(screen.getByText('李四')).toBeInTheDocument();
  });

  it('renders loading state', () => {
    render(
      <DataTable
        columns={columns}
        data={[]}
        rowKey='id'
        loading={true}
      />
    );

    // 骨架屏应该显示
    const skeletonElements = document.querySelectorAll('.skeleton');
    expect(skeletonElements.length).toBeGreaterThan(0);
  });

  it('renders empty state', () => {
    render(
      <DataTable
        columns={columns}
        data={[]}
        rowKey='id'
        emptyTitle='暂无数据'
        emptyDescription='当前列表为空'
      />
    );

    expect(screen.getByText('暂无数据')).toBeInTheDocument();
    expect(screen.getByText('当前列表为空')).toBeInTheDocument();
  });

  // 回归：行内“删除/编辑”按钮曾经因冒泡触发整行 onClick，点了就跳详情。
  describe('行点击与行内操作', () => {
    interface ActionRow extends TestRow {
      onDelete: (id: string) => void;
    }

    const actionColumns: DataTableColumn<ActionRow>[] = [
      { key: 'name', header: '姓名' },
      {
        key: 'actions',
        header: '操作',
        writeOnly: true,
        render: (row) => (
          <button
            type='button'
            onClick={() => row.onDelete(row.id)}
          >
            删除
          </button>
        ),
      },
    ];

    const createRows = (onDelete: (id: string) => void): ActionRow[] =>
      data.map((row) => ({ ...row, onDelete }));

    it('点击行内按钮只执行按钮自身，不触发行点击', () => {
      const onRowClick = vi.fn();
      const onDelete = vi.fn();
      render(
        <DataTable
          columns={actionColumns}
          data={createRows(onDelete)}
          rowKey='id'
          onRowClick={onRowClick}
        />
      );

      fireEvent.click(screen.getAllByRole('button', { name: '删除' })[0]!);

      expect(onDelete).toHaveBeenCalledWith('1');
      expect(onRowClick).not.toHaveBeenCalled();
    });

    it('点击操作列空白区域不触发行点击', () => {
      const onRowClick = vi.fn();
      render(
        <DataTable
          columns={actionColumns}
          data={createRows(() => {})}
          rowKey='id'
          onRowClick={onRowClick}
        />
      );

      const cell = screen.getAllByRole('button', { name: '删除' })[0]!.closest('td')!;
      fireEvent.click(cell);

      expect(onRowClick).not.toHaveBeenCalled();
    });

    it('点击普通单元格仍触发行点击', () => {
      const onRowClick = vi.fn();
      render(
        <DataTable
          columns={actionColumns}
          data={createRows(() => {})}
          rowKey='id'
          onRowClick={onRowClick}
        />
      );

      fireEvent.click(screen.getByText('张三'));

      expect(onRowClick).toHaveBeenCalledWith(expect.objectContaining({ id: '1' }));
    });
  });
});
