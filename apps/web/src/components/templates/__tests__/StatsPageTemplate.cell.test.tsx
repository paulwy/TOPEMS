import React from 'react';
import { describe, expect, it, vi } from 'vitest';

import { renderStatsTableCell } from '../statsTableCell';

describe('renderStatsTableCell', () => {
  it('直接渲染 ReactNode 单元格，不执行字符串化', () => {
    const node = <span data-testid='chip'>重要价值客户</span>;
    const result = renderStatsTableCell(
      { id: 'segment', label: '分群', field: 'segment' },
      { segment: node }
    );

    expect(React.isValidElement(result)).toBe(true);
    expect(result).toBe(node);
  });

  it('优先使用列级 render，并把字段值和整行传入', () => {
    const render = vi.fn((value: unknown, row: Record<string, unknown>) => (
      <span>{`${String(value)}-${String(row.id)}`}</span>
    ));
    const row = { id: 'customer-1', segment: 'champion' };

    const result = renderStatsTableCell(
      { id: 'segment', label: '分群', field: 'segment', render },
      row
    );

    expect(render).toHaveBeenCalledWith('champion', row);
    expect(React.isValidElement(result)).toBe(true);
  });

  it('将空值渲染为空字符串，将原始值转为文本', () => {
    expect(
      renderStatsTableCell({ id: 'empty', label: '空', field: 'empty' }, { empty: null })
    ).toBe('');
    expect(renderStatsTableCell({ id: 'count', label: '数量', field: 'count' }, { count: 3 })).toBe(
      '3'
    );
  });
});
