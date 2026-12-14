import { useCallback, useEffect, useState } from 'react';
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
  IconButton,
  Paper,
  Stack,
  Table,
  TableBody,
  TableCell,
  TableContainer,
  TableHead,
  TableRow,
  TextField,
  Tooltip,
  Typography,
} from '@mui/material';
import {
  Building2,
  CheckCircle2,
  Clock,
  Download,
  Megaphone,
  RefreshCw,
  FileCheck,
} from 'lucide-react';
import { poHealthEscalationNoticeApi } from '@/api/scm/poHealthEscalationNotice';
import PoHealthEscalationSupplierDialog from './PoHealthEscalationSupplierDialog';
import PoHealthSupplierReceiptDialog from './PoHealthSupplierReceiptDialog';
import type {
  EscalationNoticeBoard,
  EscalationNoticeRow,
} from '@/api/scm/poHealthEscalationNotice';
import { formatNumber } from '@/utils/format';
import { useNotificationStore } from '@/store/notificationStore';
import { useTranslation } from 'react-i18next';
import { ownerLabel } from '@/components/scm/poHealthOwner';

interface PoHealthEscalationNoticeDialogProps {
  open: boolean;
  onClose: () => void;
  /** 当前看板上的红色预警单号，用于「一键升级红色预警」 */
  redPoNos?: string[];
}

const statusColor = (status: string): 'success' | 'warning' => {
  return status === 'acked' ? 'success' : 'warning';
};

/**
 * 整改升级台账（T177）
 *
 * T176 已经分出红黄蓝档，但「升级给主管」还只是一行建议文案。
 * 这里把每次升级落成记录：谁在何时把哪张单升级给了谁、主管认没认，
 * 24 小时内同一张单不重复发起，确认动作留痕。
 */
