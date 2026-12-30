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
  Paper,
  Stack,
  Table,
  TableBody,
  TableCell,
  TableContainer,
  TableHead,
  TableRow,
  Typography,
} from '@mui/material';
import { Calculator, RefreshCw } from 'lucide-react';
import { freezeCostApi } from '@/api/scm/freezeCost';
import type { CostBoard, CostRow } from '@/api/scm/freezeCost';
import { formatMoney } from '@/utils/format';
import { useTranslation } from 'react-i18next';
import { captionHintSx } from '../sharedSx';

interface SupplierFreezeCostDialogProps {
  open: boolean;
  onClose: () => void;
  /** T116：行上的建议动作，交给台账去开解冻/换供流程 */
  onAct?: (supplierId: string, action: 'release' | 'switch') => void;
}

/** 分级配色：钱多到要拍板的一眼红，要盯的挂黄，其余素着 */
function levelColor(level: string): 'error' | 'warning' | 'default' {
  if (level === 'high') return 'error';
  if (level === 'watch') return 'warning';
  return 'default';
}

function levelKey(level: string): string {
  if (level === 'high') return 'scm.freeze_cost.k15';
  if (level === 'watch') return 'scm.freeze_cost.k16';
  return 'scm.freeze_cost.k17';
}

/**
 * 冻结代价账（T115）
 *
 * 台账只知道「冻了几家、冻了多久」，说不出「冻这一下值不值」。
 * 这里把三笔钱摊在同一行：想下单被拦下的、已经转走的、还压在它身上的在途。
 * 加起来就是这家的敞口——决定继续冻、赶紧解冻，还是干脆换供。
 */
