import { designTokens } from '@topems/tokens';
import { useEffect, useState } from 'react';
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
  Divider,
  Paper,
  Stack,
  Table,
  TableBody,
  TableCell,
  TableHead,
  TableRow,
  TableContainer,
  Tooltip,
  Typography,
} from '@mui/material';
import { CheckCircle, RefreshCw, ShieldAlert, XCircle } from 'lucide-react';
import { mrpCoverageApi } from '@/api/scm/mrpCoverage';
import type { CoverageOverview, CoverageRow } from '@/api/scm/mrpCoverage';
import { useNotificationStore } from '@/store/notificationStore';
import { useTranslation } from 'react-i18next';

interface MrpCoverageDialogProps {
  open: boolean;
  onClose: () => void;
  onChanged?: () => void;
}

const num = (v?: number | null) =>
  v === null || v === undefined ? '-' : v.toLocaleString('zh-CN', { maximumFractionDigits: 3 });

/**
 * MRP 建议「重复下单」体检（T85）
 *
 * 按物料聚合未完成建议，用「在办采购订单量」按建议生成时间顺序消耗，
 * 逐条给出覆盖结论：全部覆盖（可核销）、部分覆盖（缺口还要买）、需采购。
 * 部分覆盖不允许核销 —— 核销了就少买。
 */
