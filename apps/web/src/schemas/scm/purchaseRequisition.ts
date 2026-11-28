import type { EntitySchema } from '@/schema-dsl';
import type { SchemaExtensions } from '@/schema-dsl/schemaExtensions';
import i18n from '@/i18n';
import { loadHrmDepartmentOptions, loadHrmEmployeeOptions } from '@/schemas/dynamicLoaders';

export const purchaseRequisitionSchema: EntitySchema & SchemaExtensions = {
  entity: 'purchaseRequisition',
  title: i18n.t('scm.purchase_requisition.k7'),
  description: i18n.t('scm.purchase_requisition.k8'),

  api: {
    module: 'scm',
    resource: 'purchaseRequisitions',
  },

  // 批 16：写权限资源前缀（DB 实查存在三动作码）
  permissionResource: 'scm:purchase_requisition',

  // 批 14：applicant_id / department_id 为 uuid 外键，改人/部门下拉
  dynamicOptions: [
    {
      field: 'applicant_id',
      queryKey: ['hrm', 'employees', 'forRequisition'],
      loader: loadHrmEmployeeOptions,
    },
    {
      field: 'department_id',
      queryKey: ['hrm', 'departments', 'forRequisition'],
      loader: loadHrmDepartmentOptions,
    },
  ],

  fields: [
    {
      name: 'requisition_no',
      label: i18n.t('scm.purchase_requisition.k9'),
      type: 'text',
      readonlyOnEdit: true,
      hideInForm: true,
      sortable: true,
      listWidth: 140,
    },
    {
      name: 'title',
      label: i18n.t('scm.purchase_requisition.k10'),
      type: 'text',
      required: true,
      listWidth: 180,
      validation: [{ type: 'maxLength', value: 200 }],
    },
    {
      name: 'applicant_id',
      label: i18n.t('scm.purchase_requisition.k11'),
      type: 'select',
      listWidth: 160,
    },
    {
      name: 'department_id',
      label: i18n.t('scm.purchase_requisition.k12'),
      type: 'select',
      listWidth: 160,
    },
    {
      name: 'remarks',
      label: i18n.t('scm.purchase_requisition.k13'),
      type: 'textarea',
      showInList: false,
    },
    {
      name: 'request_date',
      label: i18n.t('scm.purchase_requisition.request_date'),
      type: 'date',
      required: true,
      listWidth: 120,
    },
    {
      name: 'priority',
      label: i18n.t('scm.purchase_requisition.k14'),
      type: 'select',
      defaultValue: 'medium',
      options: {
        type: 'static',
        options: [
          { value: 'low', label: i18n.t('scm.purchase_requisition.k15') },
          { value: 'medium', label: i18n.t('scm.purchase_requisition.k16') },
          { value: 'high', label: i18n.t('scm.purchase_requisition.k17') },
          { value: 'urgent', label: i18n.t('scm.purchase_requisition.k18') },
        ],
      },
      listWidth: 100,
      validation: [{ type: 'maxLength', value: 20 }],
    },
    {
      name: 'status',
      label: i18n.t('scm.purchase_requisition.k19'),
      type: 'select',
      defaultValue: 'draft',
      options: {
        type: 'static',
        options: [
          { value: 'draft', label: i18n.t('scm.purchase_requisition.k20') },
          { value: 'pending', label: i18n.t('scm.purchase_requisition.k21') },
          { value: 'approved', label: i18n.t('scm.purchase_requisition.k22') },
          { value: 'rejected', label: i18n.t('scm.purchase_requisition.k23') },
          { value: 'cancelled', label: i18n.t('scm.purchase_requisition.k24') },
          { value: 'converted', label: i18n.t('scm.purchase_requisition.k25') },
        ],
      },
      listWidth: 100,
      validation: [{ type: 'maxLength', value: 50 }],
    },
  ],

  list: {
    columns: ['requisition_no', 'title', 'request_date', 'priority', 'status'],
    searchFields: ['requisition_no', 'title'],
    pageSize: 10,
    statusBadge: {
      field: 'status',
      colorMap: {
        draft: 'default',
        pending: 'warning',
        approved: 'success',
        rejected: 'error',
        cancelled: 'default',
        converted: 'primary',
      },
      labelMap: {
        draft: i18n.t('scm.purchase_requisition.k26'),
        pending: i18n.t('scm.purchase_requisition.k27'),
        approved: i18n.t('scm.purchase_requisition.k28'),
        rejected: i18n.t('scm.purchase_requisition.k29'),
        cancelled: i18n.t('scm.purchase_requisition.k30'),
        converted: i18n.t('scm.purchase_requisition.k31'),
      },
    },
    filters: [
      {
        id: 'status',
        label: i18n.t('scm.purchase_requisition.k32'),
        type: 'select',
        options: [
          { label: i18n.t('scm.purchase_requisition.k33'), value: 'all' },
          { label: i18n.t('scm.purchase_requisition.k34'), value: 'draft' },
          { label: i18n.t('scm.purchase_requisition.k35'), value: 'pending' },
          { label: i18n.t('scm.purchase_requisition.k36'), value: 'approved' },
          { label: i18n.t('scm.purchase_requisition.k37'), value: 'rejected' },
          { label: i18n.t('scm.purchase_requisition.k38'), value: 'cancelled' },
          { label: i18n.t('scm.purchase_requisition.k39'), value: 'converted' },
        ],
      },
      {
        id: 'priority',
        label: i18n.t('scm.purchase_requisition.k40'),
        type: 'select',
        options: [
          { label: i18n.t('scm.purchase_requisition.k41'), value: 'all' },
          { label: i18n.t('scm.purchase_requisition.k42'), value: 'low' },
          { label: i18n.t('scm.purchase_requisition.k43'), value: 'medium' },
          { label: i18n.t('scm.purchase_requisition.k44'), value: 'high' },
          { label: i18n.t('scm.purchase_requisition.k45'), value: 'urgent' },
        ],
      },
    ],
  },

  actions: ['create', 'edit', 'detail', 'delete'],

  formSections: [
    {
      title: i18n.t('scm.purchase_requisition.k46'),
      fields: ['title', 'request_date', 'applicant_id', 'department_id', 'priority', 'status'],
    },
    {
      title: i18n.t('scm.purchase_requisition.k47'),
      fields: ['remarks'],
    },
  ],

  formColCount: 2,
  createTitle: i18n.t('scm.purchase_requisition.k48'),
  editTitle: i18n.t('scm.purchase_requisition.k49'),
  detailTitle: i18n.t('scm.purchase_requisition.k50'),
};
