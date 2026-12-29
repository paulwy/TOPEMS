import React, { useState } from 'react';
import styles from './DataTable.module.css';
import { clsx as cx, clsx } from 'clsx';
import { useTranslation } from 'react-i18next';
import { ArrowUpDown, ChevronDown, ChevronUp } from 'lucide-react';
import { EmptyState } from '../feedback';

export type DataTableAlign = 'left' | 'center' | 'right';

/**
 * 行点击需跳过的交互元素：命中即视为“操作”而非“选中/打开详情”。
 * 覆盖原生控件 + ARIA 按钮/链接 + 显式忽略标记。
 */
const ROW_CLICK_IGNORE_SELECTOR = [
  'button',
  'a',
  'input',
  'select',
  'textarea',
  'label',
  '[role="button"]',
  '[role="link"]',
  '[role="menuitem"]',
  '[data-row-click-ignore]',
].join(', ');

function isInteractiveTarget(target: EventTarget | null): boolean {
  return target instanceof Element && target.closest(ROW_CLICK_IGNORE_SELECTOR) !== null;
}

export interface DataTableColumn<T> {
  key: string;
  header: React.ReactNode;
  width?: string | number;
  align?: DataTableAlign;
  sortable?: boolean;
  render?: (row: T, index: number) => React.ReactNode;
  /**
   * 写操作列标记（批 12）：标记为 true 的列（通常是操作列）由 ListPageTemplate
   * 在调用方无 writePermission 时整列隐藏；未标记的列行为不变（默认不参与过滤）。
   */
  writeOnly?: boolean;
}

export interface DataTableProps<T> extends React.TableHTMLAttributes<HTMLTableElement> {
  columns: DataTableColumn<T>[];
  data: T[];
  rowKey: keyof T | ((row: T) => string);
  loading?: boolean;
  selectable?: boolean;
  selectedKeys?: string[];
  onSelectionChange?: (keys: string[]) => void;
  emptyTitle?: string;
  emptyDescription?: string;
  emptyAction?: { label: string; onClick: () => void; icon?: React.ReactNode };
  onRowClick?: (row: T) => void;
  sort?: { key: string; direction: 'asc' | 'desc' } | null;
  onSort?: (key: string, direction: 'asc' | 'desc') => void;
  /** 操作区（不传递给 DOM 元素） */
  action?: React.ReactNode;
}

