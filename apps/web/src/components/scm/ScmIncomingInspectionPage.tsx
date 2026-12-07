import React, { useEffect, useState } from 'react';
import { CheckCircle, PackageCheck, ShieldAlert, XCircle } from 'lucide-react';
import {
  Alert,
  Button,
  Dialog,
  DialogActions,
  DialogContent,
  DialogTitle,
  FormControlLabel,
  Radio,
  RadioGroup,
  Stack,
  TextField,
  Typography,
} from '@mui/material';
import { useQuery, useQueryClient } from '@tanstack/react-query';
import { useTranslation } from 'react-i18next';

import CrudPage from '@/components/templates/CrudPage';
import InspectionConsistencyDialog from '@/components/scm/InspectionConsistencyDialog';
import type { CrudApiAdapter } from '@/components/templates/CrudPage';
import type { RowAction } from '@/components/templates/list/types';

import { incomingInspectionSchema } from '@/schemas/scm';
import { scmApi } from '@/api/scm';
import type {
  IncomingInspection,
  CreateIncomingInspectionRequest,
  UpdateIncomingInspectionRequest,
  DispositionPreview,
  InspectionConsistencyOverview,
} from '@/api/scm';
import { useNotificationStore } from '@/store/notificationStore';
import i18n from '@/i18n';

const apiAdapter: CrudApiAdapter<IncomingInspection> = {
  list: async (params) => {
    const response = await scmApi.incomingInspections.list(params);
    if (!response.success || !response.data) {
      throw new Error(response.message || i18n.t('scm.scm_incoming_inspection_page.k0'));
    }
    // 后端返回 { inspections, total, page, page_size }（非共享 items 结构）
    const data = response.data as unknown as {
      inspections?: IncomingInspection[];
      total?: number;
    };
    return {
      data: data.inspections || [],
      total: data.total || 0,
    };
  },
  create: async (data) => {
    const response = await scmApi.incomingInspections.create(
      data as unknown as CreateIncomingInspectionRequest
    );
    if (!response.success || !response.data) {
      throw new Error(response.message || i18n.t('scm.scm_incoming_inspection_page.k1'));
    }
    return response.data;
  },
  update: async (id, data) => {
    const response = await scmApi.incomingInspections.update(
      id,
      data as unknown as UpdateIncomingInspectionRequest
    );
    if (!response.success || !response.data) {
      throw new Error(response.message || i18n.t('scm.scm_incoming_inspection_page.k2'));
    }
    return response.data;
  },
  delete: async (id) => {
    const response = await scmApi.incomingInspections.delete(id);
    if (!response.success) {
      throw new Error(response.message || i18n.t('scm.scm_incoming_inspection_page.k3'));
    }
  },
};

