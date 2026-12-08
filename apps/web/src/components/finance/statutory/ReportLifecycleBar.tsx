import { useState } from 'react';
import {
  Alert,
  Box,
  Button,
  Chip,
  Dialog,
  DialogActions,
  DialogContent,
  DialogContentText,
  DialogTitle,
  TextField,
  Typography,
} from '@mui/material';
import { useMutation } from '@tanstack/react-query';
import { useTranslation } from 'react-i18next';
import { reportApi } from '@/api/finance/report';
import type { ReportLifecycleRequest } from '@/api/finance/report';

/** 法定报表三类，对应后端 financial_reports.report_type */
export type StatutoryReportType = 'balance_sheet' | 'income_statement' | 'cash_flow';

interface ReportLifecycleBarProps {
  reportId: string;
  reportType: StatutoryReportType;
  /** 后端 financial_reports.status：draft / pending / approved / rejected / locked */
  status: string;
  approvalStatus?: string;
  /** 动作成功后回调，通常用于 invalidate 报表 query 以取回最新状态 */
  onChanged: () => void;
}

const KNOWN_STATUS = ['draft', 'pending', 'approved', 'rejected', 'locked'] as const;

type LifecycleAction = 'submit' | 'approve' | 'reject' | 'lock' | 'unlock';

const ACTION_METHOD: Record<LifecycleAction, (req: ReportLifecycleRequest) => Promise<unknown>> = {
  submit: (req) => reportApi.submitReportForApproval(req),
  approve: (req) => reportApi.approveReport(req),
  reject: (req) => reportApi.rejectReport(req),
  lock: (req) => reportApi.lockReport(req),
  unlock: (req) => reportApi.unlockReport(req),
};

/** 状态 → 允许的动作，与后端 SQL 的 WHERE 条件严格对齐（draft/rejected→pending→approved→locked） */
function allowedActions(status: string): LifecycleAction[] {
  switch (status) {
    case 'draft':
    case 'rejected':
      return ['submit'];
    case 'pending':
      return ['approve', 'reject'];
    case 'approved':
      return ['lock'];
    case 'locked':
      return ['unlock'];
    default:
      return [];
  }
}

const STATUS_COLOR: Record<string, 'default' | 'info' | 'success' | 'error' | 'warning'> = {
  draft: 'default',
  pending: 'info',
  approved: 'success',
  rejected: 'error',
  locked: 'warning',
};

function readErrorMessage(error: unknown): string | undefined {
  const responseMessage = (error as { response?: { data?: { message?: string } } })?.response?.data
    ?.message;
  if (responseMessage) return responseMessage;
  return error instanceof Error ? error.message : undefined;
}

export function ReportLifecycleBar({
  reportId,
  reportType,
  status,
  approvalStatus,
  onChanged,
}: ReportLifecycleBarProps) {
  const { t } = useTranslation();
  const [rejectOpen, setRejectOpen] = useState(false);
  const [reason, setReason] = useState('');

  const mutation = useMutation({
    mutationFn: (action: LifecycleAction) =>
      ACTION_METHOD[action]({
        report_type: reportType,
        report_id: reportId,
        ...(action === 'reject' ? { reason } : {}),
      }),
    onSuccess: () => {
      setRejectOpen(false);
      setReason('');
      onChanged();
    },
  });

  const actions = allowedActions(status);
  const statusKey = (KNOWN_STATUS as readonly string[]).includes(status) ? status : 'unknown';
  const errorMessage = mutation.isError ? readErrorMessage(mutation.error) : undefined;

  return (
    <Box sx={{ mb: 2 }}>
      <Box sx={{ display: 'flex', alignItems: 'center', gap: 1, flexWrap: 'wrap' }}>
        <Typography
          variant='body2'
          color='text.secondary'
        >
          {t('finance.statutory.lifecycle.title')}
        </Typography>
        <Chip
          size='small'
          color={STATUS_COLOR[statusKey] ?? 'default'}
          label={t(`finance.statutory.lifecycle.status.${statusKey}`)}
        />
        {approvalStatus && approvalStatus !== status && (
          <Typography
            variant='caption'
            color='text.secondary'
          >
            {t('finance.statutory.lifecycle.approvalStatus', { status: approvalStatus })}
          </Typography>
        )}
        <Box sx={{ flex: 1 }} />
        {actions.map((action) => (
          <Button
            key={action}
            size='small'
            variant={action === 'approve' || action === 'lock' ? 'contained' : 'outlined'}
            color={action === 'reject' ? 'error' : action === 'unlock' ? 'warning' : 'primary'}
            disabled={mutation.isPending}
            onClick={() => {
              if (action === 'reject') {
                setRejectOpen(true);
                return;
              }
              mutation.mutate(action);
            }}
          >
            {t(`finance.statutory.lifecycle.${action}`)}
          </Button>
        ))}
      </Box>
      {actions.length > 0 && (
        <Typography
          variant='caption'
          color='text.secondary'
          sx={{ display: 'block', mt: 0.5 }}
        >
          {t('finance.statutory.lifecycle.hint')}
        </Typography>
      )}
      {errorMessage && (
        <Alert
          severity='error'
          sx={{ mt: 1 }}
        >
          {errorMessage}
        </Alert>
      )}

      <Dialog
        open={rejectOpen}
        onClose={() => setRejectOpen(false)}
        maxWidth='sm'
        fullWidth
      >
        <DialogTitle>{t('finance.statutory.lifecycle.rejectDialogTitle')}</DialogTitle>
        <DialogContent>
          <DialogContentText sx={{ mb: 2 }}>
            {t('finance.statutory.lifecycle.rejectDialogDescription')}
          </DialogContentText>
          <TextField
            autoFocus
            fullWidth
            required
            multiline
            minRows={3}
            label={t('finance.statutory.lifecycle.rejectReason')}
            value={reason}
            onChange={(e) => setReason(e.target.value)}
            error={mutation.isError && !reason.trim()}
            helperText={
              !reason.trim() ? t('finance.statutory.lifecycle.rejectReasonRequired') : undefined
            }
          />
        </DialogContent>
        <DialogActions>
          <Button onClick={() => setRejectOpen(false)}>
            {t('finance.statutory.lifecycle.cancel')}
          </Button>
          <Button
            color='error'
            variant='contained'
            disabled={!reason.trim() || mutation.isPending}
            onClick={() => mutation.mutate('reject')}
          >
            {t('finance.statutory.lifecycle.confirmReject')}
          </Button>
        </DialogActions>
      </Dialog>
    </Box>
  );
}

export default ReportLifecycleBar;
