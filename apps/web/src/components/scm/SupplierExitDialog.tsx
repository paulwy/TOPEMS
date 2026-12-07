import { useEffect, useState } from 'react';
import { formatMoney } from '@/utils/format';
import {
  Alert,
  Autocomplete,
  Box,
  Button,
  Chip,
  CircularProgress,
  Dialog,
  DialogActions,
  DialogContent,
  DialogTitle,
  FormControlLabel,
  Radio,
  RadioGroup,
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
import { LogOut, RefreshCw } from 'lucide-react';
import { supplierExitApi } from '@/api/scm/supplierExit';
import type { ExitReview } from '@/api/scm/supplierExit';
import { masterDataSuppliersApi } from '@/api/master-data/suppliers';
import type { MasterDataSupplier } from '@/api/master-data/suppliers';
import { useTranslation } from 'react-i18next';
import { useAuth } from '@/hooks/useAuth';

interface SupplierExitDialogProps {
  open: boolean;
  onClose: () => void;
}

/**
 * 供应商退出交接（T96）
 *
 * 选供应商 → 体检清单 → 清干净才能归档。体检当时的状态会快照留档。
 */
export default function SupplierExitDialog({ open, onClose }: SupplierExitDialogProps) {
  const { t } = useTranslation('scm');
  const { user } = useAuth();
  const currentOwner = user?.name || user?.username || '';
  const [options, setOptions] = useState<MasterDataSupplier[]>([]);
  const [supplier, setSupplier] = useState<MasterDataSupplier | null>(null);
  const [review, setReview] = useState<ExitReview | null>(null);
  const [loading, setLoading] = useState(false);
  const [busy, setBusy] = useState(false);
  const [action, setAction] = useState<'archive' | 'deactivate'>('archive');
  const [note, setNote] = useState('');
  const [owner, setOwner] = useState(currentOwner);
  const [message, setMessage] = useState<string | null>(null);
  const [errorText, setErrorText] = useState<string | null>(null);

  const loadOptions = async (keyword?: string) => {
    try {
      const res = await masterDataSuppliersApi.list({
        page: 1,
        page_size: 50,
        keyword: keyword?.trim() || undefined,
      });
      if (res.success && res.data) {
        setOptions(res.data.items ?? []);
      }
    } catch {
      /* 列表拿不到时仍可手动输入，不打断主流程 */
    }
  };

  const loadReview = async (id: string) => {
    setLoading(true);
    setErrorText(null);
    try {
      const res = await supplierExitApi.review(id);
      if (res.success && res.data) {
        setReview(res.data);
      } else {
        setErrorText(res.message || t('scm.supplier_exit.k20'));
      }
    } catch {
      setErrorText(t('scm.supplier_exit.k20'));
    } finally {
      setLoading(false);
    }
  };

  useEffect(() => {
    if (open) {
      setSupplier(null);
      setReview(null);
      setMessage(null);
      setErrorText(null);
      void loadOptions();
    }
  }, [open]);

  const submit = async () => {
    if (!review) return;
    setBusy(true);
    setErrorText(null);
    try {
      const res = await supplierExitApi.exit(review.supplierId, {
        action,
        note: note.trim() || undefined,
        owner: owner.trim() || undefined,
      });
      if (res.success && res.data) {
        setMessage(
          t('scm.supplier_exit.k21', {
            name: review.supplierName ?? '',
            status: res.data.toStatus,
            w: res.data.warnings,
          })
        );
        await loadReview(review.supplierId);
      } else {
        setErrorText(res.message || t('scm.supplier_exit.k22'));
      }
    } catch {
      setErrorText(t('scm.supplier_exit.k22'));
    } finally {
      setBusy(false);
    }
  };

  return (
    <Dialog
      open={open}
      onClose={onClose}
      maxWidth={false}
      fullWidth
      sx={{ '& .MuiDialog-paper': { width: 1100, maxWidth: 'calc(100vw - 80px)' } }}
    >
      <DialogTitle>
        <Stack
          direction='row'
          spacing={1}
          sx={{ alignItems: 'center' }}
        >
          <LogOut size={18} />
          <Typography
            variant='h6'
            component='span'
          >
            {t('scm.supplier_exit.k1')}
          </Typography>
          <Typography
            variant='caption'
            color='text.secondary'
          >
            {t('scm.supplier_exit.k2')}
          </Typography>
        </Stack>
      </DialogTitle>
      <DialogContent dividers>
        <Stack spacing={2}>
          <Autocomplete
            options={options}
            value={supplier}
            getOptionLabel={(o) => `${o.name}${o.supplier_no ? ` · ${o.supplier_no}` : ''}`}
            isOptionEqualToValue={(a, b) => a.id === b.id}
            onInputChange={(_e, value, reason) => {
              if (reason === 'input') void loadOptions(value);
            }}
            onChange={(_e, v) => {
              setSupplier(v);
              setReview(null);
              setMessage(null);
              if (v) void loadReview(v.supplier_no || v.id);
            }}
            renderInput={(params) => (
              <TextField
                {...params}
                size='small'
                label={t('scm.supplier_exit.k3')}
              />
            )}
            sx={{ maxWidth: 460 }}
          />

          {errorText ? <Alert severity='error'>{errorText}</Alert> : null}
          {message ? <Alert severity='success'>{message}</Alert> : null}

          {loading ? (
            <Box sx={{ display: 'flex', justifyContent: 'center', py: 5 }}>
              <CircularProgress size={26} />
            </Box>
          ) : null}

          {review && !loading ? (
            <>
              <Stack
                direction='row'
                spacing={3}
                sx={{ alignItems: 'center' }}
              >
                <Typography variant='subtitle2'>{review.supplierName}</Typography>
                <Chip
                  size='small'
                  variant='outlined'
                  label={review.supplierStatus ?? '-'}
                />
                <Typography
                  variant='body2'
                  color='text.secondary'
                >
                  {t('scm.supplier_exit.k4', { amount: formatMoney(review.inflightAmount) })}
                </Typography>
                <Typography
                  variant='body2'
                  color={review.blockerCount > 0 ? 'error.main' : 'success.main'}
                >
                  {t('scm.supplier_exit.k5', { n: review.blockerCount, w: review.warningCount })}
                </Typography>
              </Stack>

              {review.canExit ? (
                <Alert severity='success'>{t('scm.supplier_exit.k6')}</Alert>
              ) : (
                <Alert severity='error'>
                  {t('scm.supplier_exit.k7', { n: review.blockerCount })}
                </Alert>
              )}

              <TableContainer>
                <Table size='small'>
                  <TableHead>
                    <TableRow>
                      <TableCell sx={{ whiteSpace: 'nowrap' }}>
                        {t('scm.supplier_exit.k8')}
                      </TableCell>
                      <TableCell
                        align='right'
                        sx={{ whiteSpace: 'nowrap' }}
                      >
                        {t('scm.supplier_exit.k9')}
                      </TableCell>
                      <TableCell
                        align='right'
                        sx={{ whiteSpace: 'nowrap' }}
                      >
                        {t('scm.supplier_exit.k10')}
                      </TableCell>
                      <TableCell sx={{ whiteSpace: 'nowrap' }}>
                        {t('scm.supplier_exit.k11')}
                      </TableCell>
                      <TableCell>{t('scm.supplier_exit.k12')}</TableCell>
                    </TableRow>
                  </TableHead>
                  <TableBody>
                    {review.items.map((item) => (
                      <TableRow
                        key={item.key}
                        hover
                      >
                        <TableCell sx={{ whiteSpace: 'nowrap' }}>{item.label}</TableCell>
                        <TableCell
                          align='right'
                          sx={{ whiteSpace: 'nowrap' }}
                        >
                          {item.hits}
                        </TableCell>
                        <TableCell
                          align='right'
                          sx={{ whiteSpace: 'nowrap' }}
                        >
                          {item.amount ? formatMoney(item.amount) : '-'}
                        </TableCell>
                        <TableCell>
                          {item.severity === 'blocker' ? (
                            <Chip
                              size='small'
                              color='error'
                              label={t('scm.supplier_exit.k13')}
                            />
                          ) : item.severity === 'warning' ? (
                            <Chip
                              size='small'
                              color='warning'
                              label={t('scm.supplier_exit.k14')}
                            />
                          ) : (
                            <Chip
                              size='small'
                              variant='outlined'
                              color='success'
                              label={t('scm.supplier_exit.k15')}
                            />
                          )}
                        </TableCell>
                        <TableCell>
                          <Typography
                            variant='caption'
                            color='text.secondary'
                          >
                            {item.detail ?? ''}
                          </Typography>
                        </TableCell>
                      </TableRow>
                    ))}
                  </TableBody>
                </Table>
              </TableContainer>

              <Stack
                direction='row'
                spacing={2}
                sx={{ alignItems: 'center' }}
              >
                <RadioGroup
                  row
                  value={action}
                  onChange={(e) => setAction(e.target.value as 'archive' | 'deactivate')}
                >
                  <FormControlLabel
                    value='archive'
                    control={<Radio size='small' />}
                    label={t('scm.supplier_exit.k16')}
                  />
                  <FormControlLabel
                    value='deactivate'
                    control={<Radio size='small' />}
                    label={t('scm.supplier_exit.k17')}
                  />
                </RadioGroup>
                <TextField
                  size='small'
                  label={t('scm.supplier_exit.k18')}
                  value={owner}
                  onChange={(e) => setOwner(e.target.value)}
                  sx={{ width: 150 }}
                />
                <TextField
                  size='small'
                  label={t('scm.supplier_exit.k19')}
                  value={note}
                  onChange={(e) => setNote(e.target.value)}
                  fullWidth
                  placeholder={t('scm.supplier_exit.k23')}
                />
              </Stack>

              {review.recentExits.length > 0 ? (
                <Box>
                  <Typography
                    variant='subtitle2'
                    sx={{ mb: 0.5 }}
                  >
                    {t('scm.supplier_exit.k24')}
                  </Typography>
                  <Stack spacing={0.5}>
                    {review.recentExits.map((r) => (
                      <Typography
                        key={r.id}
                        variant='caption'
                        color='text.secondary'
                      >
                        {r.action === 'archive'
                          ? t('scm.supplier_exit.k16')
                          : t('scm.supplier_exit.k17')}
                        {` · ${r.fromStatus ?? '-'} → ${r.toStatus ?? '-'} · `}
                        {t('scm.supplier_exit.k25', { n: r.blockers, w: r.warnings })}
                        {` ${r.owner ?? ''} ${r.createdAt ?? ''} ${r.note ?? ''}`}
                      </Typography>
                    ))}
                  </Stack>
                </Box>
              ) : null}
            </>
          ) : null}
        </Stack>
      </DialogContent>
      <DialogActions>
        <Typography
          variant='caption'
          color='text.secondary'
          sx={{ flex: 1, ml: 1 }}
        >
          {t('scm.supplier_exit.k26')}
        </Typography>
        <Button
          size='small'
          startIcon={<RefreshCw size={14} />}
          disabled={!review}
          onClick={() => review && void loadReview(review.supplierId)}
        >
          {t('scm.supplier_exit.k27')}
        </Button>
        <Button onClick={onClose}>{t('scm.supplier_exit.k28')}</Button>
        <Button
          variant='contained'
          color='warning'
          disabled={busy || !review || !review.canExit}
          onClick={() => void submit()}
        >
          {t('scm.supplier_exit.k29')}
        </Button>
      </DialogActions>
    </Dialog>
  );
}
