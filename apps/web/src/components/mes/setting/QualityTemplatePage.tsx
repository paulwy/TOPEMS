import React from 'react';
import i18n from '@/i18n';
import { MesModuleSettings, type MesSettingSectionSpec } from './MesModuleSettings';

const sections: MesSettingSectionSpec[] = [
  {
    id: 'template',
    title: i18n.t('pages.quality_template_page.section'),
    color: 'success',
    fields: [
      {
        id: 'default_inspection_type',
        label: i18n.t('pages.quality_template_page.inspection_type'),
        type: 'select',
        defaultValue: 'final',
        description: i18n.t('pages.quality_template_page.inspection_type_desc'),
        options: [
          { label: i18n.t('pages.quality_template_page.type_incoming'), value: 'incoming' },
          { label: i18n.t('pages.quality_template_page.type_process'), value: 'process' },
          { label: i18n.t('pages.quality_template_page.type_final'), value: 'final' },
        ],
      },
      {
        id: 'sampling_standard',
        label: i18n.t('pages.quality_template_page.sampling_standard'),
        type: 'select',
        defaultValue: 'gb2828',
        description: i18n.t('pages.quality_template_page.sampling_standard_desc'),
        options: [
          { label: i18n.t('pages.quality_template_page.sampling_gb'), value: 'gb2828' },
          { label: i18n.t('pages.quality_template_page.sampling_iso'), value: 'iso2859' },
        ],
      },
      {
        id: 'default_aql',
        label: i18n.t('pages.quality_template_page.aql'),
        type: 'number',
        defaultValue: 1.0,
        description: i18n.t('pages.quality_template_page.aql_desc'),
      },
      {
        id: 'require_measurement',
        label: i18n.t('pages.quality_template_page.measurement'),
        type: 'switch',
        defaultValue: true,
        description: i18n.t('pages.quality_template_page.measurement_desc'),
      },
    ],
  },
];

/** 质量模板：读写 mes.module_settings（category=quality_template）。 */
export const QualityTemplatePage: React.FC = () => (
  <MesModuleSettings
    category='quality_template'
    title={i18n.t('pages.quality_template_page.k2')}
    subtitle={i18n.t('pages.quality_template_page.k1')}
    description={i18n.t('pages.quality_template_page.desc')}
    sections={sections}
  />
);

export default QualityTemplatePage;
