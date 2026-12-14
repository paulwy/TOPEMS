import React from 'react';

export interface StatsTableCellColumn {
  field?: string;
  render?: (value: unknown, row: Record<string, unknown>) => React.ReactNode;
}

export function renderStatsTableCell(
  column: StatsTableCellColumn,
  row: Record<string, unknown>
): React.ReactNode {
  const value = column.field ? row[column.field] : undefined;

  if (column.render && column.field) {
    return column.render(value, row);
  }

  if (React.isValidElement(value)) {
    return value;
  }

  if (value === null || value === undefined) {
    return '';
  }

  return String(value);
}