const ScmIncomingInspectionPage: React.FC = () => {
  const { t } = useTranslation('scm');
  const queryClient = useQueryClient();
  const addNotification = useNotificationStore((s) => s.addNotification);

  const [dispositionTarget, setDispositionTarget] = useState<IncomingInspection | null>(null);
  const [dispositionPreview, setDispositionPreview] = useState<DispositionPreview | null>(null);
  const [dispositionAction, setDispositionAction] = useState<'return' | 'scrap' | 'accept' | ''>(
    ''
  );
  const [dispositionReason, setDispositionReason] = useState('');
  const [dispositionSaving, setDispositionSaving] = useState(false);
  const [previewLoading, setPreviewLoading] = useState(false);
  const [previewError, setPreviewError] = useState('');
  const [consistencyOpen, setConsistencyOpen] = useState(false);

  // 检验单一致性体检：数量/状态/处置/入库单互相矛盾的单据
  const { data: consistency } = useQuery<InspectionConsistencyOverview | null>({
    queryKey: ['incomingInspection', 'consistency'],
    queryFn: async () => {
      const res = await scmApi.incomingInspections.consistency();
      return res.success && res.data ? res.data : null;
    },
    staleTime: 60_000,
  });

  useEffect(() => {
    if (!dispositionTarget) return;
    setDispositionPreview(null);
    setDispositionAction('');
    setDispositionReason('');
    setPreviewError('');
    setPreviewLoading(true);
    void scmApi.incomingInspections
      .dispositionPreview(dispositionTarget.id)
      .then((res) => {
        if (res.success && res.data) {
          setDispositionPreview(res.data);
          if (res.data.blockReason) setPreviewError(res.data.blockReason);
        } else {
          setPreviewError(res.message || i18n.t('scm.scm_incoming_inspection_page.k44'));
        }
      })
      .catch(() => setPreviewError(i18n.t('scm.scm_incoming_inspection_page.k44')))
      .finally(() => setPreviewLoading(false));
  }, [dispositionTarget]);

  const submitDisposition = async () => {
    if (!dispositionTarget || !dispositionAction) return;
    setDispositionSaving(true);
    try {
      const response = await scmApi.incomingInspections.applyDisposition(dispositionTarget.id, {
        action: dispositionAction,
        reason: dispositionReason.trim() || undefined,
      });
      if (response.success) {
        const data = response.data;
        addNotification({
          type: 'success',
          message:
            data?.inboundOrderNumber != null
              ? t('scm.scm_incoming_inspection_page.k42', {
                  number: data.inboundOrderNumber,
                  quantity: data.quantity ?? data.failedQuantity,
                })
              : data?.returnOrderNumber != null
                ? t('scm.scm_incoming_inspection_page.k45', { number: data.returnOrderNumber })
                : t('scm.scm_incoming_inspection_page.k43'),
        });
        setDispositionTarget(null);
        invalidate();
      } else {
        addNotification({
          type: 'error',
          message: response.message || t('scm.scm_incoming_inspection_page.k44'),
        });
      }
    } finally {
      setDispositionSaving(false);
    }
  };

  const invalidate = () => {
    queryClient.invalidateQueries({
      queryKey: [incomingInspectionSchema.entity],
      refetchType: 'active',
    });
  };

  const customRowActions: RowAction[] = [
    {
      key: 'pass',
      label: t('scm.scm_incoming_inspection_page.k4'),
      icon: <CheckCircle size={16} />,
      color: 'success',
      show: (row) => (row as unknown as IncomingInspection).status === 'pending',
      confirm: true,
      confirmMessage: t('scm.scm_incoming_inspection_page.k5'),
      onClick: async (row) => {
        const item = row as unknown as IncomingInspection;
        const response = await scmApi.incomingInspections.pass(item.id, {
          passed_quantity: item.inspected_quantity ?? 0,
          remarks: t('scm.scm_incoming_inspection_page.k8'),
        });
        if (response.success) {
          addNotification({
            type: 'success',
            message: t('scm.scm_incoming_inspection_page.k6'),
          });
          invalidate();
        } else {
          addNotification({
            type: 'error',
            message: response.message || t('scm.scm_incoming_inspection_page.k7'),
          });
        }
      },
    },
    {
      key: 'toInbound',
      label: t('scm.scm_incoming_inspection_page.k15'),
      icon: <PackageCheck size={16} />,
      color: 'primary',
      // 只有「检验合格且还没入过库」的单据能转质检入库
      show: (row) => {
        const item = row as unknown as IncomingInspection;
        return item.status === 'passed' && !item.inbound_order_number;
      },
      confirm: true,
      confirmMessage: t('scm.scm_incoming_inspection_page.k16'),
      onClick: async (row) => {
        const item = row as unknown as IncomingInspection;
        const response = await scmApi.incomingInspections.toInbound(item.id);
        if (response.success && response.data) {
          addNotification({
            type: 'success',
            message: t('scm.scm_incoming_inspection_page.k19', {
              number: response.data.inboundOrderNumber,
              quantity: response.data.quantity,
            }),
          });
          invalidate();
        } else {
          addNotification({
            type: 'error',
            message: response.message || t('scm.scm_incoming_inspection_page.k20'),
          });
        }
      },
    },
    {
      key: 'reject',
      label: t('scm.scm_incoming_inspection_page.k9'),
      icon: <XCircle size={16} />,
      color: 'error',
      show: (row) => (row as unknown as IncomingInspection).status === 'pending',
      confirm: true,
      confirmMessage: t('scm.scm_incoming_inspection_page.k10'),
      onClick: async (row) => {
        const item = row as unknown as IncomingInspection;
        const response = await scmApi.incomingInspections.reject(item.id, {
          passed_quantity: 0,
          failed_quantity: item.inspected_quantity ?? 0,
          remarks: t('scm.scm_incoming_inspection_page.k11'),
        });
        if (response.success) {
          addNotification({
            type: 'success',
            message: t('scm.scm_incoming_inspection_page.k12'),
          });
          invalidate();
        } else {
          addNotification({
            type: 'error',
            message: response.message || t('scm.scm_incoming_inspection_page.k13'),
          });
        }
      },
    },
    {
      key: 'disposition',
      label: t('scm.scm_incoming_inspection_page.k34'),
      icon: <ShieldAlert size={16} />,
      color: 'warning',
      // 判不合格且还没处置的单据才需要处置（退货/报废/让步接收）
      show: (row) => {
        const item = row as unknown as IncomingInspection;
        return item.status === 'failed' && !item.disposition_type;
      },
      onClick: (row) => setDispositionTarget(row as unknown as IncomingInspection),
    },
  ];

  return (
    <>
      <CrudPage
        schema={incomingInspectionSchema}
        apiAdapter={apiAdapter}
        customRowActions={customRowActions}
        headerContent={
          consistency && consistency.summary.issueCount > 0 ? (
            <Alert
              severity='warning'
              icon={<ShieldAlert size={20} />}
              onClick={() => setConsistencyOpen(true)}
              sx={{ mb: 2, cursor: 'pointer', alignItems: 'center' }}
            >
              {t('scm.incoming_inspection.k34', {
                issues: consistency.summary.issueInspections,
                high: consistency.summary.highSeverity,
                fixable: consistency.summary.fixable,
              })}
            </Alert>
          ) : null
        }
        // 已出检验结论（passed/failed）的单据是质量追溯凭证，不允许删除
        rowActionGuard={(action, row) =>
          action === 'delete' ? (row as unknown as IncomingInspection).status === 'pending' : true
        }
        breadcrumbs={[{ label: 'SCM' }, { label: t('scm.scm_incoming_inspection_page.k14') }]}
      />

      <InspectionConsistencyDialog
        open={consistencyOpen}
        onClose={() => setConsistencyOpen(false)}
        onChanged={() => {
          void queryClient.invalidateQueries({ queryKey: ['incomingInspection'] });
        }}
      />

      <Dialog
        open={Boolean(dispositionTarget)}
        onClose={() => setDispositionTarget(null)}
        maxWidth='xs'
        fullWidth
      >
        <DialogTitle>{t('scm.scm_incoming_inspection_page.k34')}</DialogTitle>
        <DialogContent>
          <Stack
            spacing={2}
            sx={{ pt: 1 }}
          >
            <Typography
              variant='body2'
              color='text.secondary'
            >
              {dispositionTarget?.inspection_number}
              {dispositionPreview
                ? ` · ${t('scm.scm_incoming_inspection_page.k35', {
                    quantity: dispositionPreview.failedQuantity,
                  })}`
                : ''}
            </Typography>
            {previewLoading && <Typography variant='body2'>…</Typography>}
            {previewError && (
              <Typography
                variant='body2'
                color='error'
              >
                {previewError}
              </Typography>
            )}
            <RadioGroup
              value={dispositionAction}
              onChange={(e) =>
                setDispositionAction(e.target.value as 'return' | 'scrap' | 'accept')
              }
            >
              <FormControlLabel
                value='return'
                control={<Radio size='small' />}
                label={t('scm.scm_incoming_inspection_page.k36')}
              />
              <FormControlLabel
                value='scrap'
                control={<Radio size='small' />}
                label={t('scm.scm_incoming_inspection_page.k37')}
              />
              <FormControlLabel
                value='accept'
                control={<Radio size='small' />}
                label={t('scm.scm_incoming_inspection_page.k38')}
              />
            </RadioGroup>
            <TextField
              size='small'
              multiline
              minRows={2}
              label={t('scm.scm_incoming_inspection_page.k39')}
              value={dispositionReason}
              onChange={(e) => setDispositionReason(e.target.value)}
            />
          </Stack>
        </DialogContent>
        <DialogActions>
          <Button onClick={() => setDispositionTarget(null)}>
            {t('scm.scm_incoming_inspection_page.k40')}
          </Button>
          <Button
            variant='contained'
            disabled={
              !dispositionAction || dispositionSaving || Boolean(dispositionPreview?.blockReason)
            }
            onClick={() => void submitDisposition()}
          >
            {t('scm.scm_incoming_inspection_page.k41')}
          </Button>
        </DialogActions>
      </Dialog>
    </>
  );
};

export default ScmIncomingInspectionPage;