export default function PoHealthEscalationNoticeDialog({
  open,
  onClose,
  redPoNos = [],
}: PoHealthEscalationNoticeDialogProps) {
  const { t } = useTranslation('scm');
  const { addNotification } = useNotificationStore();
  const [data, setData] = useState<EscalationNoticeBoard | null>(null);
  const [loading, setLoading] = useState(false);
  const [raising, setRaising] = useState(false);
  const [exporting, setExporting] = useState(false);
  const [sweeping, setSweeping] = useState(false);
  const [supplierOpen, setSupplierOpen] = useState(false);
  const [receiptOpen, setReceiptOpen] = useState(false);
  const [status, setStatus] = useState<'' | 'sent' | 'acked'>('');
  const [keyword, setKeyword] = useState('');

  const fetchData = useCallback(
    async (q: { status?: string; keyword?: string }) => {
      setLoading(true);
      try {
        const res = await poHealthEscalationNoticeApi.list({
          status: q.status || undefined,
          keyword: q.keyword || undefined,
        });
        setData(res.data);
      } catch (e) {
        addNotification({
          type: 'error',
          message: t('scm.po_health_escalation_notice.k24', {
            message: e instanceof Error ? e.message : String(e),
          }),
        });
      } finally {
        setLoading(false);
      }
    },
    [addNotification, t]
  );

  // 只在打开时初始化，筛选条件显式传参，避免依赖回环把条件清空。
  useEffect(() => {
    if (open) {
      setStatus('');
      setKeyword('');
      void fetchData({});
    }
  }, [open, fetchData]);

  const handleRaise = async (poNos: string[]) => {
    if (poNos.length === 0) return;
    setRaising(true);
    try {
      const res = await poHealthEscalationNoticeApi.raise({
        poNos,
        escalateTo: t('scm.po_health_escalation_notice.k31'),
        channel: 'in_app',
        note: t('scm.po_health_escalation_notice.k38'),
      });
      addNotification({
        type: res.data.created > 0 ? 'success' : 'warning',
        message: res.data.hint,
      });
      await fetchData({ status, keyword });
    } catch (e) {
      addNotification({
        type: 'error',
        message: t('scm.po_health_escalation_notice.k25', {
          message: e instanceof Error ? e.message : String(e),
        }),
      });
    } finally {
      setRaising(false);
    }
  };

  const handleAck = async (row: EscalationNoticeRow) => {
    try {
      const res = await poHealthEscalationNoticeApi.ack(
        row.id,
        t('scm.po_health_escalation_notice.k33')
      );
      addNotification({ type: 'success', message: res.data.hint });
      await fetchData({ status, keyword });
    } catch (e) {
      addNotification({
        type: 'error',
        message: t('scm.po_health_escalation_notice.k25', {
          message: e instanceof Error ? e.message : String(e),
        }),
      });
    }
  };

  const handleSweep = async () => {
    setSweeping(true);
    try {
      const res = await poHealthEscalationNoticeApi.sweep();
      addNotification({
        type: res.data.created > 0 ? 'warning' : 'info',
        message: res.data.hint,
      });
      await fetchData({ status, keyword });
    } catch (e) {
      addNotification({
        type: 'error',
        message: t('scm.po_health_escalation_notice.k25', {
          message: e instanceof Error ? e.message : String(e),
        }),
      });
    } finally {
      setSweeping(false);
    }
  };

  const handleExport = async () => {
    setExporting(true);
    try {
      const blob = await poHealthEscalationNoticeApi.exportCsv({
        status: status || undefined,
        keyword: keyword || undefined,
      });
      const url = URL.createObjectURL(blob);
      const a = document.createElement('a');
      a.href = url;
      const now = new Date();
      const stamp = `${now.getFullYear()}${String(now.getMonth() + 1).padStart(2, '0')}${String(
        now.getDate()
      ).padStart(2, '0')}`;
      a.download = `${t('scm.po_health_escalation_notice.k26')}_${stamp}.csv`;
      a.click();
      URL.revokeObjectURL(url);
    } catch (e) {
      addNotification({
        type: 'error',
        message: t('scm.po_health_escalation_notice.k27', {
          message: e instanceof Error ? e.message : String(e),
        }),
      });
    } finally {
      setExporting(false);
    }
  };

  const rows = data?.rows ?? [];
  const cards = [
    {
      label: t('scm.po_health_escalation_notice.k4'),
      value: data?.total ?? 0,
      color: 'text.primary',
    },
    {
      label: t('scm.po_health_escalation_notice.k5'),
      value: data?.pending ?? 0,
      color: 'warning.main',
    },
    {
      label: t('scm.po_health_escalation_notice.k6'),
      value: data?.acked ?? 0,
      color: 'success.main',
    },
    { label: t('scm.po_health_escalation_notice.k7'), value: data?.today ?? 0, color: 'info.main' },
    {
      label: t('scm.po_health_escalation_notice.k42'),
      value: rows.filter((r) => r.auto).length,
      color: 'primary.main',
    },
  ];

  return (
    <Dialog
      open={open}
      onClose={onClose}
      maxWidth={false}
      fullWidth
      sx={{ '& .MuiDialog-paper': { width: 'min(1240px, 96vw)' } }}
    >
      <DialogTitle sx={{ display: 'flex', alignItems: 'center', gap: 1 }}>
        <Megaphone size={18} />
        {t('scm.po_health_escalation_notice.k8')}
        <Box sx={{ flex: 1 }} />
        <Button
          size='small'
          startIcon={<Clock size={14} />}
          onClick={() => void handleSweep()}
          disabled={sweeping || loading}
        >
          {t('scm.po_health_escalation_notice.k39')}
        </Button>
        <Button
          size='small'
          startIcon={<Download size={14} />}
          onClick={() => void handleExport()}
          disabled={exporting}
        >
          {t('scm.po_health_escalation_notice.k9')}
        </Button>
        <IconButton
          size='small'
          onClick={() => void fetchData({ status, keyword })}
          disabled={loading}
          aria-label={t('scm.po_health_common.refresh')}
        >
          <RefreshCw size={14} />
        </IconButton>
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
                  <Typography
                    variant='h6'
                    sx={{ color: c.color }}
                  >
                    {formatNumber(c.value, 0)}
                  </Typography>
                </Paper>
              ))}
            </Stack>

            {data?.hint && (
              <Alert
                severity={data.pending > 0 ? 'warning' : data.total > 0 ? 'success' : 'info'}
                sx={{ mb: 2 }}
                action={
                  redPoNos.length > 0 ? (
                    <Button
                      color='inherit'
                      size='small'
                      disabled={raising}
                      onClick={() => void handleRaise(redPoNos)}
                    >
                      {t('scm.po_health_escalation_notice.k28', { count: redPoNos.length })}
                    </Button>
                  ) : undefined
                }
              >
                {data.hint}
              </Alert>
            )}

            <Stack
              direction='row'
              spacing={1}
              sx={{ mb: 2, flexWrap: 'wrap', alignItems: 'center' }}
              useFlexGap
            >
              {[
                { key: '' as const, label: t('scm.po_health_escalation_notice.k10') },
                { key: 'sent' as const, label: t('scm.po_health_escalation_notice.k11') },
                { key: 'acked' as const, label: t('scm.po_health_escalation_notice.k12') },
              ].map((f) => (
                <Chip
                  key={f.key}
                  label={f.label}
                  size='small'
                  color={status === f.key ? 'primary' : 'default'}
                  variant={status === f.key ? 'filled' : 'outlined'}
                  onClick={() => {
                    setStatus(f.key);
                    void fetchData({ status: f.key, keyword });
                  }}
                />
              ))}
              <Box sx={{ flex: 1 }} />
              <TextField
                size='small'
                placeholder={t('scm.po_health_escalation_notice.k13')}
                value={keyword}
                onChange={(e) => setKeyword(e.target.value)}
                onKeyDown={(e) => {
                  if (e.key === 'Enter') void fetchData({ status, keyword });
                }}
                sx={{ width: 220 }}
              />
              <Button
                size='small'
                onClick={() => void fetchData({ status, keyword })}
              >
                {t('scm.po_health_escalation_notice.k14')}
              </Button>
            </Stack>

            {rows.length === 0 ? (
              <Box sx={{ py: 6, textAlign: 'center', color: 'text.secondary' }}>
                {t('scm.po_health_escalation_notice.k23')}
              </Box>
            ) : (
              <TableContainer
                component={Paper}
                variant='outlined'
              >
                <Table size='small'>
                  <TableHead>
                    <TableRow>
                      <TableCell sx={{ whiteSpace: 'nowrap' }}>
                        {t('scm.po_health_escalation_notice.k15')}
                      </TableCell>
                      <TableCell sx={{ whiteSpace: 'nowrap' }}>
                        {t('scm.po_health_escalation_notice.k16')}
                      </TableCell>
                      <TableCell sx={{ whiteSpace: 'nowrap' }}>
                        {t('scm.po_health_escalation_notice.k17')}
                      </TableCell>
                      <TableCell sx={{ whiteSpace: 'nowrap' }}>
                        {t('scm.po_health_escalation_notice.k18')}
                      </TableCell>
                      <TableCell sx={{ whiteSpace: 'nowrap' }}>
                        {t('scm.po_health_escalation_notice.k19')}
                      </TableCell>
                      <TableCell sx={{ whiteSpace: 'nowrap' }}>
                        {t('scm.po_health_escalation_notice.k20')}
                      </TableCell>
                      <TableCell sx={{ whiteSpace: 'nowrap' }}>
                        {t('scm.po_health_escalation_notice.k21')}
                      </TableCell>
                      <TableCell sx={{ whiteSpace: 'nowrap' }}>
                        {t('scm.po_health_escalation_notice.k22')}
                      </TableCell>
                      <TableCell>{t('scm.po_health_escalation_notice.k29')}</TableCell>
                      <TableCell>{t('scm.po_health_escalation_notice.k30')}</TableCell>
                    </TableRow>
                  </TableHead>
                  <TableBody>
                    {rows.map((r) => (
                      <TableRow
                        key={r.id}
                        hover
                      >
                        <TableCell sx={{ whiteSpace: 'nowrap' }}>
                          {r.poNo}
                          {r.auto && (
                            <Tooltip title={t('scm.po_health_escalation_notice.k41')}>
                              <Chip
                                size='small'
                                variant='outlined'
                                color='info'
                                label={t('scm.po_health_escalation_notice.k40')}
                                sx={{ ml: 0.75, height: 18 }}
                              />
                            </Tooltip>
                          )}
                        </TableCell>
                        <TableCell sx={{ whiteSpace: 'nowrap' }}>
                          {ownerLabel(r.ownerName, t('scm.po_health_owner.unassigned_label'))}
                        </TableCell>
                        <TableCell sx={{ whiteSpace: 'nowrap' }}>
                          <Chip
                            size='small'
                            variant='outlined'
                            label={r.tierLabel}
                            color={
                              r.tier === 'red' ? 'error' : r.tier === 'yellow' ? 'warning' : 'info'
                            }
                          />
                        </TableCell>
                        <TableCell sx={{ whiteSpace: 'nowrap' }}>
                          {r.daysPast == null
                            ? '-'
                            : t('scm.po_health_escalation_notice.k34', { days: r.daysPast })}
                        </TableCell>
                        <TableCell sx={{ whiteSpace: 'nowrap' }}>{r.escalateTo}</TableCell>
                        <TableCell sx={{ whiteSpace: 'nowrap' }}>{r.channelLabel}</TableCell>
                        <TableCell sx={{ whiteSpace: 'nowrap' }}>{r.createdAt ?? '-'}</TableCell>
                        <TableCell sx={{ whiteSpace: 'nowrap' }}>
                          <Chip
                            size='small'
                            variant='outlined'
                            color={statusColor(r.status)}
                            label={r.statusLabel}
                          />
                        </TableCell>
                        <TableCell>
                          <Tooltip title={r.note ?? ''}>
                            <Typography
                              variant='caption'
                              sx={{
                                display: 'block',
                                overflow: 'hidden',
                                textOverflow: 'ellipsis',
                                whiteSpace: 'nowrap',
                                maxWidth: 180,
                              }}
                            >
                              {r.note ?? '-'}
                            </Typography>
                          </Tooltip>
                        </TableCell>
                        <TableCell sx={{ whiteSpace: 'nowrap' }}>
                          {r.status === 'sent' ? (
                            <Button
                              size='small'
                              startIcon={<CheckCircle2 size={14} />}
                              onClick={() => void handleAck(r)}
                            >
                              {t('scm.po_health_escalation_notice.k35')}
                            </Button>
                          ) : (
                            <Tooltip title={r.ackedNote ?? ''}>
                              <Typography
                                variant='caption'
                                color='text.secondary'
                              >
                                {r.ackedAt ?? '-'}
                              </Typography>
                            </Tooltip>
                          )}
                        </TableCell>
                      </TableRow>
                    ))}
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
          {t('scm.po_health_escalation_notice.k36')}
        </Typography>
        <Button
          size='small'
          startIcon={<Building2 size={14} />}
          onClick={() => setSupplierOpen(true)}
        >
          {t('scm.po_health_escalation_notice.k44')}
        </Button>
        <Button
          size='small'
          startIcon={<FileCheck size={14} />}
          onClick={() => setReceiptOpen(true)}
        >
          {t('scm.po_health_supplier_receipt.k0')}
        </Button>
        <Button onClick={onClose}>{t('scm.po_health_escalation_notice.k37')}</Button>
        <PoHealthEscalationSupplierDialog
          open={supplierOpen}
          onClose={() => setSupplierOpen(false)}
        />
        <PoHealthSupplierReceiptDialog
          open={receiptOpen}
          onClose={() => setReceiptOpen(false)}
        />
      </DialogActions>
    </Dialog>
  );
}
