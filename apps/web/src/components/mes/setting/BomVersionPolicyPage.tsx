import React from 'react';
import i18n from '@/i18n';
import { MesModuleSettings, type MesSettingSectionSpec } from './MesModuleSettings';

const sections: MesSettingSectionSpec[] = [
  {
    id: 'version',
    title: i18n.t('pages.bom_version_policy_page.section'),
    color: 'info',
    fields: [
      {
        id: 'version_scheme',
        label: i18n.t('pages.bom_version_policy_page.scheme'),
        type: 'select',
        defaultValue: 'sequential',
        description: i18n.t('pages.bom_version_policy_page.scheme_desc'),
        options: [
          { label: i18n.t('pages.bom_version_policy_page.scheme_sequential'), value: 'sequential' },
          { label: i18n.t('pages.bom_version_policy_page.scheme_major_minor'), value: 'major_minor' },
        ],
      },
      {
        id: 'allow_multiple_active',
        label: i18n.t('pages.bom_version_policy_page.multi_active'),
        type: 'switch',
        defaultValue: false,
        description: i18n.t('pages.bom_version_policy_page.multi_active_desc'),
      },
      {
        id: 'change_requires_approval',
        label: i18n.t('pages.bom_version_policy_page.approval'),
        type: 'switch',
        defaultValue: true,
        description: i18n.t('pages.bom_version_policy_page.approval_desc'),
      },
      {
        id: 'effective_lead_days',
        label: i18n.t('pages.bom_version_policy_page.lead_days'),
        type: 'number',
        defaultValue: 0,
        description: i18n.t('pages.bom_version_policy_page.lead_days_desc'),
      },
    ],
  },
];

/** BOM 版本策略：读写 mes.module_settings（category=bom_version_policy）。 */
export const BomVersionPolicyPage: React.FC = () => (
  <MesModuleSettings
    category='bom_version_policy'
    title={i18n.t('pages.bom_version_policy_page.bom_0')}
    subtitle={i18n.t('pages.bom_version_policy_page.k0')}
    description={i18n.t('pages.bom_version_policy_page.bom_1')}
    sections={sections}
  />
);

export default BomVersionPolicyPage;
