import React, { useEffect, useMemo, useState } from 'react';
import { formatMoney } from '@/utils/format';
import {
  Alert,
  Box,
  Button,
  Chip,
  Dialog,
  DialogActions,
  DialogContent,
  DialogTitle,
  Divider,
  Stack,
  TextField,
  ToggleButton,
  ToggleButtonGroup,
  Typography,
} from '@mui/material';
import { CheckCircle, PackageCheck, Truck, Undo2, Wallet } from 'lucide-react';
import { useQuery, useQueryClient } from '@tanstack/react-query';
import { useTranslation } from 'react-i18next';
import { useSearchParams } from 'react-router-dom';

import CrudPage from '@/components/templates/CrudPage';
import type { CrudApiAdapter } from '@/components/templates/CrudPage';
import type { RowAction } from '@/components/templates/list/types';

import { incomingReturnSchema } from '@/schemas/scm';
import { scmApi } from '@/api/scm';
import ReturnSettlementDialog from './ReturnSettlementDialog';
import ReturnStockClosureDialog from './ReturnStockClosureDialog';
import type {
  ReturnOrder,
  ReturnOrderSummary,
  ReturnFollowup,
  FollowupType,
  ClosureOverview,
} from '@/api/scm';
import { useNotificationStore } from '@/store/notificationStore';
import i18n from '@/i18n';
import { LINE_HEIGHT } from '@topems/tokens';

type ReturnRow = ReturnOrder & { followup_label?: string };

/** 把一张退货单的后续处置压成一行字，列表里直接能看到善后进展 */
const buildFollowupLabel = (list: ReturnFollowup[]): string => {
  const active = list.filter((item) => item.status !== 'waived');
  if (!active.length) {
    return list.length ? i18n.t('scm.incoming_return.k41') : '';
  }
  return active
    .map((item) => {
      if (item.followupType === 'replacement') {
        const qty = item.quantity.toLocaleString('zh-CN', { maximumFractionDigits: 3 });
        const suffix =
          item.status === 'done'
            ? i18n.t('scm.incoming_return.k56')
            : i18n.t('scm.incoming_return.k43');
        return `${i18n.t('scm.incoming_return.k32')} ${qty}（${suffix}）`;
      }
      return `${i18n.t('scm.incoming_return.k33')} ${formatMoney(item.amount)}`;
    })
    .join(' / ');
};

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
    const items = response.data.items || [];

    // 后续处置单据量很小，一次拉全量做行内标注，避免给列表接口加联表
    const followupResponse = await scmApi.returnFollowups.list({ page: 1, page_size: 500 });
    const tagMap = new Map<string, string>();
    if (followupResponse.success && followupResponse.data?.items) {
      const grouped = new Map<string, ReturnFollowup[]>();
      for (const item of followupResponse.data.items) {
        const bucket = grouped.get(item.returnOrderId);
        if (bucket) bucket.push(item);
        else grouped.set(item.returnOrderId, [item]);
      }
      grouped.forEach((value, key) => tagMap.set(key, buildFollowupLabel(value)));
    }

    return {
      data: items.map((item) => ({
        ...item,
        followup_label: tagMap.get(item.id) || '',
      })) as unknown as ReturnOrder[],
      total: response.data.total || 0,
    };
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
      borderRadius: 'var(--radius-md, 8px)',
      border: '1px solid',
      borderColor: 'divider',
      minWidth: 150,
    }}
  >
    <Typography
      variant='caption'
      color='text.secondary'
    >
      {label}
    </Typography>
    <Typography
      variant='h6'
      color={color || 'text.primary'}
      sx={{ lineHeight: LINE_HEIGHT.tight }}
    >
      {value}
    </Typography>
    {hint ? (
      <Typography
        variant='caption'
        color='text.secondary'
      >
        {hint}
      </Typography>
    ) : null}
  </Stack>
);

