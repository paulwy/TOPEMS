import React, { useState, useCallback } from 'react';
import CrudPage from '@/components/templates/CrudPage';
import type { RowAction } from '@/components/templates/list/types';
import { createCrudPageAdapter } from '@/schema-dsl/crudPageAdapter';
import { contractSchema } from '@/schemas/hrm';
import { contractApi } from '@/api/hrm';
import { useQueryClient, useMutation } from '@tanstack/react-query';
import { QUERY_KEYS } from '@/lib/reactQuery';
import { useTranslation } from 'react-i18next';
import { Dialog } from '@/components/common/Dialog';
import { FormSelect, FormField } from '@topems/shared-components';
import { Stack, Snackbar, Alert } from '@mui/material';
import { RefreshCw } from 'lucide-react';

const apiAdapter = createCrudPageAdapter(contractApi);

/**
 * `<input type="date">` 只产出 `YYYY-MM-DD`，后端 new_start_date/new_end_date 是
 * `DateTime<Utc>`（RFC3339），直接提交会 422。这里补时区后缀，空值返回 undefined
 * 让字段整体不出现（后端 Option 语义）。
 */
function toRfc3339Date(value: string | undefined | null): string | undefined {
  const raw = (value ?? '').trim();
  if (!raw) return undefined;
  if (/^\d{4}-\d{2}-\d{2}$/.test(raw)) return `${raw}T00:00:00Z`;
  return raw;
}

/** 后端返回 ISO 时间串，回填 date 输入框需要截断到日期部分 */
function toDateInputValue(value: unknown): string {
  if (typeof value !== 'string') return '';
  const raw = value.trim();
  if (!raw) return '';
  return raw.length >= 10 ? raw.slice(0, 10) : raw;
}

