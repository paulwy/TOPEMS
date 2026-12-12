import React, { useCallback, useMemo } from 'react';
import { useTranslation } from 'react-i18next';
import { useQueryClient } from '@tanstack/react-query';
import { ListPageTemplate } from '@/components/templates';
import type { ColumnDef } from '@/components/templates';
import type { CrudOperations } from '@/hooks';
import { usePermission } from '@/hooks/usePermission';
import { formatDateTime, parseDate } from '@/utils/date';
import { useNotificationStore } from '@/store';
import { vehicleApi } from '@/api/erp/core';
import type { PaginationParams } from '@/api/erp/core/types';

interface VehicleRecord {
  id: string;
  plate_number: string;
  brand?: string;
  model?: string;
  status: string;
  driver?: string;
  deleted_at?: string | null;
}

/** 车辆范围筛选的稳定 id：在用 / 含已删除 / 只看已删除 */
const DELETED_SCOPE_FILTER_ID = 'deleted_scope';

/** 走项目统一的 `YYYY-MM-DD HH:mm:ss` 口径（`@/utils/date`），不再随浏览器 locale 漂移。 */
const formatCellDateTime = (value?: string | null): string => {
  if (!value) return '-';
  const parsed = parseDate(value);
  return parsed ? formatDateTime(parsed) : value;
};

export const VehicleManagementPage: React.FC = () => {
  const { t } = useTranslation('oa');
  const { canDeleteModule } = usePermission();
  const queryClient = useQueryClient();
  const addNotification = useNotificationStore((state) => state.addNotification);

  // 已删数据属管理员视野：后端列表的回收站口径与还原入口同一判据（超管或 `erp:delete`），
  // 前端按同一判据决定是否露出筛选与还原列，避免「有按钮但接口必然 403」。
  const canSeeDeleted = canDeleteModule('erp');

  const crudApi: CrudOperations<VehicleRecord> = useMemo(
    () => ({
      list: async (params) => {
        const r = await vehicleApi.list(params as PaginationParams);
        return { success: r.success, code: r.code, message: r.message, data: r.data };
      },
      get: async (id) => {
        const r = await vehicleApi.get(id);
        return { success: r.success, code: r.code, message: r.message, data: r.data };
      },
      create: async (data) => {
        const r = await vehicleApi.create(data as Parameters<typeof vehicleApi.create>[0]);
        return { success: r.success, code: r.code, message: r.message, data: r.data };
      },
      update: async (id, data) => {
        const r = await vehicleApi.update(id, data as Parameters<typeof vehicleApi.update>[1]);
        return { success: r.success, code: r.code, message: r.message, data: r.data };
      },
      delete: async (id) => {
        const r = await vehicleApi.delete(id);
        return { success: r.success, code: r.code, message: r.message, data: r.data };
      },
    }),
    []
  );

  const handleRestore = useCallback(
    async (row: VehicleRecord) => {
      const r = await vehicleApi.restore(row.id);
      if (r.success) {
        addNotification({
          title: t('oa.vehicle_management_page.k15'),
          message: row.plate_number,
          type: 'success',
        });
        await queryClient.invalidateQueries({ queryKey: ['oa-vehicles'] });
      } else {
        addNotification({
          title: t('oa.vehicle_management_page.k16'),
          message: r.message,
          type: 'error',
        });
      }
    },
    [addNotification, queryClient, t]
  );

  const columns: ColumnDef<VehicleRecord>[] = useMemo(() => {
    const base: ColumnDef<VehicleRecord>[] = [
      { id: 'plate_number', label: t('oa.vehicle_management_page.k2'), width: 140 },
      { id: 'brand', label: t('oa.vehicle_management_page.k3'), width: 120 },
      { id: 'model', label: t('oa.vehicle_management_page.k4'), width: 140 },
      { id: 'status', label: t('oa.vehicle_management_page.k5'), width: 120 },
      { id: 'driver', label: t('oa.vehicle_management_page.k6'), width: 120 },
    ];
    if (!canSeeDeleted) return base;
    return [
      ...base,
      {
        id: 'deleted_at',
        label: t('oa.vehicle_management_page.k13'),
        width: 180,
        render: (row) => formatCellDateTime(row.deleted_at),
      },
    ];
  }, [canSeeDeleted, t]);

  return (
    <ListPageTemplate<VehicleRecord>
      title={t('oa.vehicle_management_page.k0')}
      data={[]}
      crud={{
        api: crudApi,
        queryKey: 'oa-vehicles',
        // 模板默认按 `keyword` 传搜索词，而 ERP 车辆接口取 `search`；这里显式收口，
        // 同时把「车辆范围」筛选翻译成后端的 include_deleted / only_deleted。
        transformParams: (params) => {
          const scope = (params.filters as Record<string, unknown> | undefined)?.[
            DELETED_SCOPE_FILTER_ID
          ];
          return {
            page: params.page,
            page_size: params.pageSize,
            ...(params.search ? { search: params.search } : {}),
            ...(scope === 'all' ? { include_deleted: true } : {}),
            ...(scope === 'deleted' ? { only_deleted: true } : {}),
          };
        },
        rowActions: [
          {
            key: 'restore',
            label: t('oa.vehicle_management_page.k14'),
            show: (row: VehicleRecord) => Boolean(row.deleted_at),
            onClick: (row: VehicleRecord) => {
              void handleRestore(row);
            },
          },
        ],
      }}
      filters={
        canSeeDeleted
          ? [
              {
                id: DELETED_SCOPE_FILTER_ID,
                label: t('oa.vehicle_management_page.k9'),
                type: 'select',
                options: [
                  { value: 'active', label: t('oa.vehicle_management_page.k10') },
                  { value: 'all', label: t('oa.vehicle_management_page.k11') },
                  { value: 'deleted', label: t('oa.vehicle_management_page.k12') },
                ],
              },
            ]
          : undefined
      }
      columns={columns}
      emptyMessage={t('oa.vehicle_management_page.k8')}
    />
  );
};

export default VehicleManagementPage;
