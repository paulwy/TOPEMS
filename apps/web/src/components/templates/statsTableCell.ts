import React from 'react';

export interface StatsTableCellColumn {
  id?: string;
  field?: string;
  render?: (value: unknown, row: Record<string, unknown>) => React.ReactNode;
}

export function renderStatsTableCell(
  column: StatsTableCellColumn,
  row: Record<string, unknown>
): React.ReactNode {
  const field = column.field ?? column.id;
  const value = field ? row[field] : undefined;

  if (column.render) {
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