const statusColor = (status: string): 'default' | 'warning' | 'success' =>
  status === 'done' ? 'success' : status === 'waived' ? 'default' : 'warning';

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

  // 后续处置
  const [followupTarget, setFollowupTarget] = useState<ReturnOrder | null>(null);
  const [followupItems, setFollowupItems] = useState<ReturnFollowup[]>([]);
  const [followupLoading, setFollowupLoading] = useState(false);
  const [followupType, setFollowupType] = useState<FollowupType>('replacement');
  const [followupQuantity, setFollowupQuantity] = useState('');
  const [followupAmount, setFollowupAmount] = useState('');
  const [followupRemark, setFollowupRemark] = useState('');
  const [followupSaving, setFollowupSaving] = useState(false);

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
    queryClient.invalidateQueries({ queryKey: ['returnFollowup'], refetchType: 'active' });
  };

  const { data: closure } = useQuery<ClosureOverview | null>({
    queryKey: ['returnFollowup', 'closure'],
    queryFn: async () => {
      const res = await scmApi.returnFollowups.closureOverview(180);
      return res.success && res.data ? res.data : null;
    },
    staleTime: 15_000,
  });

  const closureById = useMemo(() => {
    const map = new Map<string, NonNullable<ClosureOverview['items']>[number]>();
    (closure?.items || []).forEach((item) => map.set(item.id, item));
    return map;
  }, [closure]);

  // T127：退货单出去了，钱怎么回来得有账——退款/换货/折让/核销
  const [settleOpen, setSettleOpen] = useState(false);
  const [closureOpen, setClosureOpen] = useState(false);
  const [closingReady, setClosingReady] = useState(false);

  // T101：从画像/工作台跳进来时带着单号或供应商名，落地即筛到那一笔
  const [searchParams, setSearchParams] = useSearchParams();
  const initialSearch = searchParams.get('keyword') ?? searchParams.get('supplier') ?? undefined;

  // T144：从「采购异常总览」跳进来时带 ?check=return|settle，落地直接开对应面板
  useEffect(() => {
    const check = searchParams.get('check');
    if (!check) return;
    if (check === 'return') setClosureOpen(true);
    else if (check === 'settle') setSettleOpen(true);
    else return;
    const next = new URLSearchParams(searchParams);
    next.delete('check');
    setSearchParams(next, { replace: true });
  }, [searchParams, setSearchParams]);
  const closeAllReady = async () => {
    setClosingReady(true);
    try {
      const res = await scmApi.returnFollowups.closeReady(180);
      if (res.success && res.data) {
        addNotification({
          type: 'success',
          message: t('scm.incoming_return.k52', { count: res.data.closed }),
        });
        invalidate();
      } else {
        addNotification({
          type: 'error',
          message: res.message || i18n.t('scm.incoming_return.k17'),
        });
      }
    } catch {
      addNotification({ type: 'error', message: i18n.t('scm.incoming_return.k17') });
    } finally {
      setClosingReady(false);
    }
  };

  const closeOne = async (item: ReturnFollowup) => {
    if (!followupTarget) return;
    setFollowupSaving(true);
    try {
      const res = await scmApi.returnFollowups.complete(item.id);
      if (res.success && res.data) {
        addNotification({
          type: 'success',
          message: t('scm.incoming_return.k53', {
            number: res.data.followupNumber,
            received: res.data.receivedQuantity,
            variance: res.data.varianceQuantity,
          }),
        });
        await loadFollowups(followupTarget.id);
        invalidate();
      } else {
        addNotification({
          type: 'error',
          message: res.message || i18n.t('scm.incoming_return.k17'),
        });
      }
    } catch {
      addNotification({ type: 'error', message: i18n.t('scm.incoming_return.k17') });
    } finally {
      setFollowupSaving(false);
    }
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
          message: response.data.changed
            ? t('scm.incoming_return.k57', {
                no: order.return_number,
                status: response.data.status_label,
              })
            : t('scm.incoming_return.k58', {
                no: order.return_number,
                status: response.data.status_label,
              }),
        });
        setActionTarget(null);
        setRemark('');
        invalidate();
      } else {
        addNotification({
          type: 'error',
          message: response.message || i18n.t('scm.incoming_return.k17'),
        });
      }
    } catch {
      addNotification({ type: 'error', message: i18n.t('scm.incoming_return.k17') });
    } finally {
      setSaving(false);
    }
  };

  const loadFollowups = async (orderId: string) => {
    setFollowupLoading(true);
    try {
      const res = await scmApi.returnFollowups.listByReturn(orderId);
      setFollowupItems(res.success && res.data ? res.data : []);
    } finally {
      setFollowupLoading(false);
    }
  };

  const openFollowup = (order: ReturnOrder) => {
    setFollowupTarget(order);
    setFollowupType('replacement');
    setFollowupQuantity(String(order.return_quantity ?? ''));
    setFollowupAmount('');
    setFollowupRemark('');
    setFollowupItems([]);
    void loadFollowups(order.id);
  };

  const submitFollowup = async () => {
    if (!followupTarget) return;
    const quantity = Number(followupQuantity);
    const amount = Number(followupAmount);
    if (followupType === 'replacement' && (!Number.isFinite(quantity) || quantity <= 0)) {
      addNotification({ type: 'error', message: t('scm.incoming_return.k34') });
      return;
    }
    if (followupType === 'deduction' && (!Number.isFinite(amount) || amount <= 0)) {
      addNotification({ type: 'error', message: t('scm.incoming_return.k35') });
      return;
    }
    setFollowupSaving(true);
    try {
      const res = await scmApi.returnFollowups.create(followupTarget.id, {
        followup_type: followupType,
        quantity: followupType === 'replacement' ? quantity : undefined,
        amount: followupType === 'deduction' ? amount : undefined,
        remark: followupRemark.trim() || undefined,
      });
      if (res.success && res.data) {
        const suffix = res.data.noticeNumber
          ? t('scm.incoming_return.k61', { no: res.data.noticeNumber })
          : '';
        addNotification({
          type: 'success',
          message: `${res.data.created ? t('scm.incoming_return.k59', { no: followupTarget.return_number }) : t('scm.incoming_return.k60', { no: followupTarget.return_number })}${
            followupType === 'replacement'
              ? t('scm.incoming_return.k32')
              : t('scm.incoming_return.k33')
          }${suffix}`,
        });
        setFollowupAmount('');
        setFollowupRemark('');
        await loadFollowups(followupTarget.id);
        invalidate();
      } else {
        addNotification({
          type: 'error',
          message: res.message || i18n.t('scm.incoming_return.k17'),
        });
      }
    } catch {
      addNotification({ type: 'error', message: i18n.t('scm.incoming_return.k17') });
    } finally {
      setFollowupSaving(false);
    }
  };

  const waiveFollowup = async (item: ReturnFollowup) => {
    if (!followupTarget) return;
    const res = await scmApi.returnFollowups.waive(item.id, t('scm.incoming_return.k41'));
    if (res.success) {
      addNotification({
        type: 'success',
        message: `${item.followupNumber} ${t('scm.incoming_return.k41')}`,
      });
      await loadFollowups(followupTarget.id);
      invalidate();
    } else {
      addNotification({ type: 'error', message: res.message || i18n.t('scm.incoming_return.k17') });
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
      {
        key: 'followup',
        label: t('scm.incoming_return.k31'),
        icon: <PackageCheck size={16} />,
        color: 'info',
        show: (row) => {
          const status = (row as unknown as ReturnOrder).status;
          return status === 'shipped' || status === 'completed';
        },
        onClick: (row) => openFollowup(row as unknown as ReturnOrder),
      },
    ],
    [t]
  );

  return (
    <>
      <CrudPage
        key={initialSearch ?? 'all'}
        initialSearch={initialSearch}
        schema={incomingReturnSchema}
        apiAdapter={apiAdapter}
        customRowActions={customRowActions}
        headerContent={
          <>
            {closure && closure.summary.closable > 0 ? (
              <Alert
                severity='info'
                icon={<PackageCheck size={20} />}
                sx={{ mb: 2 }}
                action={
                  <Button
                    color='inherit'
                    size='small'
                    disabled={closingReady}
                    onClick={() => void closeAllReady()}
                  >
                    {t('scm.incoming_return.k47')}
                  </Button>
                }
              >
                {t('scm.incoming_return.k46', { count: closure.summary.closable })}
              </Alert>
            ) : closure && closure.summary.arrived > 0 ? (
              <Alert
                severity='warning'
                icon={<PackageCheck size={20} />}
                sx={{ mb: 2 }}
              >
                {t('scm.incoming_return.k54', { count: closure.summary.arrived })}
              </Alert>
            ) : closure && closure.summary.stale > 0 ? (
              <Alert
                severity='error'
                icon={<PackageCheck size={20} />}
                sx={{ mb: 2 }}
              >
                {t('scm.incoming_return.k55', { count: closure.summary.stale })}
              </Alert>
            ) : null}
            {summary && summary.pending > 0 ? (
              <Alert
                severity='warning'
                icon={<Truck size={20} />}
                sx={{ mb: 2 }}
              >
                {t('scm.incoming_return.k20', { count: summary.pending })}
              </Alert>
            ) : null}
            {summary ? (
              <Stack
                direction='row'
                spacing={1.5}
                sx={{ mb: 2, flexWrap: 'wrap' }}
              >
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
                <StatCard
                  label={t('scm.incoming_return.k23')}
                  value={String(summary.shipped)}
                />
                <StatCard
                  label={t('scm.incoming_return.k24')}
                  value={String(summary.completed)}
                  color='success.main'
                />
              </Stack>
            ) : null}
            <Box sx={{ display: 'flex', justifyContent: 'flex-end', mb: 1 }}>
              <Button
                size='small'
                variant='outlined'
                startIcon={<Wallet size={16} />}
                onClick={() => setSettleOpen(true)}
              >
                {t('scm.return_settlement.k0')}
              </Button>
            </Box>
          </>
        }
        breadcrumbs={[{ label: 'SCM' }, { label: t('scm.incoming_return.k0') }]}
      />

      {closureOpen ? (
        <ReturnStockClosureDialog
          open
          onClose={() => setClosureOpen(false)}
          onChanged={() => {
            void queryClient.invalidateQueries();
          }}
        />
      ) : null}

      {settleOpen ? (
        <ReturnSettlementDialog
          open={settleOpen}
          onClose={() => setSettleOpen(false)}
        />
      ) : null}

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
          <Stack
            spacing={2}
            sx={{ pt: 1 }}
          >
            <Typography
              variant='body2'
              color='text.secondary'
            >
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
          <Button
            variant='contained'
            disabled={saving}
            onClick={() => void submitAction()}
          >
            {actionTarget?.action === 'ship'
              ? t('scm.incoming_return.k18')
              : t('scm.incoming_return.k19')}
          </Button>
        </DialogActions>
      </Dialog>

      <Dialog
        open={Boolean(followupTarget)}
        onClose={() => setFollowupTarget(null)}
        maxWidth='sm'
        fullWidth
      >
        <DialogTitle>
          {t('scm.incoming_return.k31')} · {followupTarget?.return_number}
        </DialogTitle>
        <DialogContent>
          <Stack
            spacing={2}
            sx={{ pt: 1 }}
          >
            <Typography
              variant='body2'
              color='text.secondary'
            >
              {[
                `${followupTarget?.material_code || ''} ${followupTarget?.material_name || ''}`.trim(),
                `${t('scm.incoming_return.k10')} ${followupTarget?.return_quantity ?? ''}`,
                followupTarget?.supplier_name || '',
              ]
                .filter(Boolean)
                .join(' · ')}
            </Typography>

            <Box>
              <Typography
                variant='subtitle2'
                sx={{ mb: 1 }}
              >
                {t('scm.incoming_return.k38')}
              </Typography>
              {followupLoading ? (
                <Typography
                  variant='body2'
                  color='text.secondary'
                >
                  …
                </Typography>
              ) : followupItems.length ? (
                <Stack spacing={1}>
                  {followupItems.map((item) => (
                    <Stack
                      key={item.id}
                      direction='row'
                      spacing={1}
                      sx={{ alignItems: 'center', flexWrap: 'wrap' }}
                    >
                      <Typography
                        variant='body2'
                        sx={{ fontWeight: 600 }}
                      >
                        {item.followupNumber}
                      </Typography>
                      <Chip
                        size='small'
                        label={item.followupTypeLabel}
                        variant='outlined'
                      />
                      <Chip
                        size='small'
                        label={
                          item.followupType === 'replacement' && item.status === 'pending'
                            ? (closureById.get(item.id)?.stateLabel ?? t('scm.incoming_return.k43'))
                            : item.statusLabel
                        }
                        color={statusColor(item.status)}
                        variant='outlined'
                      />
                      {item.followupType === 'replacement' ? (
                        <Typography
                          variant='body2'
                          color='text.secondary'
                        >
                          {item.quantity}
                          {item.status === 'done'
                            ? ` · ${t('scm.incoming_return.k49')} ${item.receivedQuantity}（${t(
                                'scm.incoming_return.k50'
                              )} ${item.varianceQuantity}）`
                            : ''}
                          {item.noticeNumber ? ` · ${item.noticeNumber}` : ''}
                        </Typography>
                      ) : (
                        <Typography
                          variant='body2'
                          color='text.secondary'
                        >
                          {formatMoney(item.amount)}
                        </Typography>
                      )}
                      {item.status === 'pending' && closureById.get(item.id)?.canClose ? (
                        <Button
                          size='small'
                          variant='outlined'
                          sx={{ ml: 'auto' }}
                          disabled={followupSaving}
                          onClick={() => void closeOne(item)}
                        >
                          {t('scm.incoming_return.k48')}
                        </Button>
                      ) : item.status === 'pending' ? (
                        <Button
                          size='small'
                          sx={{ ml: 'auto' }}
                          onClick={() => void waiveFollowup(item)}
                        >
                          {t('scm.incoming_return.k39')}
                        </Button>
                      ) : null}
                    </Stack>
                  ))}
                </Stack>
              ) : (
                <Typography
                  variant='body2'
                  color='text.secondary'
                >
                  {t('scm.incoming_return.k40')}
                </Typography>
              )}
            </Box>

            <Divider />

            <ToggleButtonGroup
              size='small'
              exclusive
              value={followupType}
              onChange={(_, value: FollowupType | null) => value && setFollowupType(value)}
            >
              <ToggleButton value='replacement'>{t('scm.incoming_return.k32')}</ToggleButton>
              <ToggleButton value='deduction'>{t('scm.incoming_return.k33')}</ToggleButton>
            </ToggleButtonGroup>

            {followupType === 'replacement' ? (
              <TextField
                size='small'
                type='number'
                label={t('scm.incoming_return.k34')}
                value={followupQuantity}
                onChange={(e) => setFollowupQuantity(e.target.value)}
                helperText={t('scm.incoming_return.k44')}
              />
            ) : (
              <TextField
                size='small'
                type='number'
                label={t('scm.incoming_return.k35')}
                value={followupAmount}
                onChange={(e) => setFollowupAmount(e.target.value)}
                helperText={t('scm.incoming_return.k45')}
              />
            )}

            <TextField
              size='small'
              multiline
              minRows={2}
              slotProps={{ inputLabel: { shrink: true } }}
              label={t('scm.incoming_return.k36')}
              value={followupRemark}
              onChange={(e) => setFollowupRemark(e.target.value)}
            />
          </Stack>
        </DialogContent>
        <DialogActions>
          <Button onClick={() => setFollowupTarget(null)}>{t('scm.incoming_return.k30')}</Button>
          <Button
            variant='contained'
            disabled={followupSaving}
            onClick={() => void submitFollowup()}
          >
            {t('scm.incoming_return.k37')}
          </Button>
        </DialogActions>
      </Dialog>
    </>
  );
};

export default ScmIncomingReturnPage;
