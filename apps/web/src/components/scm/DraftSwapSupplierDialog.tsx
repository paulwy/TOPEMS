import { designTokens } from '@topems/tokens';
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
  Stack,
  Table,
  TableBody,
  TableCell,
  TableContainer,
  TableHead,
  TableRow,
  TextField,
  Typography,
} from '@mui/material';
import { RefreshCw } from 'lucide-react';
import { draftSupplierSwapApi } from '@/api/scm/draftReadiness';
import type { DraftSupplierOptions } from '@/api/scm/draftReadiness';
import { formatMoney } from '@/utils/format';
import { useTranslation } from 'react-i18next';

interface DraftSwapSupplierDialogProps {
  open: boolean;
  orderId: string | null;
  orderNo?: string;
  onClose: () => void;
  onDone: (message: string) => void;
}

/**
 * 草稿换供应商（T122）
 *
 * 草稿被拦最常见的原因是「这家冻了」。以前只能关弹窗、翻供应商列表、回订单页改。
 * 这里就地给出候选：供过这颗料的排前面（冻着的也给出来，好让人看明白为什么不能选），
 * 后面是其它能下单的。选中、写一句原因，改完就把变更记进订单备注。
 */
export default function DraftSwapSupplierDialog({
  open,
  orderId,
  orderNo,
  onClose,
  onDone,
}: DraftSwapSupplierDialogProps) {
  const { t } = useTranslation();
  const [data, setData] = useState<DraftSupplierOptions | null>(null);
  const [loading, setLoading] = useState(false);
  const [picked, setPicked] = useState<string | null>(null);
  const [reason, setReason] = useState('');
  const [saving, setSaving] = useState(false);
  const [errorText, setErrorText] = useState<string | null>(null);

  const load = useCallback(async () => {
    if (!orderId) return;
    setLoading(true);
    setErrorText(null);
    try {
      const res = await draftSupplierSwapApi.options(orderId);
      setData(res.data ?? null);
    } catch (err) {
      setErrorText(err instanceof Error ? err.message : String(err));
    } finally {
      setLoading(false);
    }
  }, [orderId]);

  useEffect(() => {
    if (!open) return;
    setData(null);
    setPicked(null);
    setReason('');
    void load();
  }, [open, load]);

  const submit = async () => {
    if (!orderId || !picked) return;
    setSaving(true);
    setErrorText(null);
    try {
      const res = await draftSupplierSwapApi.swap(orderId, picked, reason.trim() || undefined);
      onDone(res.data?.hint ?? t('scm.draft_swap.k10'));
      onClose();
    } catch (err) {
      setErrorText(err instanceof Error ? err.message : String(err));
    } finally {
      setSaving(false);
    }
  };

  const usable = data?.options.filter((o) => !o.blockReason) ?? [];
  const quotedUsable = data?.options.filter((o) => o.quoted && !o.blockReason).length ?? 0;

  return (
    <Dialog
      open={open}
      onClose={onClose}
      maxWidth={false}
      sx={{ '& .MuiDialog-paper': { width: 980, maxWidth: 'calc(100vw - 60px)' } }}
    >
      <DialogTitle sx={{ display: 'flex', alignItems: 'center', gap: 1 }}>
        <RefreshCw size={18} />
        {t('scm.draft_swap.k0')}
        {data?.orderNo || orderNo ? (
          <Typography
            component='span'
            variant='body2'
            color='text.secondary'
          >
            {data?.orderNo || orderNo}
          </Typography>
        ) : null}
      </DialogTitle>
      <DialogContent dividers>
        {loading ? (
          <Box sx={{ py: 6, textAlign: 'center' }}>
            <CircularProgress size={26} />
          </Box>
        ) : null}

        {!loading && data ? (
          <>
            <Stack
              direction='row'
              spacing={1}
              sx={{ mb: 1, alignItems: 'center' }}
            >
              <Typography
                variant='body2'
                color='text.secondary'
              >
                {t('scm.draft_swap.k1')}
              </Typography>
              <Typography
                variant='body2'
                sx={{ fontWeight: 600 }}
              >
                {data.currentSupplierName || '—'}
              </Typography>
              {data.currentBlockReason ? (
                <Chip
                  size='small'
                  color='error'
                  variant='outlined'
                  label={t('scm.draft_swap.k2')}
                  sx={{ width: 'fit-content' }}
                />
              ) : (
                <Chip
                  size='small'
                  color='success'
                  variant='outlined'
                  label={t('scm.draft_swap.k3')}
                  sx={{ width: 'fit-content' }}
                />
              )}
            </Stack>

            {data.currentBlockReason ? (
              <Alert
                severity='warning'
                sx={{ mb: 1.5, py: 0.25 }}
              >
                <Typography
                  variant='body2'
                  sx={{ fontSize: designTokens.typography.fontSize.scale['0.8125rem'] }}
                >
                  {data.currentBlockReason}
                </Typography>
              </Alert>
            ) : null}

            <Typography
              variant='caption'
              color='text.secondary'
              sx={{ display: 'block', mb: 0.5 }}
            >
              {data.hint}
            </Typography>

            <TableContainer
              sx={{
                maxHeight: 380,
                border: '1px solid',
                borderColor: 'divider',
                borderRadius: 'var(--radius-sm, 4px)',
              }}
            >
              <Table
                size='small'
                stickyHeader
              >
                <TableHead>
                  <TableRow>
                    <TableCell>{t('scm.draft_swap.k4')}</TableCell>
                    <TableCell sx={{ width: 96 }}>{t('scm.draft_swap.k5')}</TableCell>
                    <TableCell
                      align='right'
                      sx={{ width: 96 }}
                    >
                      {t('scm.draft_swap.k6')}
                    </TableCell>
                    <TableCell
                      align='right'
                      sx={{ width: 110 }}
                    >
                      {t('scm.draft_swap.k7')}
                    </TableCell>
                    <TableCell sx={{ width: 132 }}>{t('scm.draft_swap.k8')}</TableCell>
                  </TableRow>
                </TableHead>
                <TableBody>
                  {data.options.map((o) => {
                    const blocked = !!o.blockReason;
                    const active = picked === o.supplierId;
                    return (
                      <TableRow
                        key={o.supplierId}
                        hover={!blocked}
                        selected={active}
                        onClick={() => {
                          if (!blocked) setPicked(o.supplierId);
                        }}
                        sx={{
                          cursor: blocked ? 'not-allowed' : 'pointer',
                          opacity: blocked ? 0.6 : 1,
                        }}
                      >
                        <TableCell>
                          <Stack
                            direction='row'
                            spacing={0.75}
                            sx={{ alignItems: 'center' }}
                          >
                            <Typography
                              variant='body2'
                              sx={{ fontSize: designTokens.typography.fontSize.scale['0.8125rem'] }}
                            >
                              {o.supplierName}
                            </Typography>
                            {o.quoted ? (
                              <Chip
                                size='small'
                                variant='outlined'
                                label={t('scm.draft_swap.k9')}
                                sx={{
                                  width: 'fit-content',
                                  height: 18,
                                  fontSize: 'var(--type-xs)',
                                }}
                              />
                            ) : null}
                          </Stack>
                        </TableCell>
                        <TableCell>
                          <Chip
                            size='small'
                            variant='outlined'
                            color={blocked ? 'error' : 'success'}
                            label={o.status}
                            sx={{ width: 'fit-content', height: 20, fontSize: 'var(--type-xs)' }}
                          />
                        </TableCell>
                        <TableCell align='right'>
                          <Typography variant='caption'>
                            {o.leadDays != null
                              ? t('scm.draft_swap.k11', { days: o.leadDays })
                              : '—'}
                          </Typography>
                        </TableCell>
                        <TableCell align='right'>
                          <Typography variant='caption'>
                            {o.unitPrice != null ? formatMoney(o.unitPrice) : '—'}
                          </Typography>
                        </TableCell>
                        <TableCell>
                          {blocked ? (
                            <Typography
                              variant='caption'
                              color='error.main'
                              sx={{ fontSize: 'var(--type-xs)' }}
                            >
                              {t('scm.draft_swap.k12')}
                            </Typography>
                          ) : active ? (
                            <Chip
                              size='small'
                              color='primary'
                              label={t('scm.draft_swap.k13')}
                              sx={{ width: 'fit-content', height: 20, fontSize: 'var(--type-xs)' }}
                            />
                          ) : (
                            <Typography
                              variant='caption'
                              color='text.secondary'
                              sx={{ fontSize: 'var(--type-xs)' }}
                            >
                              {t('scm.draft_swap.k14')}
                            </Typography>
                          )}
                        </TableCell>
                      </TableRow>
                    );
                  })}
                </TableBody>
              </Table>
            </TableContainer>

            <Typography
              variant='caption'
              color='text.secondary'
              sx={{ display: 'block', mt: 0.75 }}
            >
              {t('scm.draft_swap.k15', {
                total: data.othersTotal,
                shown: Math.max(usable.length - quotedUsable, 0),
              })}
            </Typography>

            <Box sx={{ mt: 1.5 }}>
              <Typography
                variant='caption'
                color='text.secondary'
              >
                {t('scm.draft_swap.k16')}
              </Typography>
              <TextField
                fullWidth
                size='small'
                value={reason}
                onChange={(e) => setReason(e.target.value)}
                placeholder={t('scm.draft_swap.k17')}
              />
            </Box>

            {errorText ? (
              <Alert
                severity='error'
                sx={{ mt: 1.5, py: 0.25 }}
              >
                <Typography
                  variant='body2'
                  sx={{ fontSize: designTokens.typography.fontSize.scale['0.8125rem'] }}
                >
                  {errorText}
                </Typography>
              </Alert>
            ) : null}
          </>
        ) : null}

        {!loading && !data && errorText ? (
          <Alert
            severity='error'
            sx={{ py: 0.25 }}
          >
            {errorText}
          </Alert>
        ) : null}
      </DialogContent>
      <DialogActions>
        <Button
          onClick={onClose}
          size='small'
        >
          {t('scm.draft_swap.k18')}
        </Button>
        <Button
          variant='contained'
          size='small'
          disabled={!picked || saving}
          onClick={() => void submit()}
        >
          {saving ? t('scm.draft_swap.k19') : t('scm.draft_swap.k20')}
        </Button>
      </DialogActions>
    </Dialog>
  );
}
