/**
 * Purchase Contract Wizard Schema — 驱动采购合同评审流程的完整 CRUD
 *
 * Phase 3 WizardBuilder 迁移：集成 3 步向导 + 嵌套物料明细子表
 * - WizardBuilder：3 步向导（合同基本信息 → 条款与明细 → 评审与签署）
 * - NestedTableConfig：物料明细行（items）的编辑
 *
 * T37：字段名与后端 scm 契约对齐（此前用 contractNo / start_date / terms /
 * reviewer_id 等非 SCM 侧命名，后端 CreatePurchaseContractRequest 收的是
 * contract_no / effective_date / payment_terms，创建请求必然 400）。
 *
 * 注意：本文件为纯 Schema 定义，不含 JSX。
 */

import React from 'react';
import type { EntitySchema } from '@/schema-dsl';
import { columnsFromFields } from '@/schema-dsl/schemaExtensions';
import type { NestedTableConfig, WizardConfig } from '@/schema-dsl/schemaExtensions';
import i18n from '@/i18n';
import {
  loadScmSupplierOptions,
  loadScmSupplierOptionsBySearch,
} from '@/schemas/dynamicLoaders';

// ============ 物料明细子表配置（字段与 CreatePurchaseContractItemRequest 对齐） ============

const contractItemFields: NestedTableConfig['fields'] = [
  {
    name: 'product_code',
    label: i18n.t('scm.purchase_contract_wizard.k0'),
    type: 'text',
    required: true,
    listWidth: 140,
  },
  {
    name: 'product_name',
    label: i18n.t('scm.purchase_contract_wizard.k1'),
    type: 'text',
    required: true,
    listWidth: 180,
  },
  {
    name: 'specification',
    label: i18n.t('scm.purchase_contract_wizard.k82'),
    type: 'text',
    listWidth: 140,
  },
  {
    name: 'unit',
    label: i18n.t('scm.purchase_contract_wizard.k83'),
    type: 'text',
    listWidth: 80,
  },
  {
    name: 'quantity',
    label: i18n.t('scm.purchase_contract_wizard.k2'),
    type: 'number',
    required: true,
    defaultValue: 1,
    listWidth: 100,
  },
  {
    name: 'unit_price',
    label: i18n.t('scm.purchase_contract_wizard.k3'),
    type: 'number',
    required: true,
    defaultValue: 0,
    listWidth: 120,
  },
  {
    name: 'delivery_date',
    label: i18n.t('scm.purchase_contract_wizard.k84'),
    type: 'date',
    listWidth: 130,
  },
  {
    name: 'remarks',
    label: i18n.t('scm.purchase_contract_wizard.k81'),
    type: 'text',
    listWidth: 160,
  },
];

const contractItemsTable: NestedTableConfig = {
  field: 'items',
  title: i18n.t('scm.purchase_contract_wizard.k5'),
  columns: columnsFromFields(contractItemFields, {
    quantity: { align: 'right' },
    unit_price: { align: 'right' },
  }),
  fields: contractItemFields,
  allowAdd: true,
  allowEdit: true,
  allowDelete: true,
  allowDuplicate: true,
  addButtonText: i18n.t('scm.purchase_contract_wizard.k6'),
  rowKeyField: 'id',
  minRows: 0,
  maxRows: 200,
  formColCount: 2,
};

// ============ 向导配置 ============

const purchaseContractWizard: WizardConfig = {
  steps: [
    {
      key: 'basic_info',
      title: i18n.t('scm.purchase_contract_wizard.k7'),
      description: i18n.t('scm.purchase_contract_wizard.k8'),
      fields: [
        'contract_no',
        'title',
        'supplier_id',
        'contract_type',
        'currency',
        'effective_date',
        'expiry_date',
      ],
      groupTitle: i18n.t('scm.purchase_contract_wizard.k9'),
      validate: (values) => {
        if (!values.contract_no) return i18n.t('scm.purchase_contract_wizard.k10');
        if (!values.title) return i18n.t('scm.purchase_contract_wizard.k85');
        if (!values.supplier_id) return i18n.t('scm.purchase_contract_wizard.id_11');
        return null;
      },
    },
    {
      key: 'terms_and_items',
      title: i18n.t('scm.purchase_contract_wizard.k12'),
      description: i18n.t('scm.purchase_contract_wizard.k13'),
      fields: ['payment_terms', 'delivery_terms', 'total_amount', 'items'],
      groupTitle: i18n.t('scm.purchase_contract_wizard.k14'),
      validate: (values) => {
        if (!values.payment_terms) return i18n.t('scm.purchase_contract_wizard.k15');
        return null;
      },
    },
    {
      key: 'review_and_sign',
      title: i18n.t('scm.purchase_contract_wizard.k16'),
      description: i18n.t('scm.purchase_contract_wizard.k17'),
      fields: ['signed_by', 'sign_date', 'remarks'],
      groupTitle: i18n.t('scm.purchase_contract_wizard.k18'),
      isFinalStep: true,
      validate: () => null,
    },
  ],
  title: i18n.t('scm.purchase_contract_wizard.k20'),
  navigationPosition: 'top',
  showProgress: true,
  allowBack: true,
  showSummaryOnComplete: true,
  finishButtonText: i18n.t('scm.purchase_contract_wizard.k21'),
  nextButtonText: i18n.t('scm.purchase_contract_wizard.k22'),
  prevButtonText: i18n.t('scm.purchase_contract_wizard.k23'),
};

