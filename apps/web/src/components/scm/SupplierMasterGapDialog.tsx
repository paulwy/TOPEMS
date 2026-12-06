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
import { AlertTriangle, CheckCircle2, Database, RefreshCw } from 'lucide-react';
import { supplierMasterGapApi } from '@/api/scm/supplierMasterGap';
import type { GapBoard, GapKind } from '@/api/scm/supplierMasterGap';
import { useNotificationStore } from '@/store/notificationStore';
import { useTranslation } from 'react-i18next';

interface SupplierMasterGapDialogProps {
  open: boolean;
  onClose: () => void;
}

const FILTERS: (GapKind | '')[] = ['', 'unregistered', 'deleted'];

/**
 * 供应商主数据缺口体检（T162）
 *
 * 合同/订单引用的供应商在主档里没有或已删除，对账、绩效、冻结都会找不到主档。
 */
export default function SupplierMasterGapDialog({ open, onClose }: SupplierMasterGapDialogProps) {
  const { t } = useTranslation('scm');
  const { addNotification } = useNotificationStore();
  const [data, setData] = useState<GapBoard | null>(null);
  const [loading, setLoading] = useState(false);
  const [kind, setKind] = useState<GapKind | ''>('');

  const load = useCallback(
    async (filter: GapKind | '') => {
      setLoading(true);
      try {
        const res = await supplierMasterGapApi.board(filter || undefined);
        setData(res.data ?? null);
      } catch (err) {
        addNotification({
          type: 'error',
          message: t('scm.supplier_master_gap.k15', {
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
    setKind('');
    void load('');
  }, [open]);

  const rows = data?.rows ?? [];

  return (
    <Dialog
      open={open}
      onClose={onClose}
      maxWidth={false}
      fullWidth
      slotProps={{ paper: { sx: { width: '92vw', maxWidth: 1400 } } }}
    >
      <DialogTitle sx={{ display: 'flex', alignItems: 'center', gap: 1 }}>
        <Database size={20} />
        {t('scm.supplier_master_gap.k0')}
        <Box sx={{ flex: 1 }} />
        <Button
          size='small'
          variant='text'
          startIcon={<RefreshCw size={16} />}
          onClick={() => void load(kind)}
          disabled={loading}
        >
          {t('scm.supplier_master_gap.k2')}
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
              {t('scm.supplier_master_gap.k3')}
            </Typography>
            <Typography variant='h6'>{data?.totalGaps ?? 0}</Typography>
          </Paper>
          <Paper
            variant='outlined'
            sx={{ px: 2, py: 1.5, flex: 1 }}
          >
            <Typography
              variant='caption'
              color='text.secondary'
            >
              {t('scm.supplier_master_gap.k4')}
            </Typography>
            <Typography
              variant='h6'
              color={(data?.unregistered ?? 0) > 0 ? 'warning.main' : 'text.primary'}
            >
              {data?.unregistered ?? 0}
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
              {t('scm.supplier_master_gap.k5')}
            </Typography>
            <Typography
              variant='h6'
              color={(data?.deleted ?? 0) > 0 ? 'error.main' : 'text.primary'}
            >
              {data?.deleted ?? 0}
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
              {t('scm.supplier_master_gap.k6')}
            </Typography>
            <Typography variant='h6'>
              {data?.contractCount ?? 0} / {data?.orderCount ?? 0}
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
              {t('scm.supplier_master_gap.k7')}
            </Typography>
            <Typography variant='h6'>{formatMoney(data?.orderAmount ?? 0)}</Typography>
          </Paper>
          <Paper
            variant='outlined'
            sx={{ px: 2, py: 1.5, flex: 1 }}
          >
            <Typography
              variant='caption'
              color='text.secondary'
            >
              {t('scm.supplier_master_gap.k8')}
            </Typography>
            <Typography variant='h6'>{data?.unassignedOrders ?? 0}</Typography>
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
            {t('scm.supplier_master_gap.k9')}
          </Typography>
          <ToggleButtonGroup
            size='small'
            exclusive
            value={kind}
            onChange={(_, v: GapKind | '' | null) => {
              const next = v ?? '';
              setKind(next);
              void load(next);
            }}
          >
            {FILTERS.map((key) => (
              <ToggleButton
                key={key || 'all'}
                value={key}
                sx={{ px: 1.5, py: 0.25 }}
              >
                {key === ''
                  ? t('scm.supplier_master_gap.k10')
                  : t(`scm.supplier_master_gap.kind.${key}`)}
              </ToggleButton>
            ))}
          </ToggleButtonGroup>
        </Stack>

        {data ? (
          <Alert
            severity={data.totalGaps > 0 ? 'error' : 'success'}
            icon={data.totalGaps > 0 ? <AlertTriangle size={18} /> : <CheckCircle2 size={18} />}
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
            {t('scm.supplier_master_gap.k16')}
          </Alert>
        ) : (
          <TableContainer>
            <Table
              size='small'
              sx={{ tableLayout: 'fixed', '& td, & th': { verticalAlign: 'middle', px: 1.5 } }}
            >
              <TableHead>
                <TableRow>
                  <TableCell sx={{ width: 200, whiteSpace: 'nowrap' }}>
                    {t('scm.supplier_master_gap.k12')}
                  </TableCell>
                  <TableCell sx={{ width: 130, whiteSpace: 'nowrap' }}>
                    {t('scm.supplier_master_gap.k13')}
                  </TableCell>
                  <TableCell
                    align='right'
                    sx={{ width: 90, whiteSpace: 'nowrap' }}
                  >
                    {t('scm.supplier_master_gap.k17')}
                  </TableCell>
                  <TableCell
                    align='right'
                    sx={{ width: 120, whiteSpace: 'nowrap' }}
                  >
                    {t('scm.supplier_master_gap.k18')}
                  </TableCell>
                  <TableCell
                    align='right'
                    sx={{ width: 90, whiteSpace: 'nowrap' }}
                  >
                    {t('scm.supplier_master_gap.k19')}
                  </TableCell>
                  <TableCell
                    align='right'
                    sx={{ width: 130, whiteSpace: 'nowrap' }}
                  >
                    {t('scm.supplier_master_gap.k20')}
                  </TableCell>
                  <TableCell sx={{ width: 110, whiteSpace: 'nowrap' }}>
                    {t('scm.supplier_master_gap.k21')}
                  </TableCell>
                  <TableCell sx={{ width: 90, whiteSpace: 'nowrap' }}>
                    {t('scm.supplier_master_gap.k22')}
                  </TableCell>
                  <TableCell>{t('scm.supplier_master_gap.k23')}</TableCell>
                </TableRow>
              </TableHead>
              <TableBody>
                {rows.map((row) => (
                  <TableRow
                    key={row.supplierId}
                    hover
                  >
                    <TableCell>
                      <Typography
                        variant='body2'
                        noWrap
                        title={row.supplierName ?? row.masterName ?? ''}
                      >
                        {row.supplierName || row.masterName || t('scm.supplier_master_gap.k25')}
                      </Typography>
                      <Typography
                        variant='caption'
                        color='text.secondary'
                        sx={{ fontFamily: 'monospace' }}
                        noWrap
                        title={row.supplierId}
                      >
                        …{row.supplierId.slice(-8)}
                      </Typography>
                    </TableCell>
                    <TableCell>
                      <Chip
                        size='small'
                        color={row.kind === 'deleted' ? 'error' : 'warning'}
                        label={t(`scm.supplier_master_gap.kind.${row.kind}`)}
                      />
                    </TableCell>
                    <TableCell align='right'>{row.contractCount}</TableCell>
                    <TableCell align='right'>{formatMoney(row.contractAmount)}</TableCell>
                    <TableCell align='right'>{row.orderCount}</TableCell>
                    <TableCell align='right'>{formatMoney(row.orderAmount)}</TableCell>
                    <TableCell>{row.lastSeen || '-'}</TableCell>
                    <TableCell>
                      <Chip
                        size='small'
                        color={row.risk === 'high' ? 'error' : 'warning'}
                        label={t(`scm.supplier_master_gap.risk.${row.risk}`)}
                      />
                    </TableCell>
                    <TableCell>
                      <Typography
                        variant='caption'
                        color='text.secondary'
                        title={row.hint}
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
        <Button onClick={onClose}>{t('scm.supplier_master_gap.k1')}</Button>
      </DialogActions>
    </Dialog>
  );
}
