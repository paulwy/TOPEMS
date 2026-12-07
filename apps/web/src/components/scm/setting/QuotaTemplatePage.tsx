import React from 'react';
import { Settings } from 'lucide-react';
import { PageContainer } from '@/components/common';
import { SettingsPageTemplate, type SettingSection } from '@/components/templates';
import { useTranslation } from 'react-i18next';
import i18n from '@/i18n';
import { usePolicyForm } from './usePolicyForm';
import PolicyImpactPanel from './PolicyImpactPanel';
import SupplierQuotaPanel from './SupplierQuotaPanel';

const CATEGORY = 'quota_template';

export const QuotaTemplatePage: React.FC = () => {
  const { t } = useTranslation('scm');
  const { values, setValues, impact, loading, saving, error, success, save } =
    usePolicyForm(CATEGORY);

  const sections: SettingSection[] = [
    {
      id: 'basic',
      title: t('scm.quota_template_page.k2'),
      fields: [
        {
          id: 'default_allocation_method',
          label: t('scm.quota_template_page.k3'),
          type: 'select',
          value: values.default_allocation_method,
          options: [
            { label: t('scm.quota_template_page.k4'), value: 'proportional' },
            { label: t('scm.quota_template_page.k5'), value: 'fixed' },
            { label: t('scm.quota_template_page.k6'), value: 'manual' },
          ],
          onChange: (v) => setValues((p) => ({ ...p, default_allocation_method: String(v) })),
        },
        {
          id: 'min_quota_percentage',
          label: t('scm.quota_template_page.k7'),
          type: 'number',
          value: Number(values.min_quota_percentage),
          onChange: (v) => setValues((p) => ({ ...p, min_quota_percentage: String(v) })),
        },
        {
          id: 'auto_balance_quota',
          label: t('scm.quota_template_page.k8'),
          type: 'switch',
          value: values.auto_balance_quota === 'true',
          onChange: (v) => setValues((p) => ({ ...p, auto_balance_quota: String(v) })),
        },
      ],
    },
    {
      id: 'impact',
      title: t('scm.quota_template_page.k11'),
      content: (
        <PolicyImpactPanel
          scope={CATEGORY}
          impact={impact}
          values={values}
        />
      ),
    },
    {
      id: 'material_quota',
      title: t('scm.quota_template_page.k12'),
      description: t('scm.quota_template_page.k13'),
      content: <SupplierQuotaPanel />,
    },
  ];

  const handleSave = async () => {
    await save();
  };

  return (
    <PageContainer
      title={t('scm.quota_template_page.k0')}
      subtitle={t('scm.quota_template_page.k1')}
      padding={false}
      maxWidth={false}
    >
      <SettingsPageTemplate
        title={t('scm.quota_template_page.k2')}
        description={i18n.t('scm.setting_quota_template_page.r1')}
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

export default QuotaTemplatePage;
