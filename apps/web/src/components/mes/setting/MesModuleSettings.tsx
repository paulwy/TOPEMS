import React, { useCallback, useEffect, useState } from 'react';
import { Settings } from 'lucide-react';
import { SettingsPageTemplate } from '@/components/templates';
import type {
  SettingField,
  SettingSection,
  SettingValueType,
} from '@/components/templates/SettingsPageTemplate';
import i18n from '@/i18n';
import { logger } from '@/utils/logger';
import { mesSettingsApi } from '@/api/mes/settings';

export interface MesSettingFieldSpec {
  id: string;
  label: string;
  type: 'text' | 'number' | 'select' | 'switch';
  /** 库里没有记录时展示的默认值（不是假数据：页面会标注“尚未配置”） */
  defaultValue: string | number | boolean;
  description?: string;
  options?: Array<{ label: string; value: string }>;
  validation?: SettingField['validation'];
}

export interface MesSettingSectionSpec {
  id: string;
  title: string;
  description?: string;
  color?: SettingSection['color'];
  fields: MesSettingFieldSpec[];
}

interface MesModuleSettingsProps {
  category: string;
  title: string;
  subtitle?: string;
  description?: string;
  sections: MesSettingSectionSpec[];
}

/**
 * MES 设置页通用实现：读写 `mes.module_settings`（category + key + value）。
 * 后端无记录时返回空对象，页面标注“尚未配置”；保存后回读库里的值再渲染。
 * 所有字段都落真实表，不再出现“页面建设中”的空壳。
 */
export const MesModuleSettings: React.FC<MesModuleSettingsProps> = ({
  category,
  title,
  subtitle,
  description,
  sections,
}) => {
  const [values, setValues] = useState<Record<string, string>>({});
  const [loading, setLoading] = useState(true);
  const [saving, setSaving] = useState(false);
  const [configured, setConfigured] = useState(false);

  const loadSettings = useCallback(async () => {
    setLoading(true);
    try {
      const response = await mesSettingsApi.getSettings(category);
      const stored = response?.success ? (response.data?.settings ?? {}) : {};
      setValues(stored);
      setConfigured(Object.keys(stored).length > 0);
    } catch (e) {
      logger.error(`[MES ${category}] 加载设置失败`, e);
    } finally {
      setLoading(false);
    }
  }, [category]);

  useEffect(() => {
    loadSettings();
  }, [loadSettings]);

  const handleSave = useCallback(
    async (data: Record<string, SettingValueType>) => {
      setSaving(true);
      try {
        const payload: Record<string, string> = {};
        Object.entries(data).forEach(([k, v]) => {
          payload[k] = String(v ?? '');
        });
        const response = await mesSettingsApi.updateSettings(category, payload);
        if (!response?.success) {
          throw new Error(response?.message || 'save failed');
        }
        setValues(response.data?.settings ?? payload);
        setConfigured(true);
      } catch (e) {
        logger.error(`[MES ${category}] 保存设置失败`, e);
        throw e;
      } finally {
        setSaving(false);
      }
    },
    [category]
  );

  const toFieldValue = (spec: MesSettingFieldSpec): SettingValueType => {
    const raw = values[spec.id];
    if (spec.type === 'switch') {
      return raw === undefined ? spec.defaultValue : raw === 'true';
    }
    if (spec.type === 'number') {
      const n = Number(raw);
      return raw === undefined || Number.isNaN(n) ? spec.defaultValue : n;
    }
    return raw === undefined ? spec.defaultValue : raw;
  };

  const builtSections: SettingSection[] = sections.map((section) => ({
    id: section.id,
    title: section.title,
    description: section.description,
    icon: <Settings size={20} />,
    color: section.color,
    fields: section.fields.map((spec) => ({
      id: spec.id,
      label: spec.label,
      type: spec.type,
      value: toFieldValue(spec),
      description: spec.description,
      options: spec.options,
      validation: spec.validation,
    })),
  }));

  return (
    <SettingsPageTemplate
      title={title}
      subtitle={subtitle}
      description={
        loading || configured
          ? (description ?? title)
          : `${description ?? title}（${i18n.t('mes.settings.not_configured')}）`
      }
      icon={<Settings size={24} />}
      sections={loading ? [] : builtSections}
      loading={loading}
      saving={saving}
      onSave={handleSave}
    />
  );
};

export default MesModuleSettings;
