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
import { Download, History, RefreshCw } from 'lucide-react';
import { poHealthClosureAuditApi } from '@/api/scm/poHealthClosureAudit';
import type { AuditVerdict, BatchList, BatchRow } from '@/api/scm/poHealthClosureAudit';
import { formatNumber } from '@/utils/format';
import { useNotificationStore } from '@/store/notificationStore';
import { useTranslation } from 'react-i18next';

interface PoHealthClosureBatchDialogProps {
  open: boolean;
  onClose: () => void;
}

/**
 * 复核批次历史（T174）
 *
 * T173 每次复核只把结论写进明细表，批次号是随机 uuid，回车就找不回来。
 * 这里把一批一批的复核列出来：谁在什么时候复核了几张、打回几张、涉及哪些单，
 * 并支持按单号/批次号或结论筛选后导出 CSV，周会留档和追责都有据可查。
 */
export default function PoHealthClosureBatchDialog({
  open,
  onClose,
}: PoHealthClosureBatchDialogProps) {
  const { t } = useTranslation('scm');
  const { addNotification } = useNotificationStore();
  const [data, setData] = useState<BatchList | null>(null);
  const [loading, setLoading] = useState(false);
  const [exporting, setExporting] = useState(false);
  const [keyword, setKeyword] = useState('');
  const [verdict, setVerdict] = useState<AuditVerdict | ''>('');

  const fetchData = useCallback(
    async (kw: string, vd: AuditVerdict | '') => {
      setLoading(true);
      try {
        const res = await poHealthClosureAuditApi.batches({
          keyword: kw,
          verdict: vd || undefined,
        });
        setData(res.data);
      } catch (e) {
        addNotification({
          type: 'error',
          message: t('scm.po_health_audit.k38', {
            message: e instanceof Error ? e.message : String(e),
          }),
        });
      } finally {
        setLoading(false);
      }
    },
    [addNotification, t]
  );

  // 只在打开时初始化：不能把 keyword/verdict 放进依赖，否则筛选一改就会重跑这里把条件清空。
  useEffect(() => {
    if (open) {
      setKeyword('');
      setVerdict('');
      void fetchData('', '');
    }
  }, [open, fetchData]);

  const rows: BatchRow[] = data?.rows ?? [];

  const exportCsv = async () => {
    setExporting(true);
    try {
      const blob = await poHealthClosureAuditApi.exportBatches({
        keyword,
        verdict: verdict || undefined,
      });
      const url = URL.createObjectURL(blob);
      const a = document.createElement('a');
      a.href = url;
      const now = new Date();
      const stamp = `${now.getFullYear()}${String(now.getMonth() + 1).padStart(2, '0')}${String(
        now.getDate()
      ).padStart(2, '0')}`;
      a.download = t('scm.po_health_audit.k44', { stamp });
      a.click();
      URL.revokeObjectURL(url);
    } catch (e) {
      addNotification({
        type: 'error',
        message: t('scm.po_health_audit.k39', {
          message: e instanceof Error ? e.message : String(e),
        }),
      });
    } finally {
      setExporting(false);
    }
  };

  const cards = [
    { label: t('scm.po_health_audit.k32'), value: data?.total ?? 0 },
    { label: t('scm.po_health_audit.k33'), value: data?.audited ?? 0 },
    { label: t('scm.po_health_audit.k1'), value: data?.pass ?? 0 },
    { label: t('scm.po_health_audit.k2'), value: data?.suspect ?? 0 },
    { label: t('scm.po_health_audit.k3'), value: data?.changed ?? 0 },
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
        <History size={18} />
        {t('scm.po_health_audit.k26')}
        <Box sx={{ flex: 1 }} />
        <Button
          size='small'
          startIcon={<RefreshCw size={14} />}
          onClick={() => void fetchData(keyword, verdict)}
          disabled={loading}
        >
          {t('scm.po_health_audit.k5')}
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
                  sx={{ px: 2, py: 1, minWidth: 96 }}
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

            <Stack
              direction='row'
              spacing={1.5}
              sx={{ mb: 2, alignItems: 'center', flexWrap: 'wrap' }}
              useFlexGap
            >
              <TextField
                size='small'
                sx={{ width: 240 }}
                label={t('scm.po_health_audit.k27')}
                value={keyword}
                onChange={(e) => setKeyword(e.target.value)}
                onKeyDown={(e) => {
                  if (e.key === 'Enter') void fetchData(keyword, verdict);
                }}
              />
              <Stack
                direction='row'
                spacing={0.5}
                sx={{ alignItems: 'center' }}
              >
                <Typography
                  variant='caption'
                  color='text.secondary'
                >
                  {t('scm.po_health_audit.k13')}
                </Typography>
                {(
                  [
                    ['', 'k29'],
                    ['pass', 'k1'],
                    ['suspect', 'k2'],
                    ['changed', 'k3'],
                  ] as const
                ).map(([value, key]) => (
                  <Chip
                    key={value}
                    size='small'
                    label={t(`scm.po_health_audit.${key}`)}
                    variant={verdict === value ? 'filled' : 'outlined'}
                    color={verdict === value ? 'primary' : 'default'}
                    onClick={() => {
                      setVerdict(value as AuditVerdict | '');
                      void fetchData(keyword, value as AuditVerdict | '');
                    }}
                  />
                ))}
              </Stack>
              <Button
                variant='outlined'
                size='small'
                onClick={() => void fetchData(keyword, verdict)}
              >
                {t('scm.po_health_audit.k30')}
              </Button>
              <Button
                variant='outlined'
                size='small'
                startIcon={<Download size={14} />}
                onClick={() => void exportCsv()}
                disabled={exporting || rows.length === 0}
              >
                {exporting ? t('scm.po_health_audit.k40') : t('scm.po_health_audit.k31')}
              </Button>
            </Stack>

            {data?.hint && (
              <Alert
                severity={data.suspect > 0 ? 'warning' : 'success'}
                sx={{ mb: 2 }}
              >
                {data.hint}
              </Alert>
            )}

            {rows.length === 0 ? (
              <Box sx={{ py: 6, textAlign: 'center', color: 'text.secondary' }}>
                {t('scm.po_health_audit.k37')}
              </Box>
            ) : (
              <TableContainer
                component={Paper}
                variant='outlined'
              >
                <Table size='small'>
                  <TableHead>
                    <TableRow>
                      <TableCell sx={{ width: 150, whiteSpace: 'nowrap' }}>
                        {t('scm.po_health_audit.k41')}
                      </TableCell>
                      <TableCell sx={{ whiteSpace: 'nowrap' }}>
                        {t('scm.po_health_audit.k35')}
                      </TableCell>
                      <TableCell sx={{ whiteSpace: 'nowrap' }}>
                        {t('scm.po_health_audit.k34')}
                      </TableCell>
                      <TableCell sx={{ whiteSpace: 'nowrap' }}>
                        {t('scm.po_health_audit.k1')}
                      </TableCell>
                      <TableCell sx={{ whiteSpace: 'nowrap' }}>
                        {t('scm.po_health_audit.k2')}
                      </TableCell>
                      <TableCell sx={{ whiteSpace: 'nowrap' }}>
                        {t('scm.po_health_audit.k3')}
                      </TableCell>
                      <TableCell>{t('scm.po_health_audit.k36')}</TableCell>
                    </TableRow>
                  </TableHead>
                  <TableBody>
                    {rows.map((r) => (
                      <TableRow
                        key={r.batchNo}
                        hover
                      >
                        <TableCell sx={{ whiteSpace: 'nowrap', fontFamily: 'monospace' }}>
                          {r.batchNo}
                        </TableCell>
                        <TableCell sx={{ whiteSpace: 'nowrap' }}>{r.auditedAt ?? '-'}</TableCell>
                        <TableCell>{r.operator ?? '-'}</TableCell>
                        <TableCell>
                          {r.pass > 0 ? (
                            <Chip
                              label={formatNumber(r.pass, 0)}
                              size='small'
                              color='success'
                              variant='outlined'
                            />
                          ) : (
                            formatNumber(r.pass, 0)
                          )}
                        </TableCell>
                        <TableCell>
                          {r.suspect > 0 ? (
                            <Chip
                              label={formatNumber(r.suspect, 0)}
                              size='small'
                              color='error'
                              variant='outlined'
                            />
                          ) : (
                            formatNumber(r.suspect, 0)
                          )}
                        </TableCell>
                        <TableCell>
                          {r.changed > 0 ? (
                            <Chip
                              label={formatNumber(r.changed, 0)}
                              size='small'
                              color='warning'
                              variant='outlined'
                            />
                          ) : (
                            formatNumber(r.changed, 0)
                          )}
                        </TableCell>
                        <TableCell>
                          <Tooltip title={r.poNos.join('、')}>
                            <Chip
                              size='small'
                              variant='outlined'
                              label={t('scm.po_health_audit.k43', { count: r.poNos.length })}
                            />
                          </Tooltip>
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
          {t('scm.po_health_audit.k42')}
        </Typography>
        <Button onClick={onClose}>{t('scm.po_health_audit.k23')}</Button>
      </DialogActions>
    </Dialog>
  );
}