// ============ 主 Schema ============

export const purchaseContractWizardSchema: EntitySchema & {
  nestedTables: NestedTableConfig[];
  wizard: WizardConfig;
} = {
  entity: 'scmPurchaseContractWizard',
  title: i18n.t('scm.purchase_contract_wizard.k24'),
  description: i18n.t('scm.purchase_contract_wizard.k25'),

  api: {
    module: 'scm',
    resource: 'purchaseContractWizards',
  },

  // 批 17：写权限资源前缀（API 资源名 → DB 资源名语义映射）
  permissionResource: 'scm:contract',

  // 编辑态已选供应商要能回显名称：先全量预载，输入关键字再走后台搜索
  dynamicOptions: [
    {
      field: 'supplier_id',
      queryKey: ['scm', 'suppliers', 'forPurchaseContract'],
      loader: loadScmSupplierOptions,
    },
  ],

  fields: [
    {
      name: 'contract_no',
      label: i18n.t('scm.purchase_contract_wizard.k26'),
      type: 'text',
      required: true,
      readonlyOnEdit: true,
      sortable: true,
      listWidth: 150,
    },
    {
      name: 'title',
      label: i18n.t('scm.purchase_contract_wizard.k76'),
      type: 'text',
      required: true,
      listWidth: 180,
    },
    {
      // T48：此前是纯文本，签合同必须手工粘贴供应商 UUID，实际不可用
      name: 'supplier_id',
      label: i18n.t('scm.purchase_contract_wizard.id_27'),
      type: 'autocomplete',
      required: true,
      showInList: false,
      optionsAsync: loadScmSupplierOptionsBySearch,
    },
    {
      // 列表展示供应商名称（后端以 supplier_id 查名，auth 不认手填值）
      name: 'supplier_name',
      label: i18n.t('scm.purchase_contract_wizard.k28'),
      type: 'text',
      hideInForm: true,
      listWidth: 160,
    },
    {
      name: 'contract_type',
      label: i18n.t('scm.purchase_contract_wizard.k29'),
      type: 'select',
      defaultValue: 'purchase',
      listWidth: 120,
      options: {
        type: 'static',
        options: [
          { label: i18n.t('scm.purchase_contract_wizard.k30'), value: 'purchase' },
          { label: i18n.t('scm.purchase_contract_wizard.k31'), value: 'supply' },
          { label: i18n.t('scm.purchase_contract_wizard.k32'), value: 'framework' },
        ],
      },
    },
    {
      name: 'currency',
      label: i18n.t('scm.purchase_contract_wizard.k77'),
      type: 'text',
      defaultValue: 'CNY',
      listWidth: 90,
      showInList: false,
    },
    {
      name: 'total_amount',
      label: i18n.t('scm.purchase_contract_wizard.k33'),
      type: 'number',
      defaultValue: 0,
      sortable: true,
      listWidth: 130,
      renderCell: (row: Record<string, unknown>, _index: number) => {
        const amount = row.total_amount as number | undefined;
        return React.createElement(
          'span',
          { style: { fontWeight: 600 } },
          `¥${(amount || 0).toLocaleString('zh-CN', { minimumFractionDigits: 2 })}`
        );
      },
    },
    {
      name: 'effective_date',
      label: i18n.t('scm.purchase_contract_wizard.k34'),
      type: 'date',
      listWidth: 120,
    },
    {
      name: 'expiry_date',
      label: i18n.t('scm.purchase_contract_wizard.k35'),
      type: 'date',
      listWidth: 120,
    },
    {
      name: 'status',
      label: i18n.t('scm.purchase_contract_wizard.k36'),
      type: 'select',
      defaultValue: 'draft',
      listWidth: 110,
      // 后端创建时固定写入 draft；状态只能走 submit / approve / reject / cancel 流转
      readonly: true,
      options: {
        type: 'static',
        options: [
          { label: i18n.t('scm.purchase_contract_wizard.k37'), value: 'draft' },
          { label: i18n.t('scm.purchase_contract_wizard.k73'), value: 'pending' },
          { label: i18n.t('scm.purchase_contract_wizard.k38'), value: 'reviewing' },
          { label: i18n.t('scm.purchase_contract_wizard.k39'), value: 'approved' },
          { label: i18n.t('scm.purchase_contract_wizard.k74'), value: 'rejected' },
          { label: i18n.t('scm.purchase_contract_wizard.k40'), value: 'signed' },
          { label: i18n.t('scm.purchase_contract_wizard.k75'), value: 'cancelled' },
          { label: i18n.t('scm.purchase_contract_wizard.k41'), value: 'expired' },
          { label: i18n.t('scm.purchase_contract_wizard.k42'), value: 'terminated' },
        ],
      },
    },
    {
      name: 'payment_terms',
      label: i18n.t('scm.purchase_contract_wizard.k79'),
      type: 'textarea',
      showInList: false,
    },
    {
      name: 'delivery_terms',
      label: i18n.t('scm.purchase_contract_wizard.k80'),
      type: 'textarea',
      showInList: false,
    },
    {
      name: 'signed_by',
      label: i18n.t('scm.purchase_contract_wizard.k78'),
      type: 'text',
      showInList: false,
    },
    {
      name: 'sign_date',
      label: i18n.t('scm.purchase_contract_wizard.k47'),
      type: 'date',
      showInList: false,
    },
    {
      name: 'remarks',
      label: i18n.t('scm.purchase_contract_wizard.k81'),
      type: 'textarea',
      showInList: false,
    },
  ],

  list: {
    columns: [
      'contract_no',
      'title',
      'supplier_name',
      'contract_type',
      'total_amount',
      'effective_date',
      'expiry_date',
      'status',
    ],
    searchFields: ['contract_no', 'title', 'supplier_name'],
    pageSize: 10,
    statusBadge: {
      field: 'status',
      colorMap: {
        draft: 'default',
        pending: 'warning',
        reviewing: 'warning',
        approved: 'info',
        rejected: 'error',
        signed: 'success',
        cancelled: 'default',
        expired: 'default',
        terminated: 'error',
      },
      labelMap: {
        draft: i18n.t('scm.purchase_contract_wizard.k48'),
        pending: i18n.t('scm.purchase_contract_wizard.k73'),
        reviewing: i18n.t('scm.purchase_contract_wizard.k49'),
        approved: i18n.t('scm.purchase_contract_wizard.k50'),
        rejected: i18n.t('scm.purchase_contract_wizard.k74'),
        signed: i18n.t('scm.purchase_contract_wizard.k51'),
        cancelled: i18n.t('scm.purchase_contract_wizard.k75'),
        expired: i18n.t('scm.purchase_contract_wizard.k52'),
        terminated: i18n.t('scm.purchase_contract_wizard.k53'),
      },
    },
    filters: [
      {
        id: 'contract_type',
        label: i18n.t('scm.purchase_contract_wizard.k54'),
        type: 'select',
        options: [
          { label: i18n.t('scm.purchase_contract_wizard.k55'), value: 'all' },
          { label: i18n.t('scm.purchase_contract_wizard.k56'), value: 'purchase' },
          { label: i18n.t('scm.purchase_contract_wizard.k57'), value: 'supply' },
          { label: i18n.t('scm.purchase_contract_wizard.k58'), value: 'framework' },
        ],
        defaultValue: 'all',
      },
      {
        id: 'status',
        label: i18n.t('scm.purchase_contract_wizard.k59'),
        type: 'select',
        options: [
          { label: i18n.t('scm.purchase_contract_wizard.k60'), value: 'all' },
          { label: i18n.t('scm.purchase_contract_wizard.k61'), value: 'draft' },
          { label: i18n.t('scm.purchase_contract_wizard.k73'), value: 'pending' },
          { label: i18n.t('scm.purchase_contract_wizard.k62'), value: 'reviewing' },
          { label: i18n.t('scm.purchase_contract_wizard.k63'), value: 'approved' },
          { label: i18n.t('scm.purchase_contract_wizard.k74'), value: 'rejected' },
          { label: i18n.t('scm.purchase_contract_wizard.k64'), value: 'signed' },
          { label: i18n.t('scm.purchase_contract_wizard.k75'), value: 'cancelled' },
          { label: i18n.t('scm.purchase_contract_wizard.k65'), value: 'expired' },
          { label: i18n.t('scm.purchase_contract_wizard.k66'), value: 'terminated' },
        ],
        defaultValue: 'all',
      },
    ],
  },

  formSections: [
    {
      title: i18n.t('scm.purchase_contract_wizard.k67'),
      fields: ['contract_no', 'title', 'supplier_id', 'supplier_name', 'contract_type', 'currency'],
    },
    {
      title: i18n.t('scm.purchase_contract_wizard.k68'),
      fields: ['total_amount', 'effective_date', 'expiry_date', 'sign_date', 'signed_by'],
    },
    {
      title: i18n.t('scm.purchase_contract_wizard.k69'),
      fields: ['payment_terms', 'delivery_terms', 'remarks'],
    },
  ],

  formColCount: 2,
  createTitle: i18n.t('scm.purchase_contract_wizard.k70'),
  editTitle: i18n.t('scm.purchase_contract_wizard.k71'),
  detailTitle: i18n.t('scm.purchase_contract_wizard.k72'),

  actions: ['create', 'edit', 'detail', 'delete'],

  // Phase 3 扩展：嵌套物料明细子表
  nestedTables: [contractItemsTable],

  // Phase 3 扩展：3 步向导表单
  wizard: purchaseContractWizard,
};
