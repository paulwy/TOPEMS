import { useCallback, useEffect, useState } from 'react';
import {
  Alert,
  Box,
  Chip,
  CircularProgress,
  Dialog,
  DialogActions,
  DialogContent,
  DialogTitle,
  LinearProgress,
  Paper,
  Stack,
  Table,
  TableBody,
  TableCell,
  TableContainer,
  TableHead,
  TableRow,
  Tooltip,
  Typography,
  Button,
} from '@mui/material';
import { RefreshCw, Users } from 'lucide-react';
import { poHealthOwnerClosureApi } from '@/api/scm/poHealthOwnerClosure';
import type { OwnerBoard, OwnerRow } from '@/api/scm/poHealthOwnerClosure';
import { formatNumber } from '@/utils/format';
import { useNotificationStore } from '@/store/notificationStore';
import { useTranslation } from 'react-i18next';
import { ownerLabel, isUnassignedOwner } from '@/components/scm/poHealthOwner';

interface PoHealthOwnerClosureDialogProps {
  open: boolean;
  onClose: () => void;
}

/**
 * 闭环率按责任人聚合（T175）
 *
 * 整改跟踪里「闭环率 0%」只是全公司一个数，看不出该催谁。
 * 这里按责任人横切：应闭环几张、已闭环几张、逾期几张、平均几天关掉一张；
 * 没指派责任人的单单独一桶，避免有人靠「不填责任人」躲掉指标。
 */
