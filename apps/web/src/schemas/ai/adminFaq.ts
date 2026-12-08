/**
 * AI · Copilot FAQ Schema
 *
 * 字段对齐 `core.ai_faqs`：module / question / answer 必填，keywords 库侧 JSONB 数组
 * （表单是逗号文本，由页面 adapter 拆分），status 库侧默认 active、只有更新能改，
 * 所以新建表单不提交 status，编辑时也只提供 active/disabled 两态（后端仅接受这两个值）。
 */
import React from 'react';
import { Chip } from '@mui/material';
import type { EntitySchema } from '@/schema-dsl';
import i18n from '@/i18n';

const STATUS_OPTIONS = [
  { value: 'active', label: i18n.t('ai.copilot_faq_page.k0') },
  { value: 'disabled', label: i18n.t('ai.copilot_faq_page.k1') },
];

export const adminFaqSchema: EntitySchema = {
  entity: 'ai_admin_faq',
  title: i18n.t('ai.copilot_faq_page.k2'),
  description: i18n.t('ai.copilot_faq_page.k3'),

  api: {
    module: 'ai',
    resource: 'dsh/copilot/admin/faqs',
  },

  fields: [
    {
      name: 'module',
      label: i18n.t('ai.copilot_faq_page.k4'),
      type: 'text',
      required: true,
      sortable: true,
      listWidth: 140,
      validation: [{ type: 'maxLength', value: 64 }],
    },
    {
      name: 'question',
      label: i18n.t('ai.copilot_faq_page.k5'),
      type: 'textarea',
      required: true,
      listWidth: 260,
      validation: [{ type: 'maxLength', value: 200 }],
    },
    {
      name: 'answer',
      label: i18n.t('ai.copilot_faq_page.k6'),
      type: 'textarea',
      required: true,
      hideInList: true,
      validation: [{ type: 'maxLength', value: 2000 }],
    },
    {
      name: 'keywords',
      label: i18n.t('ai.copilot_faq_page.k7'),
      type: 'text',
      listWidth: 180,
      placeholder: i18n.t('ai.copilot_faq_page.k8'),
      renderCell: (row, _index) => {
        const list = Array.isArray((row as unknown as Record<string, unknown>)['keywords'])
          ? ((row as unknown as Record<string, unknown>)['keywords'] as string[])
          : [];
        return list.length ? list.join('，') : '—';
      },
    },
    {
      name: 'category',
      label: i18n.t('ai.copilot_faq_page.k9'),
      type: 'text',
      listWidth: 120,
      validation: [{ type: 'maxLength', value: 64 }],
    },
    {
      name: 'status',
      label: i18n.t('ai.copilot_faq_page.k10'),
      type: 'select',
      hideInForm: true,
      listWidth: 100,
      options: { type: 'static', options: STATUS_OPTIONS },
      renderCell: (row, _index) => {
        const status = String((row as unknown as Record<string, unknown>)['status'] ?? '');
        return React.createElement(Chip, {
          size: 'small',
          label: STATUS_OPTIONS.find((o) => o.value === status)?.label ?? (status || '—'),
          color: status === 'active' ? 'success' : 'default',
          variant: 'outlined',
        });
      },
    },
    {
      name: 'created_at',
      label: i18n.t('ai.copilot_faq_page.k11'),
      type: 'datetime',
      readonly: true,
      hideInForm: true,
      listWidth: 160,
    },
  ],
};

export default adminFaqSchema;