export default function HrmContractPage() {
  const { t } = useTranslation();
  const queryClient = useQueryClient();

  const [renewModalVisible, setRenewModalVisible] = useState(false);
  const [renewContractId, setRenewContractId] = useState('');
  const [renewFormState, setRenewFormState] = useState({
    renewal_type: 'regular',
    new_start_date: '',
    new_end_date: '',
    new_salary: '',
    renewal_reason: '',
  });
  const [notification, setNotification] = useState<{
    type: 'success' | 'error';
    message: string;
  } | null>(null);

  const showNotification = useCallback((type: 'success' | 'error', message: string) => {
    setNotification({ type, message });
  }, []);

  const handleRenew = useCallback((row: Record<string, unknown>) => {
    setRenewContractId(row.id as string);
    setRenewFormState({
      renewal_type: 'regular',
      new_start_date: toDateInputValue(row.end_date) || new Date().toISOString().slice(0, 10),
      new_end_date: '',
      new_salary: '',
      renewal_reason: '',
    });
    setRenewModalVisible(true);
  }, []);

  const renewMutation = useMutation({
    mutationFn: async (args: { contractId: string; values: Record<string, unknown> }) =>
      contractApi.renew(args.contractId, args.values),
    onSuccess: (result) => {
      if (result.success || result.code === 0) {
        showNotification('success', t('hrm.hrm_contract_page.submit'));
        setRenewModalVisible(false);
        queryClient.invalidateQueries({
          queryKey: QUERY_KEYS.HRM.CONTRACT,
          exact: false,
          refetchType: 'active',
        });
      } else {
        showNotification('error', result.message || t('hrm.hrm_contract_page.submit_1'));
      }
    },
    onError: () => {
      showNotification('error', t('hrm.hrm_contract_page.submit_1'));
    },
  });

  const handleSubmitRenew = () => {
    if (!renewFormState.new_start_date) {
      showNotification('error', t('hrm.hrm_contract_page.start_date_1'));
      return;
    }
    // 只提交有值的字段：空串会被后端按 RFC3339 解析失败
    const newStart = toRfc3339Date(renewFormState.new_start_date);
    const newEnd = toRfc3339Date(renewFormState.new_end_date);
    const salary = renewFormState.new_salary.trim();
    const values = {
      renewal_type: renewFormState.renewal_type,
      renewal_reason: renewFormState.renewal_reason || undefined,
      new_start_date: newStart,
      new_end_date: newEnd,
      new_salary: salary ? Number(salary) : undefined,
    };
    renewMutation.mutate({ contractId: renewContractId, values });
  };

  const customRowActions: RowAction[] = [
    {
      label: t('hrm.hrm_contract_page.renew'),
      icon: <RefreshCw size={16} />,
      color: 'success',
      show: (row) => row.status === 'active',
      onClick: handleRenew,
    },
  ];

  return (
    <>
      <Snackbar
        open={!!notification}
        autoHideDuration={3000}
        onClose={() => setNotification(null)}
        anchorOrigin={{ vertical: 'top', horizontal: 'right' }}
      >
        <Alert
          severity={notification?.type}
          sx={{ width: '100%' }}
        >
          {notification?.message}
        </Alert>
      </Snackbar>

      <CrudPage
        schema={contractSchema}
        apiAdapter={apiAdapter}
        customRowActions={customRowActions}
        breadcrumbs={[
          { label: t('hrm.hrm_contract_page.root') },
          { label: t('hrm.hrm_contract_page.title') },
        ]}
      />

      <Dialog
        open={renewModalVisible}
        onClose={() => setRenewModalVisible(false)}
        title={t('hrm.hrm_contract_page.contract_renewal_application')}
        maxWidth='sm'
        fullWidth
        cancelButton={{ label: t('hrm.hrm_contract_page.cancel') }}
        confirmButton={{
          label: t('hrm.hrm_contract_page.submit_2'),
          onClick: handleSubmitRenew,
        }}
      >
        <Stack
          spacing={2}
          sx={{ pt: 1 }}
        >
          <FormSelect
            name='renewal_type'
            label={t('hrm.hrm_contract_page.type_2')}
            value={renewFormState.renewal_type}
            options={[
              { value: 'regular', label: t('hrm.hrm_contract_page.k0') },
              { value: 'promotion', label: t('hrm.hrm_contract_page.k1') },
              { value: 'demotion', label: t('hrm.hrm_contract_page.k2') },
              { value: 'transfer', label: t('hrm.hrm_contract_page.k3') },
            ]}
            onChange={(value) =>
              setRenewFormState((s) => ({ ...s, renewal_type: value as string }))
            }
          />

          <Stack
            direction='row'
            spacing={2}
          >
            <FormField
              name='new_start_date'
              label={t('hrm.hrm_contract_page.start_date_3')}
              type='date'
              value={renewFormState.new_start_date}
              onChange={(e: React.ChangeEvent<HTMLInputElement>) =>
                setRenewFormState((s) => ({ ...s, new_start_date: e.target.value }))
              }
              fullWidth
              slotProps={{ inputLabel: { shrink: true } } as const}
            />
            <FormField
              name='new_end_date'
              label={t('hrm.hrm_contract_page.end_date_1')}
              type='date'
              value={renewFormState.new_end_date}
              onChange={(e: React.ChangeEvent<HTMLInputElement>) =>
                setRenewFormState((s) => ({ ...s, new_end_date: e.target.value }))
              }
              placeholder={t('hrm.hrm_contract_page.indefinite_term')}
              fullWidth
              slotProps={{ inputLabel: { shrink: true } } as const}
            />
          </Stack>

          <FormField
            name='new_salary'
            label={t('hrm.hrm_contract_page.new_salary_val')}
            type='number'
            value={renewFormState.new_salary}
            onChange={(e: React.ChangeEvent<HTMLInputElement>) =>
              setRenewFormState((s) => ({ ...s, new_salary: e.target.value }))
            }
            placeholder={t('hrm.hrm_contract_page.leave_blank_if_no_change')}
            fullWidth
          />

          <FormField
            name='renewal_reason'
            label={t('hrm.hrm_contract_page.renewal_reason')}
            value={renewFormState.renewal_reason}
            onChange={(e: React.ChangeEvent<HTMLInputElement>) =>
              setRenewFormState((s) => ({ ...s, renewal_reason: e.target.value }))
            }
            multiline
            rows={3}
            placeholder={t('hrm.hrm_contract_page.description')}
            fullWidth
          />
        </Stack>
      </Dialog>
    </>
  );
}
