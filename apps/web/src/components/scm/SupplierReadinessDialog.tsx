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
  Typography,
} from '@mui/material';
import { Boxes, RefreshCw, ClipboardCheck } from 'lucide-react';
import { supplierReadinessApi } from '@/api/scm/supplierReadiness';
import type { ReadinessBoard, ReadinessRow } from '@/api/scm/supplierReadiness';
import { useTranslation } from 'react-i18next';

interface SupplierReadinessDialogProps {
  open: boolean;
  onClose: () => void;
  /** 点「去挂料」时把这家交给挂料面板 */
  onSeed?: (supplierNo: string, supplierName: string) => void;
}

const LEVEL_COLOR: Record<string, 'success' | 'warning' | 'error'> = {
  ready: 'success',
  watch: 'warning',
  blocked: 'error',
};

/**
 * 供应商能不能下单（T129）
 *
 * 准入、建档、挂料三步都有入口，但没有一个地方正面回答「这家现在能不能下单」。
 * 状态停用、没挂料、挂了料没价、冻结记录没释放、资质过期 —— 这里摆成一张表。
 */
export default function SupplierReadinessDialog({
  open,
  onClose,
  onSeed,
}: SupplierReadinessDialogProps) {
  const { t } = useTranslation('scm');
  const [board, setBoard] = useState<ReadinessBoard | null>(null);
  const [loading, setLoading] = useState(false);
  const [errorText, setErrorText] = useState<string | null>(null);
  const [onlyBlocked, setOnlyBlocked] = useState(true);

  const load = useCallback(async () => {
    setLoading(true);
    setErrorText(null);
    try {
      const res = await supplierReadinessApi.board({
        only: onlyBlocked ? 'blocked' : undefined,
      });
      setBoard(res.data ?? null);
    } catch (e) {
      setErrorText(e instanceof Error ? e.message : String(e));
    } finally {
      setLoading(false);
    }
  }, [onlyBlocked]);

  useEffect(() => {
    if (open) void load();
  }, [open, load]);

  const issueText = (row: ReadinessRow) => {
    const blocks = row.issues.filter((i) => i.severity === 'block');
    const list = blocks.length > 0 ? blocks : row.issues;
    if (list.length === 0) return t('scm.readiness.k9');
    return list.map((i) => i.detail).join('；');
  };

  return (
    <Dialog
      open={open}
      onClose={onClose}
      maxWidth='lg'
      fullWidth
    >
      <DialogTitle>
        <Stack
          direction='row'
          spacing={1}
          sx={{ alignItems: 'center' }}
        >
          <ClipboardCheck size={18} />
          <Typography
            variant='h6'
            sx={{ fontWeight: 600 }}
          >
            {t('scm.readiness.k0')}
          </Typography>
          <Box sx={{ flex: 1 }} />
          <Button
            size='small'
            variant={onlyBlocked ? 'contained' : 'outlined'}
            onClick={() => setOnlyBlocked((v) => !v)}
          >
            {t('scm.readiness.k1')}
          </Button>
          <Button
            size='small'
            variant='outlined'
            startIcon={<RefreshCw size={14} />}
            onClick={() => void load()}
            disabled={loading}
          >
            {t('scm.readiness.k2')}
          </Button>
        </Stack>
      </DialogTitle>

      <DialogContent dividers>
        {loading ? (
          <Box sx={{ display: 'flex', justifyContent: 'center', py: 6 }}>
            <CircularProgress size={28} />
          </Box>
        ) : (
          <Stack spacing={2}>
            {errorText ? <Alert severity='error'>{errorText}</Alert> : null}
            {board ? (
              <>
                <Alert severity={board.summary.blocked > 0 ? 'warning' : 'success'}>
                  {board.hint}
                </Alert>
                <Stack
                  direction='row'
                  spacing={1}
                >
                  <Chip
                    size='small'
                    label={t('scm.readiness.k3', { n: board.summary.ready })}
                    color='success'
                    variant='outlined'
                  />
                  <Chip
                    size='small'
                    label={t('scm.readiness.k4', { n: board.summary.watch })}
                    color='warning'
                    variant='outlined'
                  />
                  <Chip
                    size='small'
                    label={t('scm.readiness.k5', { n: board.summary.blocked })}
                    color='error'
                  />
                  <Chip
                    size='small'
                    label={t('scm.readiness.k6', { n: board.summary.dormant })}
                    variant='outlined'
                  />
                </Stack>

                <TableContainer
                  component={Paper}
                  variant='outlined'
                >
                  <Table size='small'>
                    <TableHead>
                      <TableRow>
                        <TableCell>{t('scm.readiness.k10')}</TableCell>
                        <TableCell>{t('scm.readiness.k11')}</TableCell>
                        <TableCell align='right'>{t('scm.readiness.k12')}</TableCell>
                        <TableCell align='right'>{t('scm.readiness.k13')}</TableCell>
                        <TableCell align='right'>{t('scm.readiness.k14')}</TableCell>
                        <TableCell>{t('scm.readiness.k15')}</TableCell>
                        <TableCell width={110} />
                      </TableRow>
                    </TableHead>
                    <TableBody>
                      {board.rows.length === 0 ? (
                        <TableRow>
                          <TableCell colSpan={7}>
                            <Typography
                              variant='body2'
                              color='text.secondary'
                            >
                              {t('scm.readiness.k16')}
                            </Typography>
                          </TableCell>
                        </TableRow>
                      ) : (
                        board.rows.map((r) => (
                          <TableRow
                            key={r.supplierId}
                            hover
                          >
                            <TableCell>
                              <Typography variant='body2'>{r.supplierName}</Typography>
                              <Typography
                                variant='caption'
                                color='text.secondary'
                              >
                                {r.supplierNo || '-'}
                                {r.fromAdmission ? ` · ${t('scm.readiness.k17')}` : ''}
                              </Typography>
                            </TableCell>
                            <TableCell>
                              <Chip
                                size='small'
                                color={LEVEL_COLOR[r.level] ?? 'default'}
                                label={t(`scm.readiness.level_${r.level}`)}
                                sx={{ width: 'fit-content' }}
                              />
                            </TableCell>
                            <TableCell align='right'>{r.materialCount}</TableCell>
                            <TableCell align='right'>{r.pricedCount}</TableCell>
                            <TableCell align='right'>{r.validCertCount}</TableCell>
                            <TableCell>
                              <Typography variant='caption'>{issueText(r)}</Typography>
                            </TableCell>
                            <TableCell>
                              {r.fixableBySeed && onSeed ? (
                                <Button
                                  size='small'
                                  startIcon={<Boxes size={14} />}
                                  onClick={() => {
                                    onSeed(r.supplierNo, r.supplierName);
                                    onClose();
                                  }}
                                >
                                  {t('scm.readiness.k18')}
                                </Button>
                              ) : null}
                            </TableCell>
                          </TableRow>
                        ))
                      )}
                    </TableBody>
                  </Table>
                </TableContainer>
              </>
            ) : null}
          </Stack>
        )}
      </DialogContent>

      <DialogActions>
        <Button onClick={onClose}>{t('scm.readiness.k19')}</Button>
      </DialogActions>
    </Dialog>
  );
}
