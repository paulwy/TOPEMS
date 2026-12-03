import React from 'react';
import cx from 'clsx';
import styles from './ListPageTemplate.module.css';
import { useTranslation } from 'react-i18next';
import { PageHeader, type PageHeaderProps } from '../layout';
import { DataTable, type DataTableProps, type DataTableColumn } from '../data';
import { EmptyState, ErrorState } from '../feedback';
import { useOptionalPermission } from '@/hooks/useOptionalPermission';
import { useLocation, useNavigate } from 'react-router-dom';
import { resolveDetailPathPattern } from '@/routes/detailPathMap';

export interface ListPageTemplateProps<T extends object> extends Omit<
  React.HTMLAttributes<HTMLDivElement>,
  'title'
> {
  header: PageHeaderProps;
  toolbar?: React.ReactNode;
  columns: DataTableColumn<T>[];
  data: T[];
  rowKey: keyof T | ((row: T) => string);
  loading?: boolean;
  error?: string | null;
  /** 错误态重试回调；提供时错误条升级为带重试按钮的 ErrorState */
  onRefresh?: () => void;
  emptyTitle?: string;
  emptyDescription?: string;
  emptyAction?: { label: string; onClick: () => void; icon?: React.ReactNode };
  tableProps?: Omit<DataTableProps<T>, 'columns' | 'data' | 'rowKey'>;
  footer?: React.ReactNode;
  /** 操作区（不传递给 DOM 元素） */
  action?: React.ReactNode;
  /**
   * 写操作权限码（批 12）：提供时按 checkPermission 判定，
   * 无权限则隐藏所有 writeOnly 列（操作列），未提供时不过滤（默认行为不变）。
   */
  writePermission?: string;
}

export function ListPageTemplate<T extends object>({
  header,
  toolbar,
  columns,
  data,
  rowKey,
  loading = false,
  error = null,
  onRefresh,
  emptyTitle,
  emptyDescription,
  emptyAction,
  tableProps,
  footer,
  className,

  action: _action, // 显式排除 action，避免传递给非 form 元素
  writePermission,
  ...rest
}: ListPageTemplateProps<T>) {
  const { t } = useTranslation();
  // 批 14：改用无 AuthProvider 依赖的判定（无权限信息时放行），避免模板级 hook 把
  // 所有使用 ListPageTemplate 的页面测试打成必须挂 Provider。
  const { checkPermission } = { checkPermission: useOptionalPermission() };
  // 批 12：写操作列按权限收敛。writePermission 未提供 → canWrite 恒 true → 不过滤，
  // 保证存量页面零回归。
  const canWrite = !writePermission || checkPermission(writePermission);
  const visibleColumns = canWrite ? columns : columns.filter((c) => !c.writeOnly);
  // 详情路由兜底：未显式提供 tableProps.onRowClick 时，若当前列表路径配有 `<路径>/:id`
  // 详情路由，则行点击直接进详情页（与 templates/ListPageTemplate 的兜底规则一致）。
  const location = useLocation();
  const navigate = useNavigate();
  const resolvedOnRowClick = React.useMemo<DataTableProps<T>['onRowClick']>(() => {
    if (tableProps?.onRowClick) return tableProps.onRowClick;
    const pattern = resolveDetailPathPattern(location.pathname);
    if (!pattern) return undefined;
    const basePath = pattern.replace(/\/:id$/, '');
    return (row: T) => {
      const id =
        typeof rowKey === 'function'
          ? rowKey(row)
          : (row as Record<string, unknown>)[rowKey as string];
      if (id === undefined || id === null || id === '') return;
      navigate(`${basePath}/${encodeURIComponent(String(id))}`);
    };
  }, [tableProps?.onRowClick, location.pathname, navigate, rowKey]);
  return (
    <div
      className={cx(className, styles.il1)}
      {...rest}
    >
      <PageHeader {...header} />

      {error && onRefresh ? (
        <ErrorState
          message={error}
          onRetry={onRefresh}
        />
      ) : error ? (
        <div
          style={{
            padding: 'var(--space-4)',
            color: 'var(--error-text)',
            backgroundColor: 'color-mix(in srgb, var(--error-500) 8%, transparent)',
            border: '1px solid color-mix(in srgb, var(--error-500) 30%, transparent)',
            borderRadius: 'var(--radius-sm)',
          }}
        >
          {error}
        </div>
      ) : null}

      {toolbar && <div className={styles.il2}>{toolbar}</div>}

      {data.length === 0 && !loading && !error ? (
        <EmptyState
          variant='data'
          title={emptyTitle ?? t('components.data_table.empty_title')}
          description={emptyDescription ?? t('components.data_table.empty_description')}
          action={emptyAction}
        />
      ) : (
        <DataTable<T>
          columns={visibleColumns}
          data={data}
          rowKey={rowKey}
          loading={loading}
          emptyTitle={emptyTitle}
          emptyDescription={emptyDescription}
          emptyAction={emptyAction}
          {...tableProps}
          onRowClick={resolvedOnRowClick}
        />
      )}

      {footer}
    </div>
  );
}