export default function SupplierFreezeCostDialog({
  open,
  onClose,
  onAct,
}: SupplierFreezeCostDialogProps) {
  const { t } = useTranslation('scm');
  const [board, setBoard] = useState<CostBoard | null>(null);
  const [loading, setLoading] = useState(false);
  const [errorText, setErrorText] = useState<string | null>(null);

  const load = async () => {
    setLoading(true);
    setErrorText(null);
    try {
      const res = await freezeCostApi.board();
      setBoard(res.data ?? null);
    } catch (err) {
      setErrorText(err instanceof Error ? err.message : String(err));
    } finally {
      setLoading(false);
    }
  };

  useEffect(() => {
    if (open) {
      setBoard(null);
      void load();
    }
  }, [open]);

  const summary = board?.summary;
  const items: CostRow[] = board?.items ?? [];

  return (
    <Dialog
      open={open}
      onClose={onClose}
      maxWidth={false}
      sx={{ '& .MuiDialog-paper': { width: 1260, maxWidth: 'calc(100vw - 80px)' } }}
    >
      <DialogTitle sx={{ display: 'flex', alignItems: 'center', gap: 1 }}>
        <Calculator size={20} />
        {t('scm.freeze_cost.k0')}
        <Box sx={{ flex: 1 }} />
        <Button
          size='small'
          startIcon={<RefreshCw size={16} />}
          disabled={loading}
          onClick={() => void load()}
        >
          {t('scm.supplier_freeze.k4')}
        </Button>
      </DialogTitle>
      <DialogContent dividers>
        <Typography
          variant='caption'
          color='text.secondary'
          sx={{ display: 'block', mb: 1.5 }}
        >
          {t('scm.freeze_cost.k1')}
        </Typography>

        {errorText ? (
          <Alert
            severity='error'
            sx={{ mb: 2 }}
          >
            {errorText}
          </Alert>
        ) : null}

        <Stack
          direction='row'
          spacing={1}
          sx={{ mb: 1.5 }}
        >
          <Paper
            variant='outlined'
            sx={{ px: 1.5, py: 1.2, flex: '1 1 0', minWidth: 0 }}
          >
            <Typography
              variant='caption'
              color='text.secondary'
            >
              {t('scm.freeze_cost.k2')}
            </Typography>
            <Typography variant='h6'>{summary?.suppliers ?? 0}</Typography>
            <Typography
              variant='caption'
              color='text.secondary'
              sx={{ fontSize: 'var(--type-xs)' }}
            >
              {t('scm.freeze_cost.k18', {
                high: summary?.highCount ?? 0,
                watch: summary?.watchCount ?? 0,
                low: summary?.lowCount ?? 0,
              })}
            </Typography>
          </Paper>
          <Paper
            variant='outlined'
            sx={{ px: 1.5, py: 1.2, flex: '1.2 1 0', minWidth: 0 }}
          >
            <Typography
              variant='caption'
              color='text.secondary'
            >
              {t('scm.freeze_cost.k3')}
            </Typography>
            <Typography
              variant='h6'
              noWrap
              sx={{ fontSize: designTokens.typography.fontSize.base }}
            >
              {formatMoney(summary?.blockedAmount ?? 0)}
            </Typography>
            <Typography
              variant='caption'
              color='text.secondary'
              sx={{ fontSize: 'var(--type-xs)' }}
            >
              {t('scm.freeze_cost.k19', { n: summary?.blockedEvents ?? 0 })}
            </Typography>
          </Paper>
          <Paper
            variant='outlined'
            sx={{ px: 1.5, py: 1.2, flex: '1.2 1 0', minWidth: 0 }}
          >
            <Typography
              variant='caption'
              color='text.secondary'
            >
              {t('scm.freeze_cost.k4')}
            </Typography>
            <Typography
              variant='h6'
              noWrap
              sx={{ fontSize: designTokens.typography.fontSize.base }}
            >
              {formatMoney(summary?.switchedAmount ?? 0)}
            </Typography>
            <Typography
              variant='caption'
              color='text.secondary'
              sx={{ fontSize: 'var(--type-xs)' }}
            >
              {t('scm.freeze_cost.k20', { n: summary?.switchedOrders ?? 0 })}
            </Typography>
          </Paper>
          <Paper
            variant='outlined'
            sx={{ px: 1.5, py: 1.2, flex: '1.4 1 0', minWidth: 0, borderColor: 'error.main' }}
          >
            <Typography
              variant='caption'
              color='text.secondary'
            >
              {t('scm.freeze_cost.k5')}
            </Typography>
            <Typography
              variant='h6'
              noWrap
              sx={{ fontSize: designTokens.typography.fontSize.base, color: 'error.main' }}
            >
              {formatMoney(summary?.totalExposure ?? 0)}
            </Typography>
            <Typography
              variant='caption'
              color='text.secondary'
              sx={{ fontSize: 'var(--type-xs)' }}
            >
              {t('scm.freeze_cost.k21', {
                n: summary?.inflightOrders ?? 0,
                amount: formatMoney(summary?.inflightAmount ?? 0),
              })}
            </Typography>
          </Paper>
        </Stack>

        {summary?.worstSupplier ? (
          <Alert
            severity='warning'
            sx={{ mb: 1.5, py: 0.5 }}
          >
            {t('scm.freeze_cost.k14', {
              name: summary.worstSupplier,
              amount: formatMoney(summary.worstExposure),
            })}
          </Alert>
        ) : null}

        {loading ? (
          <Box sx={{ display: 'flex', justifyContent: 'center', py: 4 }}>
            <CircularProgress size={24} />
          </Box>
        ) : items.length === 0 ? (
          <Alert severity='success'>{t('scm.freeze_cost.k13')}</Alert>
        ) : (
          <TableContainer sx={{ maxHeight: 460 }}>
            <Table
              size='small'
              stickyHeader
              sx={{
                tableLayout: 'fixed',
                '& td, & th': { verticalAlign: 'middle', px: 1.1 },
              }}
            >
              <TableHead>
                <TableRow>
                  <TableCell sx={{ width: 252 }}>{t('scm.freeze_cost.k6')}</TableCell>
                  <TableCell sx={{ width: 86 }}>{t('scm.freeze_cost.k26')}</TableCell>
                  <TableCell
                    align='right'
                    sx={{ width: 72, whiteSpace: 'nowrap' }}
                  >
                    {t('scm.freeze_cost.k7')}
                  </TableCell>
                  <TableCell
                    align='right'
                    sx={{ width: 132 }}
                  >
                    {t('scm.freeze_cost.k8')}
                  </TableCell>
                  <TableCell
                    align='right'
                    sx={{ width: 132 }}
                  >
                    {t('scm.freeze_cost.k9')}
                  </TableCell>
                  <TableCell
                    align='right'
                    sx={{ width: 122 }}
                  >
                    {t('scm.freeze_cost.k10')}
                  </TableCell>
                  <TableCell
                    align='right'
                    sx={{ width: 122 }}
                  >
                    {t('scm.freeze_cost.k11')}
                  </TableCell>
                  <TableCell>{t('scm.freeze_cost.k12')}</TableCell>
                </TableRow>
              </TableHead>
              <TableBody>
                {items.map((row) => (
                  <TableRow
                    key={row.supplierId}
                    hover
                  >
                    <TableCell>
                      <Stack
                        direction='row'
                        spacing={0.6}
                        sx={{ alignItems: 'center' }}
                      >
                        <Chip
                          size='small'
                          color={levelColor(row.costLevel)}
                          label={t(levelKey(row.costLevel))}
                          sx={{ width: 'fit-content', height: 20, fontSize: 'var(--type-xs)' }}
                        />
                        <Typography
                          variant='body2'
                          sx={{
                            fontSize: designTokens.typography.fontSize.xs,
                            whiteSpace: 'nowrap',
                            overflow: 'hidden',
                            textOverflow: 'ellipsis',
                          }}
                          title={row.supplierName}
                        >
                          {row.supplierName}
                        </Typography>
                      </Stack>
                    </TableCell>
                    <TableCell>
                      {row.action === 'release' ? (
                        <Button
                          size='small'
                          sx={{
                            fontSize: designTokens.typography.fontSize.xs,
                            minWidth: 0,
                            px: 0.6,
                          }}
                          onClick={() => onAct?.(row.supplierId, 'release')}
                        >
                          {t('scm.freeze_cost.k23')}
                        </Button>
                      ) : row.action === 'switch' ? (
                        <Button
                          size='small'
                          color='warning'
                          sx={{
                            fontSize: designTokens.typography.fontSize.xs,
                            minWidth: 0,
                            px: 0.6,
                          }}
                          onClick={() => onAct?.(row.supplierId, 'switch')}
                        >
                          {t('scm.freeze_cost.k24')}
                        </Button>
                      ) : (
                        <Typography
                          variant='caption'
                          color='text.secondary'
                          sx={{ fontSize: 'var(--type-xs)' }}
                        >
                          {t('scm.freeze_cost.k25')}
                        </Typography>
                      )}
                    </TableCell>
                    <TableCell align='right'>
                      <Typography
                        variant='body2'
                        sx={{ fontSize: designTokens.typography.fontSize.xs }}
                      >
                        {row.frozenDays}
                      </Typography>
                    </TableCell>
                    <TableCell align='right'>
                      <Typography
                        variant='body2'
                        sx={{ fontSize: designTokens.typography.fontSize.xs }}
                      >
                        {row.blockedEvents}
                      </Typography>
                      <Typography
                        variant='caption'
                        color='text.secondary'
                        sx={{ fontSize: 'var(--type-xs)' }}
                      >
                        {formatMoney(row.blockedAmount)}
                      </Typography>
                    </TableCell>
                    <TableCell align='right'>
                      <Typography
                        variant='body2'
                        sx={{ fontSize: designTokens.typography.fontSize.xs }}
                      >
                        {row.switchedOrders}
                      </Typography>
                      <Typography
                        variant='caption'
                        color='text.secondary'
                        sx={{ fontSize: 'var(--type-xs)' }}
                      >
                        {row.switchedOrders > 0 ? formatMoney(row.switchedAmount) : '-'}
                      </Typography>
                    </TableCell>
                    <TableCell align='right'>
                      <Typography
                        variant='body2'
                        sx={{ fontSize: designTokens.typography.fontSize.xs }}
                      >
                        {row.inflightOrders}
                      </Typography>
                      <Typography
                        variant='caption'
                        color='text.secondary'
                        sx={{ fontSize: 'var(--type-xs)' }}
                      >
                        {formatMoney(row.inflightAmount)}
                      </Typography>
                    </TableCell>
                    <TableCell align='right'>
                      <Typography
                        variant='body2'
                        sx={{ fontSize: designTokens.typography.fontSize.xs, fontWeight: 600 }}
                        noWrap
                      >
                        {formatMoney(row.exposure)}
                      </Typography>
                    </TableCell>
                    <TableCell>
                      <Typography
                        variant='caption'
                        color='text.secondary'
                        sx={captionHintSx}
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
        <Typography
          variant='caption'
          color='text.secondary'
          sx={{ flex: 1, ml: 1 }}
        >
          {t('scm.freeze_cost.k22')}
        </Typography>
        <Button onClick={onClose}>{t('scm.supplier_freeze.k34')}</Button>
      </DialogActions>
    </Dialog>
  );
}