export default function PoHealthOwnerClosureDialog({
  open,
  onClose,
}: PoHealthOwnerClosureDialogProps) {
  const { t } = useTranslation('scm');
  const { addNotification } = useNotificationStore();
  const [data, setData] = useState<OwnerBoard | null>(null);
  const [loading, setLoading] = useState(false);

  const fetchData = useCallback(async () => {
    setLoading(true);
    try {
      const res = await poHealthOwnerClosureApi.board();
      setData(res.data);
    } catch (e) {
      addNotification({
        type: 'error',
        message: t('scm.po_health_owner.k20', {
          message: e instanceof Error ? e.message : String(e),
        }),
      });
    } finally {
      setLoading(false);
    }
  }, [addNotification, t]);

  useEffect(() => {
    if (open) void fetchData();
  }, [open, fetchData]);

  const rows: OwnerRow[] = data?.rows ?? [];
  const cards = [
    { label: t('scm.po_health_owner.k4'), value: data?.owners ?? 0 },
    { label: t('scm.po_health_owner.k5'), value: data?.total ?? 0 },
    { label: t('scm.po_health_owner.k6'), value: data?.closed ?? 0 },
    { label: t('scm.po_health_owner.k7'), value: data?.overdue ?? 0 },
    { label: t('scm.po_health_owner.k8'), value: data?.unassigned ?? 0 },
  ];

  return (
    <Dialog
      open={open}
      onClose={onClose}
      maxWidth={false}
      fullWidth
      sx={{ '& .MuiDialog-paper': { width: 'min(1040px, 94vw)' } }}
    >
      <DialogTitle sx={{ display: 'flex', alignItems: 'center', gap: 1 }}>
        <Users size={18} />
        {t('scm.po_health_owner.k9')}
        <Box sx={{ flex: 1 }} />
        <Button
          size='small'
          startIcon={<RefreshCw size={14} />}
          onClick={() => void fetchData()}
          disabled={loading}
        >
          {t('scm.po_health_owner.k10')}
        </Button>
      </DialogTitle>
      <DialogContent dividers>
        {loading && !data ? (
          <Box sx={{ py: 8, textAlign: 'center' }}>
            <CircularProgress size={28} />
          </Box>
        ) : (
          <>
            <Stack
              direction='row'
              spacing={1.5}
              sx={{ mb: 2, flexWrap: 'wrap' }}
              useFlexGap
            >
              {cards.map((c) => (
                <Paper
                  key={c.label}
                  variant='outlined'
                  sx={{ px: 2, py: 1, minWidth: 110 }}
                >
                  <Typography
                    variant='caption'
                    color='text.secondary'
                  >
                    {c.label}
                  </Typography>
                  <Typography variant='h6'>{formatNumber(c.value, 0)}</Typography>
                </Paper>
              ))}
            </Stack>

            {data?.hint && (
              <Alert
                severity={data.overdue > 0 ? 'warning' : 'success'}
                sx={{ mb: 2 }}
              >
                {data.hint}
              </Alert>
            )}

            {rows.length === 0 ? (
              <Box sx={{ py: 6, textAlign: 'center', color: 'text.secondary' }}>
                {t('scm.po_health_owner.k19')}
              </Box>
            ) : (
              <TableContainer
                component={Paper}
                variant='outlined'
              >
                <Table size='small'>
                  <TableHead>
                    <TableRow>
                      <TableCell sx={{ width: 120, whiteSpace: 'nowrap' }}>
                        {t('scm.po_health_owner.k11')}
                      </TableCell>
                      <TableCell sx={{ whiteSpace: 'nowrap' }}>
                        {t('scm.po_health_owner.k5')}
                      </TableCell>
                      <TableCell sx={{ whiteSpace: 'nowrap' }}>
                        {t('scm.po_health_owner.k6')}
                      </TableCell>
                      <TableCell sx={{ width: 150, whiteSpace: 'nowrap' }}>
                        {t('scm.po_health_owner.k12')}
                      </TableCell>
                      <TableCell sx={{ whiteSpace: 'nowrap' }}>
                        {t('scm.po_health_owner.k13')}
                      </TableCell>
                      <TableCell sx={{ whiteSpace: 'nowrap' }}>
                        {t('scm.po_health_owner.k14')}
                      </TableCell>
                      <TableCell sx={{ whiteSpace: 'nowrap' }}>
                        {t('scm.po_health_owner.k7')}
                      </TableCell>
                      <TableCell sx={{ whiteSpace: 'nowrap' }}>
                        {t('scm.po_health_owner.k15')}
                      </TableCell>
                      <TableCell sx={{ whiteSpace: 'nowrap' }}>
                        {t('scm.po_health_owner.k16')}
                      </TableCell>
                      <TableCell>{t('scm.po_health_owner.k17')}</TableCell>
                    </TableRow>
                  </TableHead>
                  <TableBody>
                    {rows.map((r) => {
                      // 后端分组键为码值 unassigned；中英文旧值仅过渡期兼容
                      const unassigned = isUnassignedOwner(r.ownerKey);
                      return (
                        <TableRow
                          key={r.ownerKey}
                          hover
                        >
                          <TableCell sx={{ whiteSpace: 'nowrap' }}>
                            {unassigned ? (
                              <Chip
                                size='small'
                                color='warning'
                                variant='outlined'
                                label={ownerLabel(
                                  r.owner,
                                  t('scm.po_health_owner.unassigned_label')
                                )}
                              />
                            ) : (
                              ownerLabel(r.owner, t('scm.po_health_owner.unassigned_label'))
                            )}
                          </TableCell>
                          <TableCell>{formatNumber(r.total, 0)}</TableCell>
                          <TableCell>{formatNumber(r.closed, 0)}</TableCell>
                          <TableCell>
                            <Stack
                              direction='row'
                              spacing={1}
                              sx={{ alignItems: 'center' }}
                            >
                              <LinearProgress
                                variant='determinate'
                                value={Math.min(100, r.closureRate)}
                                color={unassigned ? 'warning' : 'primary'}
                                sx={{ flex: 1, height: 6, borderRadius: 'var(--radius-lg, 12px)' }}
                              />
                              <Typography
                                variant='caption'
                                sx={{ whiteSpace: 'nowrap' }}
                              >
                                {`${r.closureRate.toFixed(1)}%`}
                              </Typography>
                            </Stack>
                          </TableCell>
                          <TableCell>{formatNumber(r.open, 0)}</TableCell>
                          <TableCell>{formatNumber(r.notified, 0)}</TableCell>
                          <TableCell>
                            {r.overdue > 0 ? (
                              <Chip
                                size='small'
                                color='error'
                                variant='outlined'
                                label={formatNumber(r.overdue, 0)}
                              />
                            ) : (
                              formatNumber(r.overdue, 0)
                            )}
                          </TableCell>
                          <TableCell>
                            {r.highUnclosed > 0 ? (
                              <Chip
                                size='small'
                                color='warning'
                                variant='outlined'
                                label={formatNumber(r.highUnclosed, 0)}
                              />
                            ) : (
                              formatNumber(r.highUnclosed, 0)
                            )}
                          </TableCell>
                          <TableCell sx={{ whiteSpace: 'nowrap' }}>
                            {r.avgCloseDays == null
                              ? '-'
                              : t('scm.po_health_owner.k18', { days: r.avgCloseDays.toFixed(1) })}
                          </TableCell>
                          <TableCell>
                            <Tooltip title={`${r.poNos.join('、')}`}>
                              <Chip
                                size='small'
                                variant='outlined'
                                label={t('scm.po_health_owner.k21', { count: r.poNos.length })}
                              />
                            </Tooltip>
                          </TableCell>
                        </TableRow>
                      );
                    })}
                  </TableBody>
                </Table>
              </TableContainer>
            )}
          </>
        )}
      </DialogContent>
      <DialogActions>
        <Typography
          variant='caption'
          color='text.secondary'
          sx={{ flex: 1, pl: 1 }}
        >
          {t('scm.po_health_owner.k22')}
        </Typography>
        <Button onClick={onClose}>{t('scm.po_health_owner.k23')}</Button>
      </DialogActions>
    </Dialog>
  );
}
