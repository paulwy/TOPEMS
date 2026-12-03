import React from 'react';
import { Chip, Tooltip } from '@mui/material';
import type { EntitySchema } from '@/schema-dsl';
import i18n from '@/i18n';

/**
 * 库存周转分析（只读）。
 *
 * 字段名严格对齐 `svc/scm/src/modules/inventory_turnover.rs` 的 InventoryTurnoverItem：
 * 该接口按「物料 × 仓库」聚合，没有 id / period / abc_category，
 * 行标识用 material_code，期间由页面上的日期筛选决定。
 */
const turnoverDaysTooltip = i18n.t('scm.inventory_turnover.k32');

export const inventoryTurnoverSchema: EntitySchema = {
  entity: 'inventoryTurnover',
  title: i18n.t('scm.inventory_turnover.k0'),
  description: i18n.t('scm.inventory_turnover.k1'),

  api: {
    module: 'scm',
    resource: 'inventoryTurnover',
  },

  // 批 16：写权限资源前缀（DB 实查存在三动作码）
  permissionResource: 'scm:inventory_turnover',

  fields: [
    {
      name: 'material_code',
      label: i18n.t('scm.inventory_turnover.k2'),
      type: 'text',
      sortable: true,
      listWidth: 150,
      renderCell: (row: Record<string, unknown>, _index: number) => {
        const style: React.CSSProperties = { fontWeight: 500 };
        return React.createElement('span', { style }, String(row.material_code ?? '-'));
      },
    },
    {
      name: 'material_name',
      label: i18n.t('scm.inventory_turnover.k3'),
      type: 'text',
      listWidth: 170,
    },
    {
      name: 'category',
      label: i18n.t('scm.inventory_turnover.k4'),
      type: 'text',
      listWidth: 110,
      renderCell: (row: Record<string, unknown>, _index: number) => {
        const value = row.category as string | undefined;
        if (!value) return '-';
        return React.createElement(Chip, {
          label: value,
          size: 'small',
          variant: 'outlined',
        });
      },
    },
    {
      name: 'warehouse_name',
      label: i18n.t('scm.inventory_turnover.k30'),
      type: 'text',
      listWidth: 120,
      renderCell: (row: Record<string, unknown>, _index: number) =>
        String(row.warehouse_name ?? '-'),
    },
    {
      name: 'ending_inventory',
      label: i18n.t('scm.inventory_turnover.k12'),
      type: 'number',
      align: 'right',
      sortable: true,
      listWidth: 110,
      renderCell: (row: Record<string, unknown>, _index: number) =>
        Number(row.ending_inventory ?? 0).toLocaleString(),
    },
    {
      name: 'inventory_value',
      label: i18n.t('scm.inventory_turnover.k31'),
      type: 'number',
      align: 'right',
      sortable: true,
      listWidth: 130,
      renderCell: (row: Record<string, unknown>, _index: number) =>
        Number(row.inventory_value ?? 0).toLocaleString(undefined, {
          minimumFractionDigits: 2,
          maximumFractionDigits: 2,
        }),
    },
    {
      name: 'turnover_rate',
      label: i18n.t('scm.inventory_turnover.k5'),
      type: 'number',
      align: 'right',
      sortable: true,
      listWidth: 100,
      renderCell: (row: Record<string, unknown>, _index: number) =>
        Number(row.turnover_rate ?? 0).toFixed(2),
    },
    {
      name: 'turnover_days',
      label: i18n.t('scm.inventory_turnover.k6'),
      type: 'number',
      align: 'right',
      sortable: true,
      listWidth: 110,
      renderCell: (row: Record<string, unknown>, _index: number) => {
        const days = Number(row.turnover_days ?? 0);
        // 后端在期间零出库时给 999 作为哨兵值，这里显式点明「不动销」，
        // 否则用户会以为是 999 天的真实周转天数。
        if (!Number.isFinite(days) || days >= 999) {
          return (
            <Tooltip title={turnoverDaysTooltip}>
              <Chip
                label={i18n.t('scm.inventory_turnover.k33')}
                size='small'
                color='warning'
              />
            </Tooltip>
          );
        }
        return days.toFixed(1);
      },
    },
    {
      name: 'average_inventory',
      label: i18n.t('scm.inventory_turnover.k7'),
      type: 'number',
      align: 'right',
      listWidth: 110,
      showInList: false,
      renderCell: (row: Record<string, unknown>, _index: number) =>
        Number(row.average_inventory ?? 0).toLocaleString(undefined, {
          maximumFractionDigits: 2,
        }),
    },
    {
      name: 'cost_of_goods_sold',
      label: i18n.t('scm.inventory_turnover.k8'),
      type: 'number',
      align: 'right',
      listWidth: 130,
      showInList: false,
      renderCell: (row: Record<string, unknown>, _index: number) =>
        Number(row.cost_of_goods_sold ?? 0).toLocaleString(undefined, {
          minimumFractionDigits: 2,
          maximumFractionDigits: 2,
        }),
    },
    {
      name: 'beginning_inventory',
      label: i18n.t('scm.inventory_turnover.k11'),
      type: 'number',
      align: 'right',
      showInList: false,
      renderCell: (row: Record<string, unknown>, _index: number) =>
        Number(row.beginning_inventory ?? 0).toLocaleString(),
    },
    {
      name: 'specification',
      label: i18n.t('scm.inventory_turnover.k13'),
      type: 'text',
      showInList: false,
      renderCell: (row: Record<string, unknown>, _index: number) =>
        String(row.specification ?? '-'),
    },
    {
      name: 'unit',
      label: i18n.t('scm.inventory_turnover.k14'),
      type: 'text',
      showInList: false,
      renderCell: (row: Record<string, unknown>, _index: number) => String(row.unit ?? '-'),
    },
  ],

  list: {
    columns: [
      'material_code',
      'material_name',
      'category',
      'warehouse_name',
      'ending_inventory',
      'inventory_value',
      'turnover_rate',
      'turnover_days',
    ],
    searchFields: ['material_code', 'material_name'],
    pageSize: 10,
    filters: [
      {
        id: 'category',
        label: i18n.t('scm.inventory_turnover.k16'),
        type: 'select',
        options: [
          { label: i18n.t('scm.inventory_turnover.k17'), value: 'all' },
          {
            label: i18n.t('scm.inventory_turnover.k18'),
            value: i18n.t('scm.inventory_turnover.k19'),
          },
          {
            label: i18n.t('scm.inventory_turnover.k20'),
            value: i18n.t('scm.inventory_turnover.k21'),
          },
          {
            label: i18n.t('scm.inventory_turnover.k22'),
            value: i18n.t('scm.inventory_turnover.k23'),
          },
          {
            label: i18n.t('scm.inventory_turnover.k24'),
            value: i18n.t('scm.inventory_turnover.k25'),
          },
        ],
      },
    ],
  },

  // 该资源是分析结果，没有任何写入动作
  actions: ['detail'],

  formSections: [
    {
      title: i18n.t('scm.inventory_turnover.k26'),
      fields: [
        'material_code',
        'material_name',
        'category',
        'warehouse_name',
        'specification',
        'unit',
      ],
    },
    {
      title: i18n.t('scm.inventory_turnover.k27'),
      fields: ['turnover_rate', 'turnover_days'],
    },
    {
      title: i18n.t('scm.inventory_turnover.k28'),
      fields: [
        'average_inventory',
        'beginning_inventory',
        'ending_inventory',
        'cost_of_goods_sold',
        'inventory_value',
      ],
    },
  ],

  formColCount: 2,
  detailTitle: i18n.t('scm.inventory_turnover.k29'),
};
