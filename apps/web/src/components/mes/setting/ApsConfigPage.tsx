import React from 'react';
import i18n from '@/i18n';
import { MesModuleSettings, type MesSettingSectionSpec } from './MesModuleSettings';

const sections: MesSettingSectionSpec[] = [
  {
    id: 'aps',
    title: i18n.t('pages.aps_config_page.section'),
    color: 'primary',
    fields: [
      {
        id: 'scheduling_strategy',
        label: i18n.t('pages.aps_config_page.strategy'),
        type: 'select',
        defaultValue: 'finite',
        description: i18n.t('pages.aps_config_page.strategy_desc'),
        options: [
          { label: i18n.t('pages.aps_config_page.strategy_finite'), value: 'finite' },
          { label: i18n.t('pages.aps_config_page.strategy_infinite'), value: 'infinite' },
        ],
      },
      {
        id: 'planning_horizon_days',
        label: i18n.t('pages.aps_config_page.horizon'),
        type: 'number',
        defaultValue: 30,
        description: i18n.t('pages.aps_config_page.horizon_desc'),
      },
      {
        id: 'default_shift_hours',
        label: i18n.t('pages.aps_config_page.shift_hours'),
        type: 'number',
        defaultValue: 8,
        description: i18n.t('pages.aps_config_page.shift_hours_desc'),
      },
      {
        id: 'auto_reschedule',
        label: i18n.t('pages.aps_config_page.auto_reschedule'),
        type: 'switch',
        defaultValue: false,
        description: i18n.t('pages.aps_config_page.auto_reschedule_desc'),
      },
    ],
  },
];

/** APS 排程配置：读写 mes.module_settings（category=aps_config）。 */
export const ApsConfigPage: React.FC = () => (
  <MesModuleSettings
    category='aps_config'
    title={i18n.t('pages.aps_config_page.aps_0')}
    subtitle={i18n.t('pages.aps_config_page.k0')}
    description={i18n.t('pages.aps_config_page.aps_1')}
    sections={sections}
  />
);

export default ApsConfigPage;
