import React from 'react';
import type { EntitySchema } from '@/schema-dsl';
import i18n from '@/i18n';

export const planSchema: EntitySchema = {
  entity: 'ehsPlan',
  title: i18n.t('ehs.plan.k0'),
  description: i18n.t('ehs.plan.k1'),

  api: {
    module: 'ehs',
    resource: 'plans',
  },

  // 批 23：写权限资源前缀（DB 实查 create/update/delete 三码齐全）
  permissionResource: 'ehs:plan',

  fields: [
    {
      name: 'plan_no',
      label: i18n.t('ehs.plan.k2'),
      type: 'text',
      required: true,
      readonlyOnEdit: true,
      listWidth: 140,
    },
    {
      // 批 11：后端 CreatePlanRequest.title（alias name），原 plan_name 会 422
      name: 'title',
      label: i18n.t('ehs.plan.k3'),
      type: 'text',
      required: true,
      listWidth: 180,
    },
    {
      // 后端字段 category（alias plan_type）
      name: 'plan_type',
      label: i18n.t('ehs.plan.k4'),
      type: 'select',
      required: true,
      defaultValue: 'inspection',
      options: {
        type: 'static',
        options: [
          { value: 'training', label: i18n.t('ehs.plan.k5') },
          { value: 'inspection', label: i18n.t('ehs.plan.k6') },
          { value: 'audit', label: i18n.t('ehs.plan.k7') },
          { value: 'drill', label: i18n.t('ehs.plan.k8') },
          { value: 'improvement', label: i18n.t('ehs.plan.k9') },
        ],
      },
      listWidth: 120,
    },
    {
      name: 'department_id',
      label: i18n.t('ehs.plan.k10'),
      type: 'text',
      showInList: false,
      // 批 11：后端 ehs 预案表无 department_id 列（写入被丢弃），表单不再采集
      hideInForm: true,
    },
    {
      // 后端 responsible_dept 为自由文本列，原 department_name 无处落库
      name: 'responsible_dept',
      label: i18n.t('ehs.plan.k11'),
      type: 'text',
      showInList: false,
    },
    {
      // 后端 responsible_person
      name: 'responsible_person',
      label: i18n.t('ehs.plan.k12'),
      type: 'text',
      listWidth: 120,
    },
    {
      // 后端 effective_date（date 列）
      name: 'effective_date',
      label: i18n.t('ehs.plan.k13'),
      type: 'date',
      listWidth: 120,
    },
    {
      // 后端 expiry_date（date 列）
      name: 'expiry_date',
      label: i18n.t('ehs.plan.k14'),
      type: 'date',
      listWidth: 120,
    },
    {
      name: 'status',
      label: i18n.t('ehs.plan.k15'),
      type: 'select',
      defaultValue: 'planned',
      // 批 11：EmergencyPlanStatus 只认 draft/planned/ongoing/completed/cancelled
      options: {
        type: 'static',
        options: [
          { value: 'draft', label: i18n.t('ehs.plan.k16') },
          { value: 'planned', label: i18n.t('ehs.plan.k16') },
          { value: 'ongoing', label: i18n.t('ehs.plan.k17') },
          { value: 'completed', label: i18n.t('ehs.plan.k18') },
          { value: 'cancelled', label: i18n.t('ehs.plan.k20') },
        ],
      },
      listWidth: 100,
    },
    {
      name: 'progress',
      label: i18n.t('ehs.plan.k21'),
      type: 'number',
      listWidth: 100,
      // 批 11：后端无 progress 列，表单不再采集
      hideInForm: true,
      renderCell: (row: Record<string, unknown>, _index: number) => {
        return React.createElement('span', null, `${row.progress || 0}%`);
      },
    },
    {
      name: 'description',
      label: i18n.t('ehs.plan.k22'),
      type: 'textarea',
      showInList: false,
    },
  ],

  list: {
    columns: [
      'plan_no',
      'title',
      'plan_type',
      'responsible_person',
      'effective_date',
      'expiry_date',
      'status',
    ],
    searchFields: ['plan_no', 'title'],
    pageSize: 10,
    statusBadge: {
      field: 'status',
      colorMap: {
        draft: 'default',
        planned: 'default',
        ongoing: 'primary',
        completed: 'success',
        cancelled: 'error',
      },
      labelMap: {
        draft: i18n.t('ehs.plan.k16'),
        planned: i18n.t('ehs.plan.k23'),
        ongoing: i18n.t('ehs.plan.k24'),
        completed: i18n.t('ehs.plan.k25'),
        cancelled: i18n.t('ehs.plan.k27'),
      },
    },
    filters: [
      {
        id: 'plan_type',
        label: i18n.t('ehs.plan.k28'),
        type: 'select',
        options: [
          { label: i18n.t('ehs.plan.k29'), value: 'all' },
          { label: i18n.t('ehs.plan.k30'), value: 'training' },
          { label: i18n.t('ehs.plan.k31'), value: 'inspection' },
          { label: i18n.t('ehs.plan.k32'), value: 'audit' },
          { label: i18n.t('ehs.plan.k33'), value: 'drill' },
          { label: i18n.t('ehs.plan.k34'), value: 'improvement' },
        ],
      },
      {
        id: 'status',
        label: i18n.t('ehs.plan.k35'),
        type: 'select',
        options: [
          { label: i18n.t('ehs.plan.k36'), value: 'all' },
          { label: i18n.t('ehs.plan.k37'), value: 'planned' },
          { label: i18n.t('ehs.plan.k38'), value: 'ongoing' },
          { label: i18n.t('ehs.plan.k39'), value: 'completed' },
          { label: i18n.t('ehs.plan.k41'), value: 'cancelled' },
        ],
      },
    ],
  },

  actions: ['create', 'edit', 'detail', 'delete'],

  formSections: [
    {
      title: i18n.t('ehs.plan.k42'),
      fields: ['plan_no', 'title', 'plan_type'],
    },
    {
      title: i18n.t('ehs.plan.k43'),
      fields: ['responsible_dept', 'responsible_person', 'effective_date', 'expiry_date'],
    },
    {
      title: i18n.t('ehs.plan.k44'),
      fields: ['status', 'description'],
    },
  ],

  formColCount: 2,
  createTitle: i18n.t('ehs.plan.k45'),
  editTitle: i18n.t('ehs.plan.k46'),
  detailTitle: i18n.t('ehs.plan.k47'),
};
