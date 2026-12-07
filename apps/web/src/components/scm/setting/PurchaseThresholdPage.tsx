import React from 'react';
import { Settings } from 'lucide-react';
import { PageContainer } from '@/components/common';
import { SettingsPageTemplate, type SettingSection } from '@/components/templates';
import { useTranslation } from 'react-i18next';
import i18n from '@/i18n';
import { usePolicyForm } from './usePolicyForm';
import PolicyImpactPanel from './PolicyImpactPanel';

const CATEGORY = 'purchase_threshold';

export const PurchaseThresholdPage: React.FC = () => {
  const { t } = useTranslation('scm');
  const { values, setValues, impact, loading, saving, error, success, save } =
    usePolicyForm(CATEGORY);

  const sections: SettingSection[] = [
    {
      id: 'thresholds',
      title: t('scm.purchase_threshold_page.k2'),
      fields: [
        {
          id: 'min_purchase_amount',
          label: t('scm.purchase_threshold_page.k3'),
          type: 'number',
          value: Number(values.min_purchase_amount),
          onChange: (v) => setValues((p) => ({ ...p, min_purchase_amount: String(v) })),
        },
        {
          id: 'max_amount_per_order',
          label: t('scm.purchase_threshold_page.k4'),
          type: 'number',
          value: Number(values.max_amount_per_order),
          onChange: (v) => setValues((p) => ({ ...p, max_amount_per_order: String(v) })),
        },
        {
          id: 'require_approval_above',
          label: t('scm.purchase_threshold_page.k5'),
          type: 'number',
          value: Number(values.require_approval_above),
          onChange: (v) => setValues((p) => ({ ...p, require_approval_above: String(v) })),
        },
        {
          id: 'auto_approve_below',
          label: t('scm.purchase_threshold_page.k6'),
          type: 'number',
          value: Number(values.auto_approve_below),
          onChange: (v) => setValues((p) => ({ ...p, auto_approve_below: String(v) })),
        },
      ],
    },
    {
      id: 'impact',
      title: t('scm.purchase_threshold_page.k9'),
      content: (
        <PolicyImpactPanel
          scope={CATEGORY}
          impact={impact}
          values={values}
        />
      ),
    },
  ];

  const handleSave = async () => {
    await save();
  };

  return (
    <PageContainer
      title={t('scm.purchase_threshold_page.k0')}
      subtitle={t('scm.purchase_threshold_page.k1')}
      padding={false}
      maxWidth={false}
    >
      <SettingsPageTemplate
        title={t('scm.purchase_threshold_page.k2')}
        description={i18n.t('scm.setting_purchase_threshold_page.r1')}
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

export default PurchaseThresholdPage;