export function DataTable<T extends object>({
  columns,
  data,
  rowKey,
  loading = false,
  selectable = false,
  selectedKeys = [],
  onSelectionChange,
  emptyTitle,
  emptyDescription,
  emptyAction,
  onRowClick,
  sort,
  onSort,
  className,

  action: _action, // 显式排除 action，避免传递给非 form 元素
  ...rest
}: DataTableProps<T>) {
  const { t } = useTranslation();
  const resolvedEmptyTitle = emptyTitle ?? t('components.data_table.empty_title');
  const resolvedEmptyDescription = emptyDescription ?? t('components.data_table.empty_description');
  const [internalSelected, setInternalSelected] = useState<string[]>([]);
  const currentSelected = selectedKeys ?? internalSelected;

  const getRowId = (row: T) => {
    if (typeof rowKey === 'function') return rowKey(row);
    return String(row[rowKey as keyof T]);
  };

  const handleSelect = (id: string) => {
    const next = currentSelected.includes(id)
      ? currentSelected.filter((k) => k !== id)
      : [...currentSelected, id];
    if (onSelectionChange) {
      onSelectionChange(next);
    } else {
      setInternalSelected(next);
    }
  };

  const handleSelectAll = () => {
    const allIds = data.map(getRowId);
    const next = currentSelected.length === allIds.length ? [] : allIds;
    if (onSelectionChange) {
      onSelectionChange(next);
    } else {
      setInternalSelected(next);
    }
  };

  const handleSort = (column: DataTableColumn<T>) => {
    if (!column.sortable || !onSort) return;
    const current = sort?.key === column.key ? sort.direction : null;
    const nextDirection = current === 'asc' ? 'desc' : 'asc';
    onSort(column.key, nextDirection);
  };

  const alignStyle = (align?: DataTableAlign): React.CSSProperties => ({
    textAlign: align ?? 'left',
  });

  const cellPadding = { padding: 'var(--space-3) var(--space-4)' };

  return (
    <div
      className={cx(clsx('redesign-data-table', className), styles.il1)}
      {...rest}
    >
      <table className={styles.il2}>
        <thead>
          <tr className={styles.il3}>
            {selectable && (
              <th className={styles.il4}>
                <input
                  type='checkbox'
                  aria-label={t('common.ui.select_all_rows')}
                  checked={data.length > 0 && currentSelected.length === data.length}
                  ref={(el) => {
                    if (el)
                      el.indeterminate =
                        currentSelected.length > 0 && currentSelected.length < data.length;
                  }}
                  onChange={handleSelectAll}
                  className={styles.il5}
                />
              </th>
            )}
            {columns.map((column) => (
              <th
                key={column.key}
                style={{
                  ...cellPadding,
                  width: column.width,
                  borderBottom: '1px solid var(--border-default)',
                  fontFamily: 'var(--font-ui)',
                  fontSize: 'var(--type-xs)',
                  fontWeight: 'var(--font-weight-semibold)',
                  letterSpacing: 'var(--tracking-wider)',
                  textTransform: 'uppercase',
                  color: 'var(--text-secondary)',
                  whiteSpace: 'nowrap',
                  cursor: column.sortable ? 'pointer' : 'default',
                  userSelect: 'none',
                  ...alignStyle(column.align),
                }}
                onClick={() => handleSort(column)}
              >
                <span className={styles.il6}>
                  {column.header}
                  {column.sortable && (
                    <span className={styles.il7}>
                      {sort?.key === column.key ? (
                        sort.direction === 'asc' ? (
                          <ChevronUp size={14} />
                        ) : (
                          <ChevronDown size={14} />
                        )
                      ) : (
                        <ArrowUpDown size={14} />
                      )}
                    </span>
                  )}
                </span>
              </th>
            ))}
          </tr>
        </thead>
        <tbody>
          {loading
            ? Array.from({ length: 6 }).map((_, i) => (
                <tr key={`skeleton-${i}`}>
                  {selectable && (
                    <td className={styles.il8}>
                      <div className={cx('skeleton', styles.il9)} />
                    </td>
                  )}
                  {columns.map((column) => (
                    <td
                      key={column.key}
                      className={styles.il10}
                    >
                      <div
                        className='skeleton'
                        style={{ width: `${60 + (i % 3) * 20}%`, height: '16px' }}
                      />
                    </td>
                  ))}
                </tr>
              ))
            : data.map((row, index) => {
                const id = getRowId(row);
                const isSelected = currentSelected.includes(id);
                return (
                  <tr
                    key={id}
                    onClick={(event) => {
                      // 点行内按钮/链接/输入时不触发整行点击（否则“删除”会先跳详情）
                      if (isInteractiveTarget(event.target)) return;
                      onRowClick?.(row);
                    }}
                    style={{
                      backgroundColor: isSelected ? 'var(--surface-3)' : undefined,
                      borderLeft: isSelected
                        ? '3px solid var(--accent-primary)'
                        : '3px solid transparent',
                      cursor: onRowClick ? 'pointer' : 'default',
                      transition: 'background-color var(--duration-fast) var(--ease-out)',
                    }}
                    className='redesign-data-table-row'
                    data-selected={isSelected}
                  >
                    {selectable && (
                      <td
                        className={styles.il11}
                        onClick={(e) => e.stopPropagation()}
                      >
                        <input
                          type='checkbox'
                          aria-label={`Select row ${id}`}
                          checked={isSelected}
                          onChange={() => handleSelect(id)}
                          className={styles.il12}
                        />
                      </td>
                    )}
                    {columns.map((column) => (
                      <td
                        key={column.key}
                        className={styles.il13}
                        // 操作列整格阻止冒泡：点按钮以外的空白处也不跳详情
                        onClick={
                          column.writeOnly || column.key === 'actions'
                            ? (event) => event.stopPropagation()
                            : undefined
                        }
                      >
                        {column.render
                          ? column.render(row ?? ({} as T), index)
                          : String(((row ?? {})[column.key as keyof T] as React.ReactNode) ?? '')}
                      </td>
                    ))}
                  </tr>
                );
              })}
        </tbody>
      </table>

      {!loading && data.length === 0 && (
        <EmptyState
          variant='data'
          title={resolvedEmptyTitle}
          description={resolvedEmptyDescription}
          action={emptyAction}
        />
      )}
    </div>
  );
}
