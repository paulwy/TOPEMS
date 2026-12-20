/**
 * 条码管理 Schema — 驱动 BarcodePage 的完整 CRUD
 *
 * 真表 lims.qa_lims_sample_barcodes 只有：
 * barcode / barcode_type / sample_id / sample_no / rfid_tag / print_count /
 * status / generated_by / generated_at / last_printed_at / created_at / updated_at。
 * 之前 schema 里的 format / content / prefix / printed_at / scanned_at / sample_name
 * 全部是凭空的列，后端 serde 静默丢弃，前端永远显示 '-'。
 * 状态码（DB 实值）：active / disabled（生成写 active，打印只加 print_count 不改状态）。
 */

import type { EntitySchema } from '@/schema-dsl';
import i18n from '@/i18n';
import { loadLimsSampleOptions } from '@/schemas/dynamicLoaders';

const statusColorMap: Record<
  string,
  'default' | 'primary' | 'success' | 'warning' | 'error' | 'info'
> = {
  active: 'success',
  disabled: 'default',
};

const statusLabelMap: Record<string, string> = {
  active: i18n.t('lims.barcode.k0'),
  disabled: i18n.t('lims.barcode.k3'),
};

export const barcodeSchema: EntitySchema = {
  entity: 'limsBarcode',
  title: i18n.t('lims.barcode.k8'),
  description: i18n.t('lims.barcode.k9'),

  api: {
    module: 'lims',
    resource: 'barcodes',
  },

  // 批 23：写权限资源前缀（DB 实查 create/update/delete 三码齐全）
  permissionResource: 'lims:barcode',

  // 样品下拉：sample_id 是 uuid，裸文本填任何非 UUID 都无法关联
  dynamicOptions: [
    {
      field: 'sample_id',
      queryKey: ['lims', 'samples', 'forBarcode'],
      loader: loadLimsSampleOptions,
    },
  ],

  fields: [
    {
      name: 'barcode',
      hideInForm: true,
      label: i18n.t('lims.barcode.k10'),
      type: 'text',
      sortable: true,
      listWidth: 160,
    },
    {
      name: 'barcode_type',
      label: i18n.t('lims.barcode.k11'),
      type: 'select',
      required: true,
      // 后端 BARCODE_TYPES 白名单：不在枚举内直接 400「无效的条码类型」
      options: {
        type: 'static',
        options: [
          { value: 'code128', label: 'Code 128' },
          { value: 'code39', label: 'Code 39' },
          { value: 'qr', label: 'QR Code' },
          { value: 'ean13', label: 'EAN-13' },
          { value: 'upc', label: 'UPC' },
        ],
      },
      listWidth: 120,
    },
    {
      // 后端字段名是 count（生成条码的数量），此前叫 quantity 会被静默丢弃
      name: 'count',
      label: i18n.t('lims.barcode.k31'),
      type: 'number',
      defaultValue: 1,
      showInList: false,
      // 1-100 由后端 generate_barcode 兜底校验（前端不拦，避免双层规则漂移）
    },
    {
      name: 'sample_id',
      label: i18n.t('lims.barcode.id_33'),
      type: 'select',
      showInList: false,
    },
    {
      name: 'sample_no',
      hideInForm: true,
      label: i18n.t('lims.barcode.k14'),
      type: 'text',
      listWidth: 140,
      renderCell: (row: Record<string, unknown>, _index: number) => String(row.sample_no || '-'),
    },
    {
      name: 'rfid_tag',
      label: i18n.t('lims.barcode.k25'),
      type: 'text',
      showInList: false,
      validation: [{ type: 'maxLength', value: 128 }],
    },
    {
      name: 'status',
      // 生成即 active；编辑态只允许 active/disabled 两码互转
      label: i18n.t('lims.barcode.k15'),
      type: 'select',
      defaultValue: 'active',
      options: {
        type: 'static',
        options: [
          { value: 'active', label: i18n.t('lims.barcode.k0') },
          { value: 'disabled', label: i18n.t('lims.barcode.k3') },
        ],
      },
      listWidth: 100,
    },
    {
      name: 'print_count',
      hideInForm: true,
      label: i18n.t('lims.barcode.k27'),
      type: 'number',
      listWidth: 90,
      renderCell: (row: Record<string, unknown>, _index: number) => {
        const count = Number(row.print_count ?? 0);
        return Number.isFinite(count) ? String(count) : '0';
      },
    },
    {
      name: 'generated_at',
      hideInForm: true,
      label: i18n.t('lims.barcode.k26'),
      type: 'date',
      listWidth: 130,
      renderCell: (row: Record<string, unknown>, _index: number) => {
        const value = row.generated_at;
        if (!value) return '-';
        return new Date(value as string).toLocaleDateString('zh-CN');
      },
    },
    {
      name: 'last_printed_at',
      hideInForm: true,
      label: i18n.t('lims.barcode.k28'),
      type: 'date',
      listWidth: 170,
      renderCell: (row: Record<string, unknown>, _index: number) => {
        const value = row.last_printed_at;
        if (!value) return '-';
        return new Date(value as string).toLocaleString('zh-CN', { hour12: false });
      },
    },
    {
      name: 'generated_by',
      hideInForm: true,
      label: i18n.t('lims.barcode.k29'),
      type: 'text',
      showInList: false,
    },
    {
      name: 'created_at',
      hideInForm: true,
      label: i18n.t('lims.barcode.k30'),
      type: 'date',
      showInList: false,
    },
  ],

  list: {
    columns: [
      'barcode',
      'barcode_type',
      'sample_no',
      'status',
      'print_count',
      'last_printed_at',
      'generated_at',
    ],
    searchFields: ['barcode', 'sample_no'],
    pageSize: 10,
    statusBadge: {
      field: 'status',
      colorMap: statusColorMap,
      labelMap: statusLabelMap,
    },
    filters: [
      {
        id: 'barcode_type',
        label: i18n.t('lims.barcode.k11'),
        type: 'select',
        options: [
          { label: i18n.t('lims.barcode.k35'), value: 'all' },
          { label: 'Code 128', value: 'code128' },
          { label: 'Code 39', value: 'code39' },
          { label: 'QR Code', value: 'qr' },
          { label: 'EAN-13', value: 'ean13' },
          { label: 'UPC', value: 'upc' },
        ],
      },
      {
        id: 'status',
        label: i18n.t('lims.barcode.k34'),
        type: 'select',
        options: [
          { label: i18n.t('lims.barcode.k35'), value: 'all' },
          { label: i18n.t('lims.barcode.k36'), value: 'active' },
          { label: i18n.t('lims.barcode.k42'), value: 'disabled' },
        ],
      },
    ],
  },

  actions: ['create', 'edit', 'detail', 'delete'],

  formSections: [
    {
      title: i18n.t('lims.barcode.k44'),
      fields: ['barcode_type', 'count'],
    },
    {
      title: i18n.t('lims.barcode.k45'),
      fields: ['sample_id', 'rfid_tag', 'status'],
    },
  ],

  formColCount: 2,
  createTitle: i18n.t('lims.barcode.k46'),
  editTitle: i18n.t('lims.barcode.k47'),
  detailTitle: i18n.t('lims.barcode.k48'),
};
