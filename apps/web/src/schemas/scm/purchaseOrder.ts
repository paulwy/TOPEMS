import * as React from 'react';
import MuiLink from '@mui/material/Link';

// createElement 下 MUI Link 的 component 泛型推断不到 'button'，这里放宽为通用组件类型
const ItemCountLink = MuiLink as unknown as React.ElementType;
import type { EntitySchema } from '@/schema-dsl';
import i18n from '@/i18n';
import {
  loadScmPurchaseContractOptions,
  loadScmSupplierOptions,
} from '@/schemas/dynamicLoaders';

/**
 * 明细下钻回调：列表"明细行数"列点击后交给页面打开明细弹窗。
 * schema 是模块级常量，拿不到页面 state，用注册式注入避免把回调写进 schema 数据。
 */
let itemsCellHandler: ((row: Record<string, unknown>) => void) | null = null;

export function registerPurchaseOrderItemsHandler(
  fn: ((row: Record<string, unknown>) => void) | null
) {
  itemsCellHandler = fn;
}

export const purchaseOrderSchema: EntitySchema = {
  entity: 'purchaseOrder',
  title: i18n.t('scm.purchase_order.k7'),
  description: i18n.t('scm.purchase_order.k8'),

  api: {
    module: 'scm',
    resource: 'purchaseOrders',
  },

  // 批 16：写权限资源前缀（DB 实查存在三动作码）
  permissionResource: 'scm:purchase_order',

  // 批 14：supplier_id 为 uuid 外键，改供应商下拉
  dynamicOptions: [
    {
      field: 'supplier_id',
      queryKey: ['scm', 'suppliers', 'forPurchaseOrder'],
      loader: loadScmSupplierOptions,
    },
    {
      // T50：订单可以挂到某份采购合同上，履约关系可追溯
      field: 'contract_id',
      queryKey: ['scm', 'purchaseContracts', 'forPurchaseOrder'],
      loader: loadScmPurchaseContractOptions,
    },
  ],

  fields: [
    {
      // 后端真键为 order_number（GET /api/scm/purchase-orders 返回）
      name: 'order_number',
      label: i18n.t('scm.purchase_order.k9'),
      type: 'text',
      required: true,
      readonlyOnEdit: true,
      sortable: true,
      listWidth: 140,
      validation: [{ type: 'maxLength', value: 100 }],
    },
    {
      name: 'supplier_id',
      label: i18n.t('scm.purchase_order.k10'),
      type: 'select',
      // 库里 supplier_id 是 NOT NULL：不设必填，用户空着提交会撞 500
      required: true,
      hideInList: true,
      listWidth: 160,
    },
    {
      // 后端 LEFT JOIN scm.suppliers 带出，列表展示可读名称
      name: 'supplier_name',
      label: i18n.t('scm.purchase_order.k10'),
      type: 'text',
      hideInForm: true,
      listWidth: 160,
    },
    {
      name: 'total_amount',
      label: i18n.t('scm.purchase_order.k12'),
      type: 'number',
      defaultValue: 0,
      sortable: true,
      listWidth: 120,
    },
    {
      name: 'status',
      label: i18n.t('scm.purchase_order.k13'),
      type: 'select',
      hideInForm: true,
      defaultValue: 'draft',
      options: {
        type: 'static',
        options: [
          { value: 'draft', label: i18n.t('scm.purchase_order.k14') },
          { value: 'pending', label: i18n.t('scm.purchase_order.k15') },
          { value: 'approved', label: i18n.t('scm.purchase_order.k16') },
          { value: 'confirmed', label: i18n.t('scm.purchase_order.k17') },
          { value: 'completed', label: i18n.t('scm.purchase_order.k18') },
          { value: 'cancelled', label: i18n.t('scm.purchase_order.k19') },
        ],
      },
      listWidth: 100,
      validation: [{ type: 'maxLength', value: 50 }],
    },
    {
      name: 'order_date',
      label: i18n.t('scm.purchase_order.k20'),
      type: 'date',
      valueFormat: 'iso-datetime',
      required: true,
      sortable: true,
      listWidth: 120,
    },
    {
      // 后端真键 delivery_date（交付/到货日期）
      name: 'delivery_date',
      label: i18n.t('scm.purchase_order.k21'),
      type: 'date',
      valueFormat: 'iso-datetime',
      sortable: true,
      listWidth: 120,
    },
    {
      // T33：后端 list 聚合下发（此前订单只有表头，看不出一条单买了几样）
      // T43：数字改为可点击，直接下钻到该订单明细弹窗
      name: 'item_count',
      label: i18n.t('scm.purchase_order.k54'),
      type: 'number',
      hideInForm: true,
      sortable: false,
      listWidth: 100,
      renderCell: (row: Record<string, unknown>, _index: number) => {
        const raw = row['item_count'] ?? row['itemCount'];
        const count = Number(raw ?? 0) || 0;
        if (!itemsCellHandler) return String(count);
        return React.createElement(
          ItemCountLink,
          {
            component: 'button',
            type: 'button',
            underline: 'hover',
            onClick: () => itemsCellHandler?.(row),
            title: i18n.t('scm.purchase_order.k84'),
          },
          `${count}`
        );
      },
    },
    {
      // T43：明细金额合计（后端两表 quantity*unit_price 汇总），对照表头金额发现漂移
      name: 'item_amount',
      label: i18n.t('scm.purchase_order.k85'),
      type: 'number',
      hideInForm: true,
      sortable: false,
      listWidth: 110,
      renderCell: (row: Record<string, unknown>, _index: number) => {
        const raw = row['item_amount'] ?? row['itemAmount'];
        const amount = Number(raw ?? 0) || 0;
        return amount.toFixed(2);
      },
    },
    {
      name: 'contract_id',
      label: i18n.t('scm.purchase_order.k88'),
      type: 'select',
      hideInList: true,
      listWidth: 180,
      validation: [{ type: 'maxLength', value: 64 }],
    },
    {
      // 后端 LEFT JOIN scm.purchase_contracts 带出合同号，列表直接可读
      name: 'contract_no',
      label: i18n.t('scm.purchase_order.k88'),
      type: 'text',
      hideInForm: true,
      listWidth: 160,
    },
    {
      // T57：转单成功后后端回写入库单号，未转单为空
      name: 'inbound_order_number',
      label: i18n.t('scm.purchase_order.k89'),
      type: 'text',
      hideInForm: true,
      listWidth: 160,
    },
    {
      // 来源询价单号：定标下单生成时写入，手工建单为空
      name: 'inquiry_no',
      label: i18n.t('scm.purchase_order.k55'),
      type: 'text',
      hideInForm: true,
      listWidth: 160,
    },
    {
      name: 'remarks',
      label: i18n.t('scm.purchase_order.k53'),
      type: 'textarea',
      showInList: false,
      validation: [{ type: 'maxLength', value: 500 }],
    },
  ],

  list: {
    columns: [
      'order_number',
      'supplier_name',
      'contract_no',
      'item_count',
      'item_amount',
      'inquiry_no',
      'inbound_order_number',
      'total_amount',
      'status',
      'order_date',
    ],
    searchFields: ['order_number', 'supplier_name'],
    pageSize: 10,
    statusBadge: {
      field: 'status',
      colorMap: {
        draft: 'default',
        pending: 'warning',
        approved: 'primary',
        confirmed: 'info',
        completed: 'success',
        cancelled: 'error',
      },
      labelMap: {
        draft: i18n.t('scm.purchase_order.k22'),
        pending: i18n.t('scm.purchase_order.k23'),
        approved: i18n.t('scm.purchase_order.k24'),
        confirmed: i18n.t('scm.purchase_order.k25'),
        completed: i18n.t('scm.purchase_order.k26'),
        cancelled: i18n.t('scm.purchase_order.k27'),
      },
    },
    filters: [
      {
        id: 'status',
        label: i18n.t('scm.purchase_order.k28'),
        type: 'select',
        options: [
          { label: i18n.t('scm.purchase_order.k29'), value: 'all' },
          { label: i18n.t('scm.purchase_order.k30'), value: 'draft' },
          { label: i18n.t('scm.purchase_order.k31'), value: 'pending' },
          { label: i18n.t('scm.purchase_order.k32'), value: 'approved' },
          { label: i18n.t('scm.purchase_order.k33'), value: 'confirmed' },
          { label: i18n.t('scm.purchase_order.k34'), value: 'completed' },
          { label: i18n.t('scm.purchase_order.k35'), value: 'cancelled' },
        ],
      },
    ],
  },

  actions: ['create', 'edit', 'detail', 'delete'],

  formSections: [
    {
      title: i18n.t('scm.purchase_order.k36'),
      fields: ['order_number', 'supplier_id', 'contract_id', 'status'],
    },
    {
      title: i18n.t('scm.purchase_order.k37'),
      fields: ['total_amount', 'order_date', 'delivery_date', 'remarks'],
    },
  ],

  formColCount: 2,
  createTitle: i18n.t('scm.purchase_order.k38'),
  editTitle: i18n.t('scm.purchase_order.k39'),
  detailTitle: i18n.t('scm.purchase_order.k40'),
};
