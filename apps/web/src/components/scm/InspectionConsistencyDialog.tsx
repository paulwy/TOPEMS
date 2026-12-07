import React, { useCallback, useEffect, useState } from 'react';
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
  Stack,
  Table,
  TableBody,
  TableCell,
  TableContainer,
  TableHead,
  TableRow,
  Typography,
} from '@mui/material';
import { ShieldAlert, Wrench } from 'lucide-react';
import { incomingInspectionApi } from '@/api/scm/incomingInspection';
import type {
  InspectionConsistencyItem,
  InspectionConsistencyOverview,
} from '@/api/scm/incomingInspection';
import { useNotificationStore } from '@/store';
import { useTranslation } from 'react-i18next';

interface InspectionConsistencyDialogProps {
  open: boolean;
  onClose: () => void;
  onChanged: () => void;
}

const qty = (v: number): string => v.toLocaleString('zh-CN', { maximumFractionDigits: 3 });

/**
 * 检验单一致性体检（T75）。
 *
 * 只做两件事：把"数量 / 状态 / 处置 / 入库单"互相矛盾的单据列出来；
 * 能安全自愈的（数量溢出、状态与数量不符）一键重算，涉及库存的只提示不擅动。
 */
const InspectionConsistencyDialog: React.FC<InspectionConsistencyDialogProps> = ({
  open,
  onClose,
  onChanged,
}) => {
  const { t } = useTranslation();
  const addNotification = useNotificationStore((state) => state.addNotification);
  const [loading, setLoading] = useState(false);
  const [data, setData] = useState<InspectionConsistencyOverview | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [busyId, setBusyId] = useState<string | null>(null);

  const load = useCallback(async () => {
    setLoading(true);
    setError(null);
    try {
      const response = await incomingInspectionApi.consistency();
      if (response.success && response.data) {
        setData(response.data);
      } else {
        setError(response.message || t('scm.inspection_consistency.k1'));
      }
    } catch {
      setError(t('scm.inspection_consistency.k2'));
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => {
    if (open) {
      setData(null);
      void load();
    }
  }, [open, load]);

  const handleFix = async (item: InspectionConsistencyItem) => {
    setBusyId(item.id);
    try {
      const response = await incomingInspectionApi.consistencyFix(item.id);
      if (response.success) {
        const detail = response.data;
        addNotification({
          type: 'success',
          message: detail
            ? t('scm.inspection_consistency.k3', {
                no: item.inspectionNumber,
                before: qty(detail.beforeFailed),
                after: qty(detail.afterFailed),
                bstatus: detail.beforeStatus,
                astatus: detail.afterStatus,
              })
            : t('scm.inspection_consistency.k4', { no: item.inspectionNumber }),
        });
        await load();
        onChanged();
      } else {
        addNotification({
          type: 'error',
          message: response.message || t('scm.inspection_consistency.k5'),
        });
      }
    } catch {
      addNotification({ type: 'error', message: t('scm.inspection_consistency.k6') });
    } finally {
      setBusyId(null);
    }
  };

  const summary = data?.summary;
  const items = data?.items ?? [];

  return (
    <Dialog
      open={open}
      onClose={onClose}
      maxWidth={false}
      fullWidth
      sx={{ '& .MuiDialog-paper': { width: '92vw', maxWidth: 1120 } }}
    >
      <DialogTitle>
        {t('scm.inspection_consistency.k7')}
        {summary && summary.issueCount === 0 ? t('scm.inspection_consistency.k8') : ''}
      </DialogTitle>
      <DialogContent dividers>
        {loading && (
          <Box sx={{ display: 'flex', justifyContent: 'center', py: 6 }}>
            <CircularProgress size={28} />
          </Box>
        )}
        {error && <Alert severity='error'>{error}</Alert>}
        {!loading && !error && summary && (
          <Stack spacing={2}>
            <Alert
              severity={summary.issueCount === 0 ? 'success' : 'warning'}
              icon={<ShieldAlert size={20} />}
            >
              {summary.issueCount === 0
                ? t('scm.inspection_consistency.k9', { total: summary.totalInspections })
                : t('scm.inspection_consistency.k10', {
                    total: summary.totalInspections,
                    issues: summary.issueInspections,
                    count: summary.issueCount,
                    high: summary.highSeverity,
                    fixable: summary.fixable,
                  })}
            </Alert>

            {items.length > 0 && (
              <TableContainer>
                <Table
                  size='small'
                  sx={{ minWidth: 860 }}
                >
                  <TableHead>
                    <TableRow>
                      <TableCell>{t('scm.inspection_consistency.k11')}</TableCell>
                      <TableCell>{t('scm.inspection_consistency.k12')}</TableCell>
                      <TableCell align='right'>{t('scm.inspection_consistency.k13')}</TableCell>
                      <TableCell>{t('scm.inspection_consistency.k14')}</TableCell>
                      <TableCell>{t('scm.inspection_consistency.k15')}</TableCell>
                      <TableCell align='right'>{t('scm.inspection_consistency.k16')}</TableCell>
                    </TableRow>
                  </TableHead>
                  <TableBody>
                    {items.map((item) => (
                      <TableRow key={`${item.id}-${item.issueCode}`}>
                        <TableCell sx={{ whiteSpace: 'nowrap' }}>
                          <Typography variant='body2'>{item.inspectionNumber}</Typography>
                          <Typography
                            variant='caption'
                            color='text.secondary'
                          >
                            {item.status}
                          </Typography>
                        </TableCell>
                        <TableCell sx={{ whiteSpace: 'nowrap' }}>
                          <Typography variant='body2'>{item.materialCode || '-'}</Typography>
                          <Typography
                            variant='caption'
                            color='text.secondary'
                          >
                            {item.materialName || ''}
                          </Typography>
                        </TableCell>
                        <TableCell
                          align='right'
                          sx={{ whiteSpace: 'nowrap' }}
                        >
                          {qty(item.inspectedQuantity)} / {qty(item.passedQuantity)} /{' '}
                          {qty(item.failedQuantity)}
                        </TableCell>
                        <TableCell sx={{ minWidth: 300 }}>
                          <Stack
                            direction='row'
                            spacing={1}
                            sx={{ alignItems: 'center' }}
                          >
                            <Chip
                              size='small'
                              label={
                                item.severity === 'high'
                                  ? t('scm.inspection_consistency.k17')
                                  : t('scm.inspection_consistency.k18')
                              }
                              color={item.severity === 'high' ? 'error' : 'warning'}
                              variant='outlined'
                            />
                            <Typography variant='body2'>{item.issueLabel}</Typography>
                          </Stack>
                          <Typography
                            variant='caption'
                            color='text.secondary'
                          >
                            {item.message}
                          </Typography>
                        </TableCell>
                        <TableCell>
                          <Typography variant='body2'>
                            {item.dispositionType || t('scm.inspection_consistency.k19')}
                          </Typography>
                          <Typography
                            variant='caption'
                            color='text.secondary'
                          >
                            {item.inboundOrderNumber
                              ? `${item.inboundOrderNumber}${
                                  item.inboundQuantity != null
                                    ? `（${qty(item.inboundQuantity)}）`
                                    : ''
                                }`
                              : t('scm.inspection_consistency.k20')}
                          </Typography>
                        </TableCell>
                        <TableCell align='right'>
                          {item.fixable ? (
                            <Button
                              size='small'
                              startIcon={<Wrench size={14} />}
                              disabled={busyId === item.id}
                              onClick={() => void handleFix(item)}
                            >
                              {t('scm.inspection_consistency.k21')}
                            </Button>
                          ) : (
                            <Typography
                              variant='caption'
                              color='text.secondary'
                            >
                              {t('scm.inspection_consistency.k22')}
                            </Typography>
                          )}
                        </TableCell>
                      </TableRow>
                    ))}
                  </TableBody>
                </Table>
              </TableContainer>
            )}
          </Stack>
        )}
      </DialogContent>
      <DialogActions>
        <Button
          onClick={() => void load()}
          disabled={loading}
        >
          {t('scm.inspection_consistency.k23')}
        </Button>
        <Button
          variant='contained'
          onClick={onClose}
        >
          {t('scm.inspection_consistency.k24')}
        </Button>
      </DialogActions>
    </Dialog>
  );
};

export default InspectionConsistencyDialog;
