import { designTokens } from '@topems/tokens';
import { useEffect, useMemo, useState } from 'react';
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
import { AlertTriangle, Ban, RefreshCw, Shield } from 'lucide-react';
import { supplierBlockAuditApi } from '@/api/scm/supplierBlockAudit';
import type { SupplierBlockBoard } from '@/api/scm/supplierBlockAudit';
import { formatMoney } from '@/utils/format';
import { useTranslation } from 'react-i18next';

interface SupplierBlockAuditDialogProps {
  open: boolean;
  onClose: () => void;
  /** T110：从冻结台账某一行点进来时只看这家 */
  supplierId?: string | null;
  supplierName?: string | null;
}

/**
 * 冻结/拉黑期间的下单拦截记录（T108）
 *
 * 冻结之后有人继续给这家下单，后端会拦下来，但拦完就散：谁想下、要下多少钱、
 * 拦了几回，没人记得。这个弹窗把拦截事件摆出来，顺带告诉业务"冻结这家的代价
 * 已经多大了"，好决定优先解冻还是干脆换供。
 */
export default function SupplierBlockAuditDialog({
  open,
  onClose,
  supplierId,
  supplierName,
}: SupplierBlockAuditDialogProps) {
  const { t } = useTranslation();
  const [board, setBoard] = useState<SupplierBlockBoard | null>(null);
  const [loading, setLoading] = useState(false);
  const [errorText, setErrorText] = useState<string | null>(null);
  // 进来时默认只看带过来的这家，弹窗里可以放开
  const [onlyId, setOnlyId] = useState<string | null>(supplierId ?? null);

  const summary = board?.summary;
  const items = useMemo(() => board?.items ?? [], [board]);

  const load = async (target: string | null = onlyId) => {
    setLoading(true);
    setErrorText(null);
    try {
      const res = await supplierBlockAuditApi.board(target);
      setBoard(res.data ?? null);
    } catch (err) {
      setErrorText(err instanceof Error ? err.message : String(err));
    } finally {
      setLoading(false);
    }
  };

  useEffect(() => {
    if (open) {
      const start = supplierId ?? null;
      setOnlyId(start);
      setBoard(null);
      void load(start);
    }
  }, [open, supplierId]);

  const switchScope = (next: string | null) => {
    setOnlyId(next);
    void load(next);
  };

  const kindLabel = (v: string) =>
    v === 'blacklist' ? t('scm.block_audit.k13') : t('scm.block_audit.k12');
  const levelLabel = (v?: string | null) => {
    if (!v) return '-';
    if (v === 'hard') return t('scm.block_audit.k17');
    if (v === 'soft') return t('scm.block_audit.k18');
    if (v === 'caution') return t('scm.supplier_freeze.k20');
    if (v === 'blacklist') return t('scm.supplier_freeze.k22');
    if (v === 'suspended') return t('scm.supplier_freeze.k21');
    return v;
  };

  return (
    <Dialog
      open={open}
      onClose={onClose}
      maxWidth={false}
      sx={{ '& .MuiDialog-paper': { width: 1080, maxWidth: 'calc(100vw - 80px)' } }}
    >
      <DialogTitle sx={{ display: 'flex', alignItems: 'center', gap: 1 }}>
        <Shield size={20} />
        {t('scm.block_audit.k0')}
        {onlyId ? (
          <Chip
            size='small'
            color='info'
            variant='outlined'
            label={t('scm.block_audit.k20', { name: supplierName ?? '' })}
            onDelete={() => switchScope(null)}
            sx={{ ml: 1, width: 'fit-content' }}
          />
        ) : null}
        <Box sx={{ flex: 1 }} />
        <Button
          size='small'
          startIcon={<RefreshCw size={16} />}
          disabled={loading}
          onClick={() => void load(onlyId)}
        >
          {t('scm.supplier_freeze.k4')}
        </Button>
      </DialogTitle>
      <DialogContent dividers>
        {errorText ? (
          <Alert
            severity='error'
            sx={{ mb: 2 }}
          >
            {errorText}
          </Alert>
        ) : null}

        {summary?.attention ? (
          <Alert
            severity='warning'
            icon={<AlertTriangle size={18} />}
            sx={{ mb: 2 }}
          >
            {t('scm.block_audit.k15', {
              n: summary.last30,
              amount: formatMoney(summary.amount),
            })}
          </Alert>
        ) : null}

        <Stack
          direction='row'
          spacing={1}
          sx={{ mb: 2 }}
        >
          <Paper
            variant='outlined'
            sx={{ px: 1.5, py: 1.2, flex: '1 1 0', minWidth: 0 }}
          >
            <Typography
              variant='caption'
              color='text.secondary'
            >
              {t('scm.block_audit.k1')}
            </Typography>
            <Typography variant='h6'>{summary?.total ?? 0}</Typography>
          </Paper>
          <Paper
            variant='outlined'
            sx={{ px: 1.5, py: 1.2, flex: '1 1 0', minWidth: 0 }}
          >
            <Typography
              variant='caption'
              color='text.secondary'
            >
              {t('scm.block_audit.k2')}
            </Typography>
            <Typography
              variant='h6'
              color={summary?.severity === 'high' ? 'error.main' : 'text.primary'}
            >
              {summary?.last30 ?? 0}
            </Typography>
          </Paper>
          <Paper
            variant='outlined'
            sx={{ px: 1.5, py: 1.2, flex: '1 1 0', minWidth: 0 }}
          >
            <Typography
              variant='caption'
              color='text.secondary'
            >
              {t('scm.block_audit.k3')}
            </Typography>
            <Typography variant='h6'>{summary?.suppliers ?? 0}</Typography>
          </Paper>
          <Paper
            variant='outlined'
            sx={{ px: 1.5, py: 1.2, flex: '1 1 0', minWidth: 0 }}
          >
            <Typography
              variant='caption'
              color='text.secondary'
            >
              {t('scm.block_audit.k4')}
            </Typography>
            <Typography
              variant='h6'
              noWrap
              sx={{ fontSize: 15 }}
              title={formatMoney(summary?.amount)}
            >
              {formatMoney(summary?.amount)}
            </Typography>
          </Paper>
        </Stack>

        {loading ? (
          <Box sx={{ display: 'flex', justifyContent: 'center', py: 4 }}>
            <CircularProgress size={24} />
          </Box>
        ) : items.length === 0 ? (
          <Alert severity='info'>{t('scm.block_audit.k14')}</Alert>
        ) : (
          <TableContainer sx={{ maxHeight: 420 }}>
            <Table
              size='small'
              stickyHeader
              sx={{ tableLayout: 'fixed', '& td, & th': { verticalAlign: 'middle', px: 1.2 } }}
            >
              <TableHead>
                <TableRow>
                  <TableCell sx={{ width: 132 }}>{t('scm.block_audit.k5')}</TableCell>
                  <TableCell sx={{ width: 210 }}>{t('scm.block_audit.k6')}</TableCell>
                  <TableCell sx={{ width: 84 }}>{t('scm.block_audit.k7')}</TableCell>
                  <TableCell sx={{ width: 88 }}>{t('scm.block_audit.k8')}</TableCell>
                  <TableCell sx={{ width: 108 }}>{t('scm.block_audit.k9')}</TableCell>
                  <TableCell
                    align='right'
                    sx={{ width: 104 }}
                  >
                    {t('scm.block_audit.k10')}
                  </TableCell>
                  <TableCell>{t('scm.block_audit.k11')}</TableCell>
                </TableRow>
              </TableHead>
              <TableBody>
                {items.map((row) => (
                  <TableRow
                    key={row.id}
                    hover
                  >
                    <TableCell sx={{ whiteSpace: 'nowrap' }}>
                      <Typography
                        variant='body2'
                        sx={{ fontSize: designTokens.typography.fontSize.xs }}
                      >
                        {row.occurredAt}
                      </Typography>
                    </TableCell>
                    <TableCell>
                      <Typography
                        variant='body2'
                        sx={{
                          fontSize: designTokens.typography.fontSize.xs,
                          whiteSpace: 'nowrap',
                          overflow: 'hidden',
                          textOverflow: 'ellipsis',
                        }}
                        title={row.supplierName ?? ''}
                      >
                        {row.supplierName ?? '-'}
                      </Typography>
                      <Typography
                        variant='caption'
                        color='text.secondary'
                        sx={{ fontSize: 'var(--type-xs)' }}
                      >
                        {row.supplierNo ?? '-'}
                      </Typography>
                    </TableCell>
                    <TableCell>
                      <Chip
                        size='small'
                        variant='outlined'
                        color={row.blockKind === 'blacklist' ? 'error' : 'warning'}
                        icon={
                          row.blockKind === 'blacklist' ? <Ban size={12} /> : <Shield size={12} />
                        }
                        label={kindLabel(row.blockKind)}
                        sx={{ width: 'fit-content' }}
                      />
                    </TableCell>
                    <TableCell sx={{ whiteSpace: 'nowrap' }}>
                      <Typography
                        variant='caption'
                        color='text.secondary'
                      >
                        {levelLabel(row.blockLevel)}
                      </Typography>
                    </TableCell>
                    <TableCell sx={{ whiteSpace: 'nowrap' }}>
                      <Typography
                        variant='body2'
                        sx={{ fontSize: designTokens.typography.fontSize.xs }}
                      >
                        {row.requesterName ?? '-'}
                      </Typography>
                    </TableCell>
                    <TableCell
                      align='right'
                      sx={{ whiteSpace: 'nowrap' }}
                    >
                      {formatMoney(row.totalAmount)}
                    </TableCell>
                    <TableCell>
                      <Typography
                        variant='body2'
                        sx={{
                          fontSize: designTokens.typography.fontSize.xs,
                          overflow: 'hidden',
                          textOverflow: 'ellipsis',
                          display: '-webkit-box',
                          WebkitLineClamp: 2,
                          WebkitBoxOrient: 'vertical',
                        }}
                        title={row.message ?? ''}
                      >
                        {row.message ?? '-'}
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
        {items.length >= 50 ? (
          <Typography
            variant='caption'
            color='text.secondary'
            sx={{ mr: 'auto', pl: 1 }}
          >
            {t('scm.block_audit.k19', { n: summary?.total ?? 0 })}
          </Typography>
        ) : null}
        <Button onClick={onClose}>{t('scm.block_audit.k16')}</Button>
      </DialogActions>
    </Dialog>
  );
}
