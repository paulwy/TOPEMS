import { useCallback, useEffect, useState } from 'react';
import i18n from '@/i18n';
import { scmApi } from '@/api/scm';
import { formatNumber } from '@/utils/format';
import type { PolicyBundle, PolicyImpact, PolicyScope } from '@/api/scm';

/**
 * 供应链配置页的公共读写逻辑（T62）。
 *
 * 四个设置页（寻源策略 / 配额模板 / 采购阈值 / 供应商分级）共用：
 * - 从 /settings/policy 一次取回四组策略，按 scope 取出本页的值
 * - 保存走 /settings/policy/{scope}，后端整组校验，错误消息原样展示
 * - 保存成功后顺带刷新影响面（多少订单/供应商受这组配置影响）
 */
export function policyToValues(scope: PolicyScope, bundle: PolicyBundle): Record<string, string> {
  switch (scope) {
    case 'sourcing_strategy':
      return {
        default_sourcing_method: bundle.sourcing.defaultSourcingMethod,
        auto_convert_requisition: String(bundle.sourcing.autoConvertRequisition),
        min_suppliers_for_rfq: String(bundle.sourcing.minSuppliersForRfq),
        default_quote_validity_days: String(bundle.sourcing.defaultQuoteValidityDays),
      };
    case 'quota_template':
      return {
        default_allocation_method: bundle.quota.defaultAllocationMethod,
        min_quota_percentage: String(bundle.quota.minQuotaPercentage),
        auto_balance_quota: String(bundle.quota.autoBalanceQuota),
      };
    case 'purchase_threshold':
      return {
        min_purchase_amount: String(bundle.threshold.minPurchaseAmount),
        max_amount_per_order: String(bundle.threshold.maxAmountPerOrder),
        require_approval_above: String(bundle.threshold.requireApprovalAbove),
        auto_approve_below: String(bundle.threshold.autoApproveBelow),
      };
    case 'supplier_tier':
      return {
        tier_a_score_min: String(bundle.tier.tierAScoreMin),
        tier_b_score_min: String(bundle.tier.tierBScoreMin),
        tier_c_score_min: String(bundle.tier.tierCScoreMin),
        auto_evaluate: String(bundle.tier.autoEvaluate),
        evaluation_period_days: String(bundle.tier.evaluationPeriodDays),
      };
    default:
      return {};
  }
}

interface UsePolicyFormResult {
  values: Record<string, string>;
  setValues: React.Dispatch<React.SetStateAction<Record<string, string>>>;
  impact: PolicyImpact | null;
  loading: boolean;
  saving: boolean;
  error?: string;
  success?: string;
  save: () => Promise<boolean>;
  reload: () => Promise<void>;
  persisted: boolean;
}

export function usePolicyForm(scope: PolicyScope): UsePolicyFormResult {
  const [values, setValues] = useState<Record<string, string>>({});
  const [impact, setImpact] = useState<PolicyImpact | null>(null);
  const [persisted, setPersisted] = useState(false);
  const [loading, setLoading] = useState(true);
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<string | undefined>();
  const [success, setSuccess] = useState<string | undefined>();

  const reload = useCallback(async () => {
    setLoading(true);
    try {
      const res = await scmApi.settingsPolicy.get();
      if (res?.success && res.data) {
        setValues(policyToValues(scope, res.data));
        setImpact(res.data.impact ?? null);
        setPersisted(Array.isArray(res.data.persisted) && res.data.persisted.includes(scope));
      } else {
        setError(res?.message || i18n.t('scm.setting_policy_form.k1'));
      }
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    } finally {
      setLoading(false);
    }
  }, [scope]);

  useEffect(() => {
    let cancelled = false;
    (async () => {
      if (cancelled) return;
      await reload();
    })();
    return () => {
      cancelled = true;
    };
  }, [reload]);

  const save = useCallback(async () => {
    setSaving(true);
    setError(undefined);
    setSuccess(undefined);
    try {
      const res = await scmApi.settingsPolicy.update(scope, values);
      if (res?.success) {
        setSuccess(res.message || i18n.t('scm.setting_policy_form.k2'));
        await reload();
        return true;
      }
      setError(res?.message || i18n.t('scm.setting_policy_form.k3'));
      return false;
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
      return false;
    } finally {
      setSaving(false);
    }
  }, [scope, values, reload]);

  return { values, setValues, impact, loading, saving, error, success, save, reload, persisted };
}

/** 金额千分位，供影响面文案使用。 */
export function fmtMoney(v?: number | null): string {
  return formatNumber(v, 2);
}

export function fmtNum(v?: number | null): string {
  return typeof v === 'number' ? v.toLocaleString('zh-CN') : '-';
}
