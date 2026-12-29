import { designTokens } from '@topems/tokens';
import { useCallback, useEffect, useState } from 'react';
import { formatMoney } from '@/utils/format';
import {
  Alert,
  Box,
  Button,
  Chip,
  CircularProgress,
  Dialog,
  DialogActions,
  DialogContent,
  DialogTitle,
  Paper,
  Stack,
  Table,
  TableBody,
  TableCell,
  TableContainer,
  TableHead,
  TableRow,
  ToggleButton,
  ToggleButtonGroup,
  Typography,
} from '@mui/material';
import { AlertTriangle, CheckCircle2, ClipboardList, RefreshCw } from 'lucide-react';
import { requisitionSourceApi } from '@/api/scm/requisitionSource';
import type { SourceAudit, SourceRow } from '@/api/scm/requisitionSource';
import { useNotificationStore } from '@/store/notificationStore';
import { useTranslation } from 'react-i18next';

interface RequisitionSourceDialogProps {
  open: boolean;
  onClose: () => void;
}

const WINDOWS = [90, 180, 365];

/**
 * 请购来源体检（T161）
 *
 * 找出没有请购单的已审批订单：无请购但有合同算框架补单，无请购且无合同为高危。
 */
export default function RequisitionSourceDialog({ open, onClose }: RequisitionSourceDialogProps) {
  const { t } = useTranslation('scm');
  const { addNotification } = useNotificationStore();
  const [data, setData] = useState<SourceAudit | null>(null);
  const [loading, setLoading] = useState(false);
  const [days, setDays] = useState(180);
  const [severe, setSevere] = useState(false);

  const load = useCallback(
    async (windowDays: number, severeOnly: boolean) => {
      setLoading(true);
      try {
        const res = await requisitionSourceApi.audit(windowDays, severeOnly);
        setData(res.data ?? null);
      } catch (err) {
        addNotification({
          type: 'error',
          message: t('scm.requisition_source.k15', {
            message: err instanceof Error ? err.message : String(err),
          }),
        });
      } finally {
        setLoading(false);
      }
    },
    [addNotification, t]
  );

  useEffect(() => {
    if (!open) return;
    setSevere(false);
    void load(days, false);
  }, [open]);

  const rows = data?.rows ?? [];

  return (
    <Dialog
      open={open}
      onClose={onClose}
      maxWidth={false}
      fullWidth
      slotProps={{ paper: { sx: { width: '92vw', maxWidth: 1450 } } }}
    >
      <DialogTitle sx={{ display: 'flex', alignItems: 'center', gap: 1 }}>
        <ClipboardList size={20} />
        {t('scm.requisition_source.k0')}
        <Box sx={{ flex: 1 }} />
        <ToggleButtonGroup
          size='small'
          exclusive
          value={days}
          onChange={(_, v: number | null) => {
            if (!v) return;
            setDays(v);
            void load(v, severe);
          }}
          sx={{ mr: 1 }}
        >
          {WINDOWS.map((d) => (
            <ToggleButton
              key={d}
              value={d}
              sx={{ px: 1.5, py: 0.25 }}
            >
              {t('scm.requisition_source.k20', { days: d })}
            </ToggleButton>
          ))}
        </ToggleButtonGroup>
        <Button
          size='small'
          variant='text'
          startIcon={<RefreshCw size={16} />}
          onClick={() => void load(days, severe)}
          disabled={loading}
        >
          {t('scm.requisition_source.k2')}
        </Button>
      </DialogTitle>
      <DialogContent dividers>
        <Stack
          direction='row'
          spacing={2}
          sx={{ mb: 2 }}
        >
          <Paper
            variant='outlined'
            sx={{ px: 2, py: 1.5, flex: 1 }}
          >
            <Typography
              variant='caption'
              color='text.secondary'
            >
              {t('scm.requisition_source.k3')}
            </Typography>
            <Typography variant='h6'>{data?.totalOrders ?? 0}</Typography>
          </Paper>
          <Paper
            variant='outlined'
            sx={{ px: 2, py: 1.5, flex: 1 }}
          >
            <Typography
              variant='caption'
              color='text.secondary'
            >
              {t('scm.requisition_source.k4')}
            </Typography>
            <Typography variant='h6'>{data?.withRequisition ?? 0}</Typography>
          </Paper>
          <Paper
            variant='outlined'
            sx={{ px: 2, py: 1.5, flex: 1 }}
          >
            <Typography
              variant='caption'
              color='text.secondary'
            >
              {t('scm.requisition_source.k5')}
            </Typography>
            <Typography
              variant='h6'
              color={(data?.withoutRequisition ?? 0) > 0 ? 'warning.main' : 'text.primary'}
            >
              {data?.withoutRequisition ?? 0}
            </Typography>
          </Paper>
          <Paper
            variant='outlined'
            sx={{ px: 2, py: 1.5, flex: 1 }}
          >
            <Typography
              variant='caption'
              color='text.secondary'
            >
              {t('scm.requisition_source.k6')}
            </Typography>
            <Typography variant='h6'>{(data?.sourceRate ?? 0).toFixed(0)}%</Typography>
          </Paper>
          <Paper
            variant='outlined'
            sx={{ px: 2, py: 1.5, flex: 1 }}
          >
            <Typography
              variant='caption'
              color='text.secondary'
            >
              {t('scm.requisition_source.k7')}
            </Typography>
            <Typography
              variant='h6'
              color={(data?.severe ?? 0) > 0 ? 'error.main' : 'text.primary'}
            >
              {data?.severe ?? 0} / {formatMoney(data?.severeAmount ?? 0)}
            </Typography>
          </Paper>
          <Paper
            variant='outlined'
            sx={{ px: 2, py: 1.5, flex: 1 }}
          >
            <Typography
              variant='caption'
              color='text.secondary'
            >
              {t('scm.requisition_source.k8')}
            </Typography>
            <Typography variant='h6'>{formatMoney(data?.gapAmount ?? 0)}</Typography>
          </Paper>
        </Stack>

        <Stack
          direction='row'
          spacing={1}
          sx={{ mb: 2, alignItems: 'center' }}
        >
          <Typography
            variant='caption'
            color='text.secondary'
          >
            {t('scm.requisition_source.k9')}
          </Typography>
          <ToggleButtonGroup
            size='small'
            exclusive
            value={severe}
            onChange={(_, v: boolean | null) => {
              const next = v ?? false;
              setSevere(next);
              void load(days, next);
            }}
          >
            <ToggleButton
              value={false}
              sx={{ px: 1.5, py: 0.25 }}
            >
              {t('scm.requisition_source.k10')}
            </ToggleButton>
            <ToggleButton
              value
              sx={{ px: 1.5, py: 0.25 }}
            >
              {t('scm.requisition_source.k11')}
            </ToggleButton>
          </ToggleButtonGroup>
        </Stack>

        {data ? (
          <Alert
            severity={
              data.severe > 0 ? 'error' : data.withoutRequisition > 0 ? 'warning' : 'success'
            }
            icon={
              data.withoutRequisition > 0 ? <AlertTriangle size={18} /> : <CheckCircle2 size={18} />
            }
            sx={{ mb: 2 }}
          >
            {data.hint}
          </Alert>
        ) : null}

        {loading ? (
          <Box sx={{ display: 'flex', justifyContent: 'center', py: 4 }}>
            <CircularProgress size={24} />
          </Box>
        ) : rows.length === 0 ? (
          <Alert
            severity='success'
            icon={<CheckCircle2 size={18} />}
          >
            {t('scm.requisition_source.k16')}
          </Alert>
        ) : (
          <TableContainer>
            <Table
              size='small'
              sx={{ tableLayout: 'fixed', '& td, & th': { verticalAlign: 'middle', px: 1.5 } }}
            >
              <TableHead>
                <TableRow>
                  <TableCell sx={{ width: 180, whiteSpace: 'nowrap' }}>
                    {t('scm.requisition_source.k12')}
                  </TableCell>
                  <TableCell sx={{ width: 160, whiteSpace: 'nowrap' }}>
                    {t('scm.requisition_source.k13')}
                  </TableCell>
                  <TableCell
                    align='right'
                    sx={{ width: 120, whiteSpace: 'nowrap' }}
                  >
                    {t('scm.requisition_source.k14')}
                  </TableCell>
                  <TableCell sx={{ width: 110, whiteSpace: 'nowrap' }}>
                    {t('scm.requisition_source.k17')}
                  </TableCell>
                  <TableCell sx={{ width: 150, whiteSpace: 'nowrap' }}>
                    {t('scm.requisition_source.k18')}
                  </TableCell>
                  <TableCell sx={{ width: 170, whiteSpace: 'nowrap' }}>
                    {t('scm.requisition_source.k19')}
                  </TableCell>
                  <TableCell>{t('scm.requisition_source.k21')}</TableCell>
                </TableRow>
              </TableHead>
              <TableBody>
                {rows.map((row: SourceRow) => (
                  <TableRow
                    key={row.orderId}
                    hover
                  >
                    <TableCell>
                      <Typography
                        variant='body2'
                        sx={{
                          fontFamily: 'monospace',
                          fontSize: designTokens.typography.fontSize.xs,
                          overflow: 'hidden',
                          textOverflow: 'ellipsis',
                          whiteSpace: 'nowrap',
                        }}
                      >
                        {row.orderNo}
                      </Typography>
                      <Typography
                        variant='caption'
                        color='text.secondary'
                      >
                        {row.status}
                      </Typography>
                    </TableCell>
                    <TableCell>
                      <Typography
                        variant='body2'
                        noWrap
                        title={row.supplierName ?? row.supplierId ?? ''}
                      >
                        {row.supplierName ||
                          (row.supplierId ? `…${row.supplierId.slice(-6)}` : '-')}
                      </Typography>
                    </TableCell>
                    <TableCell align='right'>{formatMoney(row.totalAmount)}</TableCell>
                    <TableCell>{row.createdAt || '-'}</TableCell>
                    <TableCell>
                      <Typography
                        variant='caption'
                        sx={{ fontFamily: 'monospace' }}
                      >
                        {row.contractNo || '-'}
                      </Typography>
                    </TableCell>
                    <TableCell>
                      <Chip
                        size='small'
                        color={row.risk === 'high' ? 'error' : 'warning'}
                        label={
                          row.risk === 'high'
                            ? t('scm.requisition_source.gap.no_requisition_no_contract')
                            : t('scm.requisition_source.gap.no_requisition')
                        }
                      />
                    </TableCell>
                    <TableCell>
                      <Typography
                        variant='caption'
                        color='text.secondary'
                        title={row.hint}
                        sx={{
                          display: '-webkit-box',
                          WebkitLineClamp: 2,
                          WebkitBoxOrient: 'vertical',
                          overflow: 'hidden',
                          lineHeight: 1.4,
                        }}
                      >
                        {row.hint}
                      </Typography>
                    </TableCell>
                  </TableRow>
                ))}
              </TableBody>
            </Table>
          </TableContainer>
        )}
      </DialogContent>
      <DialogActions>
        <Button onClick={onClose}>{t('scm.requisition_source.k1')}</Button>
      </DialogActions>
    </Dialog>
  );
}
