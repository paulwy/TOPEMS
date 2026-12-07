import React from 'react';
import { Settings } from 'lucide-react';
import { PageContainer } from '@/components/common';
import { SettingsPageTemplate, type SettingSection } from '@/components/templates';
import { useTranslation } from 'react-i18next';
import i18n from '@/i18n';
import { usePolicyForm } from './usePolicyForm';
import PolicyImpactPanel from './PolicyImpactPanel';
import SupplierTierTable from './SupplierTierTable';
import SupplierEvalPanel from './SupplierEvalPanel';

const CATEGORY = 'supplier_tier';

export const SupplierTierPage: React.FC = () => {
  const { t } = useTranslation('scm');
  const { values, setValues, impact, loading, saving, error, success, save } =
    usePolicyForm(CATEGORY);

  const sections: SettingSection[] = [
    {
      id: 'tiers',
      title: t('scm.supplier_tier_page.k2'),
      fields: [
        {
          id: 'tier_a_score_min',
          label: t('scm.supplier_tier_page.k3'),
          type: 'number',
          value: Number(values.tier_a_score_min),
          onChange: (v) => setValues((p) => ({ ...p, tier_a_score_min: String(v) })),
        },
        {
          id: 'tier_b_score_min',
          label: t('scm.supplier_tier_page.k4'),
          type: 'number',
          value: Number(values.tier_b_score_min),
          onChange: (v) => setValues((p) => ({ ...p, tier_b_score_min: String(v) })),
        },
        {
          id: 'tier_c_score_min',
          label: t('scm.supplier_tier_page.k5'),
          type: 'number',
          value: Number(values.tier_c_score_min),
          onChange: (v) => setValues((p) => ({ ...p, tier_c_score_min: String(v) })),
        },
        {
          id: 'auto_evaluate',
          label: t('scm.supplier_tier_page.k6'),
          type: 'switch',
          value: values.auto_evaluate === 'true',
          onChange: (v) => setValues((p) => ({ ...p, auto_evaluate: String(v) })),
        },
        {
          id: 'evaluation_period_days',
          label: t('scm.supplier_tier_page.k7'),
          type: 'number',
          value: Number(values.evaluation_period_days),
          onChange: (v) => setValues((p) => ({ ...p, evaluation_period_days: String(v) })),
        },
      ],
    },
    {
      id: 'impact',
      title: t('scm.supplier_tier_page.k10'),
      content: (
        <PolicyImpactPanel
          scope={CATEGORY}
          impact={impact}
          values={values}
        />
      ),
    },
    {
      id: 'auto_eval',
      title: t('scm.supplier_tier_page.k11'),
      description: t('scm.supplier_tier_page.k12'),
      content: <SupplierEvalPanel />,
    },
    {
      id: 'tiers_result',
      title: t('scm.supplier_tier_page.k13'),
      description: t('scm.supplier_tier_page.k14'),
      content: <SupplierTierTable />,
    },
  ];

  const handleSave = async () => {
    await save();
  };

  return (
    <PageContainer
      title={t('scm.supplier_tier_page.k0')}
      subtitle={t('scm.supplier_tier_page.k1')}
      padding={false}
      maxWidth={false}
    >
      <SettingsPageTemplate
        title={t('scm.supplier_tier_page.k2')}
        description={i18n.t('scm.setting_supplier_tier_page.r1')}
        icon={<Settings size={24} />}
        sections={sections}
        loading={loading}
        saving={saving}
        error={error}
        success={success}
        showSaveButton
        onSave={handleSave}
      />
    </PageContainer>
  );
};

export default SupplierTierPage;
