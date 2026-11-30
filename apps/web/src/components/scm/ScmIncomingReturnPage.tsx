import React, { useMemo, useState } from 'react';
import {
  Alert,
  Button,
  Dialog,
  DialogActions,
  DialogContent,
  DialogTitle,
  Stack,
  TextField,
  Typography,
} from '@mui/material';
import { CheckCircle, Truck } from 'lucide-react';
import { useQuery, useQueryClient } from '@tanstack/react-query';
import { useTranslation } from 'react-i18next';

import CrudPage from '@/components/templates/CrudPage';
import type { CrudApiAdapter } from '@/components/templates/CrudPage';
import type { RowAction } from '@/components/templates/list/types';

import { incomingReturnSchema } from '@/schemas/scm';
import { scmApi } from '@/api/scm';
import type { ReturnOrder, ReturnOrderSummary } from '@/api/scm';
import { useNotificationStore } from '@/store/notificationStore';
import i18n from '@/i18n';

const apiAdapter: CrudApiAdapter<ReturnOrder> = {
  list: async (params) => {
    const response = await scmApi.incomingReturns.list({
      page: params?.page ?? 1,
      page_size: params?.pageSize ?? 20,
      keyword: typeof params?.search === 'string' ? params.search : undefined,
      status: typeof params?.status === 'string' ? params.status : undefined,
    });
    if (!response.success || !response.data) {
      throw new Error(response.message || i18n.t('scm.incoming_return.k15'));
    }
    return { data: response.data.items || [], total: response.data.total || 0 };
  },
  // 退货单只能由「来料检验 → 不合格处置 → 退货」生成，前端不提供新建/编辑
  create: async () => {
    throw new Error(i18n.t('scm.incoming_return.k16'));
  },
  update: async () => {
    throw new Error(i18n.t('scm.incoming_return.k16'));
  },
  delete: async () => {
    throw new Error(i18n.t('scm.incoming_return.k16'));
  },
};

const StatCard: React.FC<{ label: string; value: string; hint?: string; color?: string }> = ({
  label,
  value,
  hint,
  color,
}) => (
  <Stack
    spacing={0.5}
    sx={{
      px: 2,
      py: 1.25,
      borderRadius: 2,
      border: '1px solid',
      borderColor: 'divider',
      minWidth: 150,
    }}
  >
    <Typography variant='caption' color='text.secondary'>
      {label}
    </Typography>
    <Typography variant='h6' color={color || 'text.primary'} sx={{ lineHeight: 1.2 }}>
      {value}
    </Typography>
    {hint ? (
      <Typography variant='caption' color='text.secondary'>
        {hint}
      </Typography>
    ) : null}
  </Stack>
);