export default function MrpCoverageDialog({ open, onClose, onChanged }: MrpCoverageDialogProps) {
  const { t } = useTranslation('scm');
  const { addNotification } = useNotificationStore();
  const [data, setData] = useState<CoverageOverview | null>(null);
  const [loading, setLoading] = useState(false);
  const [refreshing, setRefreshing] = useState(false);
  const [busyId, setBusyId] = useState<string | null>(null);
  const [lastMessage, setLastMessage] = useState<string | null>(null);

  const load = async () => {
    setLoading(true);
    try {
      const res = await mrpCoverageApi.overview();
      setData(res.data ?? null);
    } catch (err) {
      addNotification({
        type: 'error',
        message: t('scm.mrp_coverage.k2', {
          message: err instanceof Error ? err.message : String(err),
        }),
      });
    } finally {
      setLoading(false);
    }
  };

  useEffect(() => {
    if (open) {
      setLastMessage(null);
      void load();
    }
  }, [open]);

  const runRefresh = async () => {
    setRefreshing(true);
    try {
      const res = await mrpCoverageApi.refresh();
      setData(res.data ?? null);
      setLastMessage(t('scm.mrp_coverage.k12'));
      addNotification({ type: 'success', message: t('scm.mrp_coverage.k13') });
      onChanged?.();
    } catch (err) {
      addNotification({
        type: 'error',
        message: t('scm.mrp_coverage.k14', {
          message: err instanceof Error ? err.message : String(err),
        }),
      });
    } finally {
      setRefreshing(false);
    }
  };

  const runWriteOff = async (row: CoverageRow) => {
    setBusyId(row.id);
    try {
      const res = await mrpCoverageApi.writeOff(row.id);
      setLastMessage(
        t('scm.mrp_coverage.k15', {
          no: res.data?.suggestionNumber ?? row.suggestionNumber,
          covered: num(res.data?.coveredQuantity ?? row.coveredQuantity),
        })
      );
      addNotification({ type: 'success', message: t('scm.mrp_coverage.k16') });
      await load();
      onChanged?.();
    } catch (err) {
      addNotification({
        type: 'error',
        message: t('scm.mrp_coverage.k17', {
          message: err instanceof Error ? err.message : String(err),
        }),
      });
    } finally {
      setBusyId(null);
    }
  };

  const stateChip = (state: string) => {
    switch (state) {
      case 'covered':
        return (
          <Chip
            size='small'
            color='success'
            icon={<CheckCircle size={14} />}
            label={t('scm.mrp_coverage.k5')}
          />
        );
      case 'partial':
        return (
          <Chip
            size='small'
            color='warning'
            icon={<ShieldAlert size={14} />}
            label={t('scm.mrp_coverage.k6')}
          />
        );
      default:
        return (
          <Chip
            size='small'
            variant='outlined'
            icon={<XCircle size={14} />}
            label={t('scm.mrp_coverage.k7')}
          />
        );
    }
  };

  const summary = data?.summary;
  const items = data?.items ?? [];

  return (
    <Dialog
      open={open}
      onClose={onClose}
      maxWidth='xl'
      fullWidth
    >
      <DialogTitle sx={{ display: 'flex', alignItems: 'center', gap: 1 }}>
        <ShieldAlert size={20} />
        {t('scm.mrp_coverage.k0')}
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
              {t('scm.mrp_coverage.k18')}
            </Typography>
            <Typography variant='h6'>{summary?.openSuggestions ?? 0}</Typography>
          </Paper>
          <Paper
            variant='outlined'
            sx={{ px: 2, py: 1.5, flex: 1 }}
          >
            <Typography
              variant='caption'
              color='text.secondary'
            >
              {t('scm.mrp_coverage.k19')}
            </Typography>
            <Typography
              variant='h6'
              color='success.main'
            >
              {summary?.coveredSuggestions ?? 0}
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
              {t('scm.mrp_coverage.k20')}
            </Typography>
            <Typography
              variant='h6'
              color='warning.main'
            >
              {summary?.partialSuggestions ?? 0}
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
              {t('scm.mrp_coverage.k21')}
            </Typography>
            <Typography variant='h6'>{num(summary?.gapTotal ?? 0)}</Typography>
          </Paper>
        </Stack>

        {lastMessage ? (
          <Alert
            severity='success'
            icon={<CheckCircle size={18} />}
            sx={{ mb: 2 }}
          >
            {lastMessage}
          </Alert>
        ) : null}

        {!loading && items.length === 0 ? (
          <Alert
            severity='success'
            icon={<CheckCircle size={18} />}
          >
            {t('scm.mrp_coverage.k8')}
          </Alert>
        ) : null}

        {loading ? (
          <Box sx={{ display: 'flex', justifyContent: 'center', py: 4 }}>
            <CircularProgress size={24} />
          </Box>
        ) : items.length > 0 ? (
          <TableContainer>
            <Table
              size='small'
              sx={{
                tableLayout: 'fixed',
                '& td, & th': { verticalAlign: 'middle', px: 1.5 },
              }}
            >
              <TableHead>
                <TableRow>
                  <TableCell sx={{ width: 200, whiteSpace: 'nowrap' }}>
                    {t('scm.mrp_coverage.k22')}
                  </TableCell>
                  <TableCell
                    align='right'
                    sx={{ width: 96, whiteSpace: 'nowrap' }}
                  >
                    {t('scm.mrp_coverage.k23')}
                  </TableCell>
                  <TableCell
                    align='right'
                    sx={{ width: 120, whiteSpace: 'nowrap' }}
                  >
                    {t('scm.mrp_coverage.k24')}
                  </TableCell>
                  <TableCell
                    align='right'
                    sx={{ width: 96, whiteSpace: 'nowrap' }}
                  >
                    {t('scm.mrp_coverage.k25')}
                  </TableCell>
                  <TableCell
                    align='right'
                    sx={{ width: 96, whiteSpace: 'nowrap' }}
                  >
                    {t('scm.mrp_coverage.k26')}
                  </TableCell>
                  <TableCell sx={{ width: 120, whiteSpace: 'nowrap' }}>
                    {t('scm.mrp_coverage.k27')}
                  </TableCell>
                  <TableCell
                    align='right'
                    sx={{ width: 96, whiteSpace: 'nowrap' }}
                  >
                    {t('scm.mrp_coverage.k28')}
                  </TableCell>
                </TableRow>
              </TableHead>
              <TableBody>
                {items.map((row) => (
                  <TableRow
                    key={row.id}
                    hover
                  >
                    <TableCell>
                      <Typography
                        variant='body2'
                        sx={{
                          fontSize: designTokens.typography.fontSize.xs,
                          whiteSpace: 'nowrap',
                          overflow: 'hidden',
                          textOverflow: 'ellipsis',
                        }}
                      >
                        {row.suggestionNumber}
                      </Typography>
                      <Typography
                        variant='caption'
                        color='text.secondary'
                        sx={{
                          display: 'block',
                          whiteSpace: 'nowrap',
                          overflow: 'hidden',
                          textOverflow: 'ellipsis',
                        }}
                        title={`${row.materialCode} ${row.materialName}`}
                      >
                        {row.materialCode} · {row.materialName}
                      </Typography>
                    </TableCell>
                    <TableCell
                      align='right'
                      sx={{ whiteSpace: 'nowrap' }}
                    >
                      {num(row.suggestedQuantity)}
                    </TableCell>
                    <TableCell
                      align='right'
                      sx={{ whiteSpace: 'nowrap' }}
                    >
                      <Tooltip
                        title={row.orderRefs.join('、')}
                        placement='top'
                      >
                        <span>{num(row.supplyQuantity)}</span>
                      </Tooltip>
                    </TableCell>
                    <TableCell
                      align='right'
                      sx={{ whiteSpace: 'nowrap' }}
                    >
                      <Typography
                        variant='body2'
                        sx={{
                          fontWeight: 600,
                          color: row.coveredQuantity > 0 ? 'success.main' : 'inherit',
                        }}
                      >
                        {num(row.coveredQuantity)}
                      </Typography>
                    </TableCell>
                    <TableCell
                      align='right'
                      sx={{ whiteSpace: 'nowrap' }}
                    >
                      <Typography
                        variant='body2'
                        sx={{
                          fontWeight: 600,
                          color: row.remainingGap > 0 ? 'warning.main' : 'inherit',
                        }}
                      >
                        {num(row.remainingGap)}
                      </Typography>
                    </TableCell>
                    <TableCell sx={{ whiteSpace: 'nowrap' }}>{stateChip(row.state)}</TableCell>
                    <TableCell
                      align='right'
                      sx={{ whiteSpace: 'nowrap' }}
                    >
                      <Button
                        size='small'
                        variant='outlined'
                        color={row.state === 'covered' ? 'success' : 'inherit'}
                        disabled={row.state !== 'covered' || busyId === row.id || refreshing}
                        onClick={() => void runWriteOff(row)}
                      >
                        {busyId === row.id ? t('scm.mrp_coverage.k30') : t('scm.mrp_coverage.k29')}
                      </Button>
                    </TableCell>
                  </TableRow>
                ))}
              </TableBody>
            </Table>
          </TableContainer>
        ) : null}
      </DialogContent>
      <Divider />
      <DialogActions sx={{ px: 3, py: 2 }}>
        <Typography
          variant='caption'
          color='text.secondary'
          sx={{ mr: 'auto' }}
        >
          {t('scm.mrp_coverage.k31', {
            suggested: num(summary?.suggestedTotal ?? 0),
            covered: num(summary?.coveredTotal ?? 0),
          })}
        </Typography>
        <Button onClick={onClose}>{t('scm.mrp_coverage.k9')}</Button>
        <Button
          variant='contained'
          startIcon={<RefreshCw size={16} />}
          disabled={refreshing || loading}
          onClick={() => void runRefresh()}
        >
          {refreshing ? t('scm.mrp_coverage.k11') : t('scm.mrp_coverage.k10')}
        </Button>
      </DialogActions>
    </Dialog>
  );
}
