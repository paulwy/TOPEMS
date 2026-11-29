import React from 'react';
import i18n from '@/i18n';
import { MesModuleSettings, type MesSettingSectionSpec } from './MesModuleSettings';

const sections: MesSettingSectionSpec[] = [
  {
    id: 'oee',
    title: i18n.t('pages.equipment_threshold_page.oee_section'),
    description: i18n.t('pages.equipment_threshold_page.oee_desc'),
    color: 'warning',
    fields: [
      {
        id: 'oee_warning_threshold',
        label: i18n.t('pages.equipment_threshold_page.oee_warning'),
        type: 'number',
        defaultValue: 75,
      },
      {
        id: 'oee_critical_threshold',
        label: i18n.t('pages.equipment_threshold_page.oee_critical'),
        type: 'number',
        defaultValue: 60,
      },
    ],
  },
  {
    id: 'downtime',
    title: i18n.t('pages.equipment_threshold_page.downtime_section'),
    description: i18n.t('pages.equipment_threshold_page.downtime_desc'),
    color: 'error',
    fields: [
      {
        id: 'downtime_warning_minutes',
        label: i18n.t('pages.equipment_threshold_page.downtime_warning'),
        type: 'number',
        defaultValue: 30,
      },
      {
        id: 'downtime_critical_minutes',
        label: i18n.t('pages.equipment_threshold_page.downtime_critical'),
        type: 'number',
        defaultValue: 60,
      },
    ],
  },
  {
    id: 'maintenance',
    title: i18n.t('pages.equipment_threshold_page.maintenance_section'),
    description: i18n.t('pages.equipment_threshold_page.maintenance_desc'),
    color: 'info',
    fields: [
      {
        id: 'maintenance_interval_days',
        label: i18n.t('pages.equipment_threshold_page.maintenance_interval'),
        type: 'number',
        defaultValue: 90,
      },
      {
        id: 'calibration_interval_days',
        label: i18n.t('pages.equipment_threshold_page.calibration_interval'),
        type: 'number',
        defaultValue: 180,
      },
    ],
  },
];

/** 设备阈值：读写 mes.module_settings（category=equipment_threshold）。 */
export const EquipmentThresholdPage: React.FC = () => (
  <MesModuleSettings
    category='equipment_threshold'
    title={i18n.t('pages.equipment_threshold_page.k2')}
    subtitle={i18n.t('pages.equipment_threshold_page.k1')}
    description={i18n.t('pages.equipment_threshold_page.desc')}
    sections={sections}
  />
);

export default EquipmentThresholdPage;