const ScmIncomingReturnPage: React.FC = () => {
  const { t } = useTranslation('scm');
  const queryClient = useQueryClient();
  const addNotification = useNotificationStore((s) => s.addNotification);

  const [actionTarget, setActionTarget] = useState<{
    order: ReturnOrder;
    action: 'ship' | 'complete';
  } | null>(null);
  const [remark, setRemark] = useState('');
  const [saving, setSaving] = useState(false);

  const { data: summary } = useQuery<ReturnOrderSummary | null>({
    queryKey: ['incomingReturn', 'summary'],
    queryFn: async () => {
      const res = await scmApi.incomingReturns.list({ page: 1, page_size: 1 });
      return res.success && res.data ? res.data.summary : null;
    },
    staleTime: 30_000,
  });

  const invalidate = () => {
    queryClient.invalidateQueries({ queryKey: ['incomingReturn'], refetchType: 'active' });
  };

  const submitAction = async () => {
    if (!actionTarget) return;
    const { order, action } = actionTarget;
    setSaving(true);
    try {
      const response =
        action === 'ship'
          ? await scmApi.incomingReturns.ship(order.id, remark.trim() || undefined)
          : await scmApi.incomingReturns.complete(order.id, remark.trim() || undefined);
      if (response.success && response.data) {
        addNotification({
          type: 'success',
          message: `${order.return_number}：${response.data.changed ? '已' : '已是'}${
            response.data.status_label
          }`,
        });
        setActionTarget(null);
        setRemark('');
        invalidate();
      } else {
        addNotification({ type: 'error', message: response.message || i18n.t('scm.incoming_return.k17') });
      }
    } catch {
      addNotification({ type: 'error', message: i18n.t('scm.incoming_return.k17') });
    } finally {
      setSaving(false);
    }
  };

  const customRowActions: RowAction[] = useMemo(
    () => [
      {
        key: 'ship',
        label: t('scm.incoming_return.k18'),
        icon: <Truck size={16} />,
        color: 'primary',
        show: (row) => (row as unknown as ReturnOrder).status === 'pending',
        onClick: (row) => {
          setRemark('');
          setActionTarget({ order: row as unknown as ReturnOrder, action: 'ship' });
        },
      },
      {
        key: 'complete',
        label: t('scm.incoming_return.k19'),
        icon: <CheckCircle size={16} />,
        color: 'success',
        show: (row) => (row as unknown as ReturnOrder).status === 'shipped',
        onClick: (row) => {
          setRemark('');
          setActionTarget({ order: row as unknown as ReturnOrder, action: 'complete' });
        },
      },
    ],
    [t]
  );

  return (
    <>
      <CrudPage
        schema={incomingReturnSchema}
        apiAdapter={apiAdapter}
        customRowActions={customRowActions}
        headerContent={
          <>
            {summary && summary.pending > 0 ? (
              <Alert severity='warning' icon={<Truck size={20} />} sx={{ mb: 2 }}>
                {t('scm.incoming_return.k20', { count: summary.pending })}
              </Alert>
            ) : null}
            {summary ? (
              <Stack direction='row' spacing={1.5} sx={{ mb: 2, flexWrap: 'wrap' }}>
                <StatCard
                  label={t('scm.incoming_return.k21')}
                  value={String(summary.total)}
                  hint={t('scm.incoming_return.k25', {
                    quantity: summary.total_quantity.toLocaleString('zh-CN', {
                      maximumFractionDigits: 3,
                    }),
                  })}
                />
                <StatCard
                  label={t('scm.incoming_return.k22')}
                  value={String(summary.pending)}
                  color={summary.pending > 0 ? 'warning.main' : 'text.primary'}
                />
                <StatCard label={t('scm.incoming_return.k23')} value={String(summary.shipped)} />
                <StatCard
                  label={t('scm.incoming_return.k24')}
                  value={String(summary.completed)}
                  color='success.main'
                />
              </Stack>
            ) : null}
          </>
        }
        breadcrumbs={[{ label: 'SCM' }, { label: t('scm.incoming_return.k0') }]}
      />

      <Dialog
        open={Boolean(actionTarget)}
        onClose={() => setActionTarget(null)}
        maxWidth='xs'
        fullWidth
      >
        <DialogTitle>
          {actionTarget?.action === 'ship'
            ? t('scm.incoming_return.k26')
            : t('scm.incoming_return.k27')}
        </DialogTitle>
        <DialogContent>
          <Stack spacing={2} sx={{ pt: 1 }}>
            <Typography variant='body2' color='text.secondary'>
              {actionTarget?.order.return_number}
              {actionTarget
                ? ` · ${actionTarget.order.material_code || ''} ${
                    actionTarget.order.material_name || ''
                  } · ${actionTarget.order.return_quantity}`
                : ''}
            </Typography>
            <TextField
              size='small'
              multiline
              minRows={2}
              label={
                actionTarget?.action === 'ship'
                  ? t('scm.incoming_return.k28')
                  : t('scm.incoming_return.k29')
              }
              value={remark}
              onChange={(e) => setRemark(e.target.value)}
            />
          </Stack>
        </DialogContent>
        <DialogActions>
          <Button onClick={() => setActionTarget(null)}>{t('scm.incoming_return.k30')}</Button>
          <Button variant='contained' disabled={saving} onClick={() => void submitAction()}>
            {actionTarget?.action === 'ship'
              ? t('scm.incoming_return.k18')
              : t('scm.incoming_return.k19')}
          </Button>
        </DialogActions>
      </Dialog>
    </>
  );
};

export default ScmIncomingReturnPage;
