import React from 'react';
import type { EntitySchema } from '@/schema-dsl';
import i18n from '@/i18n';
import { localizedName } from '@/utils/i18n';
import { loadSrmSupplierOptions } from '@/schemas/dynamicLoaders';

/**
 * SRM 供应商合同（backend: srm.supplier_contracts / POST /srm/supplier-contracts）
 *
 * 批 10：原 schema 是一套通用「财务单据」字段（record_no/type/amount/date/description），
 * 与后端 `CreateSupplierContractRequest` 完全对不上，新建必然 422。此处按后端 DTO 重写：
 * contract_no / title / contract_type / supplier_id / currency / total_amount /
 * sign_date / start_date / end_date / status / remarks。
 */
export const financeSchema: EntitySchema = {
  entity: 'srmFinance',
  title: i18n.t('shared.finance.srm_0'),
  description: i18n.t('srm.finance.k0'),

  api: {
    module: 'srm',
    resource: 'finance',
  },

  // 批 23：写权限资源前缀（DB 实查 create/update/delete 三码齐全）
  permissionResource: 'srm:finance',

  // 批 10：supplier_id 为 uuid 外键，改供应商下拉
  dynamicOptions: [
    {
      field: 'supplier_id',
      queryKey: ['srm', 'suppliers', 'forContract'],
      loader: loadSrmSupplierOptions,
    },
  ],

  fields: [
    {
      name: 'contract_no',
      label: i18n.t('srm.finance.k1'),
      type: 'text',
      required: true,
      listWidth: 160,
    },
    {
      name: 'title',
      label: i18n.t('srm.finance.contract_title'),
      type: 'text',
      required: true,
      listWidth: 180,
    },
    {
      name: 'contract_type',
      label: i18n.t('srm.finance.k2'),
      type: 'select',
      defaultValue: 'purchase',
      options: {
        type: 'static',
        options: [
          { value: 'purchase', label: i18n.t('srm.finance.k3') },
          { value: 'service', label: i18n.t('srm.finance.k4') },
        ],
      },
      listWidth: 100,
    },
    {
      name: 'supplier_id',
      label: i18n.t('srm.finance.id_19'),
      type: 'select',
      listWidth: 140,
      showInList: false,
    },
    {
      name: 'supplier_name',
      label: i18n.t('srm.finance.k5'),
      type: 'text',
      listWidth: 150,
      renderCell: (row, _index) =>
        localizedName(row.supplier_name as string | null, row.supplier_name_en as string | null) ||
        '-',
    },
    {
      name: 'currency',
      label: i18n.t('srm.order.k5'),
      type: 'select',
      defaultValue: 'CNY',
      options: {
        type: 'static',
        options: [
          { value: 'CNY', label: i18n.t('srm.order.cny_6') },
          { value: 'USD', label: i18n.t('srm.order.usd_7') },
          { value: 'EUR', label: i18n.t('srm.order.eur_8') },
        ],
      },
      listWidth: 80,
      showInList: false,
    },
    {
      name: 'total_amount',
      label: i18n.t('srm.finance.k6'),
      type: 'number',
      listWidth: 140,
      align: 'right',
      renderCell: (row: Record<string, unknown>, _index: number) => {
        const amount = row.total_amount as number | undefined;
        const style: React.CSSProperties = { fontWeight: 600, color: 'grey.800' };
        return React.createElement('span', { style }, `¥${(amount || 0).toLocaleString()}`);
      },
    },
    {
      name: 'status',
      label: i18n.t('srm.finance.k7'),
      type: 'select',
      defaultValue: 'draft',
      options: {
        type: 'static',
        options: [
          { value: 'draft', label: i18n.t('srm.finance.k15') },
          { value: 'active', label: i18n.t('srm.finance.k12') },
          { value: 'inactive', label: i18n.t('srm.finance.k16') },
          { value: 'archived', label: i18n.t('srm.finance.k14') },
        ],
      },
      listWidth: 100,
    },
    {
      name: 'sign_date',
      label: i18n.t('srm.finance.k17'),
      type: 'date',
      listWidth: 120,
    },
    {
      name: 'start_date',
      label: i18n.t('srm.finance.start_date'),
      type: 'date',
      showInList: false,
    },
    {
      name: 'end_date',
      label: i18n.t('srm.finance.end_date'),
      type: 'date',
      showInList: false,
    },
    {
      name: 'remarks',
      label: i18n.t('srm.finance.k18'),
      type: 'textarea',
      showInList: false,
    },
  ],

  list: {
    columns: ['contract_no', 'title', 'supplier_name', 'total_amount', 'status', 'sign_date'],
    searchFields: ['contract_no', 'supplier_name', 'title'],
    pageSize: 10,
    statusBadge: {
      field: 'status',
      colorMap: {
        draft: 'default',
        active: 'success',
        inactive: 'warning',
        archived: 'info',
      },
      labelMap: {
        draft: i18n.t('srm.finance.k15'),
        active: i18n.t('srm.finance.k12'),
        inactive: i18n.t('srm.finance.k16'),
        archived: i18n.t('srm.finance.k14'),
      },
    },
  },

  actions: ['create', 'detail'],

  formSections: [
    {
      title: i18n.t('srm.finance.k29'),
      fields: ['contract_no', 'title', 'contract_type', 'supplier_id', 'supplier_name', 'currency'],
    },
    {
      title: i18n.t('srm.finance.k30'),
      fields: ['total_amount', 'sign_date', 'start_date', 'end_date', 'status'],
    },
    {
      title: i18n.t('srm.finance.k31'),
      fields: ['remarks'],
    },
  ],

  formColCount: 2,
  createTitle: i18n.t('srm.finance.k32'),
  editTitle: i18n.t('srm.finance.k33'),
  detailTitle: i18n.t('srm.finance.k34'),
};
