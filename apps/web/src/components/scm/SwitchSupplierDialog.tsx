import { useEffect, useState } from 'react';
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
import { CheckCircle, RefreshCw, Shield } from 'lucide-react';
import { useTheme } from '@mui/material/styles';
import { switchSupplierApi } from '@/api/scm/switchSupplier';
import type { SwitchBoard, SwitchCandidate, SwitchShortlist } from '@/api/scm/switchSupplier';
import SwitchExecuteDialog from './SwitchExecuteDialog';
import { useTranslation } from 'react-i18next';
import { useAuth } from '@/hooks/useAuth';

interface SwitchSupplierDialogProps {
  open: boolean;
  supplierId: string;
  supplierName?: string | null;
  onClose: () => void;
}

const pct = (v?: number | null) => `${(v ?? 0).toFixed(1)}%`;

/**
 * 换供候选推荐（T93）
 *
 * 冻结台账里点「换供候选」，按原供应商在供的物料算出谁能接、接得齐不齐、
 * 贵还是便宜、交期长短，再给一个综合分。选中后可以锁定候选。
 */
export default function SwitchSupplierDialog({
  open,
  supplierId,
  supplierName,
  onClose,
}: SwitchSupplierDialogProps) {
  const { t } = useTranslation('scm');
  const { user } = useAuth();
  const currentOwner = user?.name || user?.username || '';
  const levelLabel: Record<string, string> = {
    caution: t('scm.switch_supplier.k41'),
    suspended: t('scm.switch_supplier.k42'),
    blacklist: t('scm.switch_supplier.k43'),
  };
  const theme = useTheme();
  const [board, setBoard] = useState<SwitchBoard | null>(null);
  const [loading, setLoading] = useState(false);
  const [busy, setBusy] = useState(false);
  const [message, setMessage] = useState<string | null>(null);
  const [errorText, setErrorText] = useState<string | null>(null);
  const [pick, setPick] = useState<SwitchCandidate | null>(null);
  const [execTarget, setExecTarget] = useState<SwitchShortlist | null>(null);
  const [note, setNote] = useState('');
  const [owner, setOwner] = useState(currentOwner);

  const load = async () => {
    if (!supplierId) return;
    setLoading(true);
    setErrorText(null);
    try {
      const res = await switchSupplierApi.board(supplierId);
      if (res.success && res.data) {
        setBoard(res.data);
      } else {
        setErrorText(res.message || t('scm.switch_supplier.k16'));
      }
    } catch {
      setErrorText(t('scm.switch_supplier.k16'));
    } finally {
      setLoading(false);
    }
  };

  useEffect(() => {
    if (open) {
      setBoard(null);
      setMessage(null);
      setErrorText(null);
      setPick(null);
      void load();
    }
  }, [open, supplierId]);

  const submit = async () => {
    if (!pick) return;
    setBusy(true);
    setMessage(null);
    try {
      const res = await switchSupplierApi.shortlist(supplierId, pick.supplierId, {
        note: note.trim() || undefined,
        owner: owner.trim() || undefined,
        sharedMaterials: pick.sharedMaterials,
        coveragePct: pick.coveragePct,
        score: pick.score,
      });
      if (res.success) {
        setMessage(t('scm.switch_supplier.k17', { name: pick.supplierName ?? '' }));
        setPick(null);
        setNote('');
        await load();
      } else {
        setErrorText(res.message || t('scm.switch_supplier.k18'));
      }
    } catch {
      setErrorText(t('scm.switch_supplier.k18'));
    } finally {
      setBusy(false);
    }
  };

  const enabledCount = board?.candidates.filter((c) => c.enabled).length ?? 0;

  return (
    <Dialog
      open={open}
      onClose={onClose}
      maxWidth={false}
      fullWidth
      sx={{ '& .MuiDialog-paper': { width: 1180, maxWidth: 'calc(100vw - 80px)' } }}
    >
      <DialogTitle>
        <Stack
          direction='row'
          spacing={1}
          sx={{ alignItems: 'center' }}
        >
          <Shield size={18} />
          <Typography
            variant='h6'
            component='span'
          >
            {t('scm.switch_supplier.k1')}
          </Typography>
          <Typography
            variant='body2'
            color='text.secondary'
          >
            {supplierName ?? ''}
          </Typography>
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
            {message ? <Alert severity='success'>{message}</Alert> : null}

            {board ? (
              <>
                {board.demand && board.demand.pressure !== 'none' ? (
                  <Alert severity={board.demand.pressure === 'high' ? 'error' : 'warning'}>
                    {board.demand.hint}
                  </Alert>
                ) : null}
                <Box>
                  <Typography
                    variant='subtitle2'
                    sx={{ mb: 1 }}
                  >
                    {t('scm.switch_supplier.k2', { count: board.materials.length })}
                  </Typography>
                  <Stack
                    direction='row'
                    sx={{ flexWrap: 'wrap', gap: 1 }}
                  >
                    {board.materials.map((m) => (
                      <Chip
                        key={m.materialCode}
                        size='small'
                        variant='outlined'
                        label={`${m.materialCode} · ${formatMoney(m.unitPrice)}${
                          m.quotaPercentage !== null && m.quotaPercentage !== undefined
                            ? ` · ${t('scm.switch_supplier.k3', { v: pct(m.quotaPercentage) })}`
                            : ''
                        }`}
                      />
                    ))}
                  </Stack>
                </Box>

                <Stack
                  direction='row'
                  spacing={3}
                >
                  <Typography
                    variant='body2'
                    color='text.secondary'
                  >
                    {t('scm.switch_supplier.k4', { count: board.candidates.length })}
                  </Typography>
                  <Typography
                    variant='body2'
                    color='success.main'
                  >
                    {t('scm.switch_supplier.k5', { count: enabledCount })}
                  </Typography>
                  <Typography
                    variant='body2'
                    color={board.gaps.length ? 'warning.main' : 'text.secondary'}
                  >
                    {t('scm.switch_supplier.k6', { count: board.gaps.length })}
                  </Typography>
                </Stack>

                {board.gaps.length ? (
                  <Alert severity='warning'>
                    {t('scm.switch_supplier.k7')}
                    {board.gaps.map((g) => g.materialCode).join('、')}
                  </Alert>
                ) : null}

                <TableContainer>
                  <Table size='small'>
                    <TableHead>
                      <TableRow>
                        <TableCell sx={{ whiteSpace: 'nowrap' }}>
                          {t('scm.switch_supplier.k8')}
                        </TableCell>
                        <TableCell sx={{ whiteSpace: 'nowrap' }}>
                          {t('scm.switch_supplier.k9')}
                        </TableCell>
                        <TableCell
                          align='right'
                          sx={{ whiteSpace: 'nowrap' }}
                        >
                          {t('scm.switch_supplier.k10')}
                        </TableCell>
                        <TableCell
                          align='right'
                          sx={{ whiteSpace: 'nowrap' }}
                        >
                          {t('scm.switch_supplier.k11')}
                        </TableCell>
                        <TableCell
                          align='right'
                          sx={{ whiteSpace: 'nowrap' }}
                        >
                          {t('scm.switch_supplier.k12')}
                        </TableCell>
                        <TableCell
                          align='right'
                          sx={{ whiteSpace: 'nowrap' }}
                        >
                          {t('scm.switch_supplier.k13')}
                        </TableCell>
                        <TableCell
                          align='right'
                          sx={{ whiteSpace: 'nowrap' }}
                        >
                          {t('scm.switch_supplier.k14')}
                        </TableCell>
                        <TableCell
                          align='right'
                          sx={{ whiteSpace: 'nowrap' }}
                        >
                          {t('scm.switch_supplier.k15')}
                        </TableCell>
                        <TableCell align='right' />
                      </TableRow>
                    </TableHead>
                    <TableBody>
                      {board.candidates.map((c) => (
                        <TableRow
                          key={c.supplierId}
                          hover
                        >
                          <TableCell sx={{ minWidth: 200 }}>
                            <Stack spacing={0.25}>
                              <Typography
                                variant='body2'
                                noWrap
                              >
                                {c.supplierName ?? '-'}
                              </Typography>
                              <Typography
                                variant='caption'
                                color='text.secondary'
                                noWrap
                              >
                                {c.supplierNo ?? '-'}
                              </Typography>
                              {c.blockedLast30 > 0 ? (
                                <Chip
                                  size='small'
                                  color='error'
                                  variant='outlined'
                                  sx={{ width: 'fit-content' }}
                                  label={t('scm.switch_supplier.k38', { n: c.blockedLast30 })}
                                />
                              ) : null}
                              {c.reviewVerdict === 'backup' ? (
                                <Chip
                                  size='small'
                                  color='info'
                                  variant='outlined'
                                  sx={{ width: 'fit-content' }}
                                  label={t('scm.switch_supplier.k39')}
                                />
                              ) : null}
                            </Stack>
                          </TableCell>
                          <TableCell sx={{ whiteSpace: 'nowrap' }}>
                            {c.enabled ? (
                              <Chip
                                size='small'
                                color='success'
                                label={t('scm.switch_supplier.k19')}
                              />
                            ) : (
                              <Chip
                                size='small'
                                color='default'
                                label={
                                  c.freezeLevel
                                    ? t('scm.switch_supplier.k20', {
                                        level:
                                          levelLabel[c.freezeLevel] ?? t('scm.switch_supplier.k44'),
                                      })
                                    : t('scm.switch_supplier.k21')
                                }
                              />
                            )}
                          </TableCell>
                          <TableCell align='right'>{pct(c.coveragePct)}</TableCell>
                          <TableCell align='right'>
                            {c.sharedMaterials}/{board.materials.length}
                          </TableCell>
                          <TableCell align='right'>{formatMoney(c.avgPrice)}</TableCell>
                          <TableCell
                            align='right'
                            sx={{ color: c.priceEdgePct >= 0 ? 'success.main' : 'error.main' }}
                          >
                            {c.priceEdgePct >= 0 ? '+' : ''}
                            {c.priceEdgePct.toFixed(1)}%
                          </TableCell>
                          <TableCell align='right'>
                            {c.avgLeadDays
                              ? `${t('scm.switch_supplier.k40', { n: c.avgLeadDays.toFixed(0) })}`
                              : '-'}
                          </TableCell>
                          <TableCell
                            align='right'
                            sx={{ whiteSpace: 'nowrap' }}
                          >
                            <Typography
                              variant='body2'
                              sx={{
                                fontWeight: 600,
                                color: c.enabled ? 'text.primary' : 'text.disabled',
                              }}
                            >
                              {c.score.toFixed(1)}
                            </Typography>
                          </TableCell>
                          <TableCell align='right'>
                            <Button
                              size='small'
                              variant='outlined'
                              sx={{ whiteSpace: 'nowrap' }}
                              disabled={!c.enabled || busy}
                              onClick={() => {
                                setPick(c);
                                setNote('');
                                setMessage(null);
                                setErrorText(null);
                              }}
                            >
                              {t('scm.switch_supplier.k22')}
                            </Button>
                          </TableCell>
                        </TableRow>
                      ))}
                      {board.candidates.length === 0 ? (
                        <TableRow>
                          <TableCell
                            colSpan={9}
                            align='center'
                            sx={{ py: 4 }}
                          >
                            <Typography
                              variant='body2'
                              color='text.secondary'
                            >
                              {t('scm.switch_supplier.k23')}
                            </Typography>
                          </TableCell>
                        </TableRow>
                      ) : null}
                    </TableBody>
                  </Table>
                </TableContainer>

                <Box>
                  <Typography
                    variant='subtitle2'
                    sx={{ mb: 1 }}
                  >
                    {t('scm.switch_supplier.k24')}
                  </Typography>
                  {board.shortlists.length === 0 ? (
                    <Typography
                      variant='body2'
                      color='text.secondary'
                    >
                      {t('scm.switch_supplier.k25')}
                    </Typography>
                  ) : (
                    <Stack spacing={0.75}>
                      {board.shortlists.map((s) => (
                        <Stack
                          key={s.id}
                          direction='row'
                          spacing={1.5}
                          sx={{
                            alignItems: 'center',
                            borderBottom: '1px dashed',
                            borderColor: 'divider',
                            pb: 0.75,
                          }}
                        >
                          <CheckCircle
                            size={14}
                            color={theme.palette.success.main}
                          />
                          <Typography variant='body2'>{s.targetSupplierName ?? '-'}</Typography>
                          <Typography
                            variant='caption'
                            color='text.secondary'
                          >
                            {t('scm.switch_supplier.k26', {
                              n: s.sharedMaterials,
                              p: pct(s.coveragePct),
                              s: s.score.toFixed(1),
                            })}
                          </Typography>
                          {s.owner ? (
                            <Typography
                              variant='caption'
                              color='text.secondary'
                            >
                              {s.owner}
                            </Typography>
                          ) : null}
                          <Typography
                            variant='caption'
                            color='text.secondary'
                          >
                            {s.createdAt ?? ''}
                          </Typography>
                          {s.note ? (
                            <Typography
                              variant='caption'
                              color='text.secondary'
                              noWrap
                            >
                              {s.note}
                            </Typography>
                          ) : null}
                          <Box sx={{ flex: 1 }} />
                          {s.status === 'shortlisted' ? (
                            <Button
                              size='small'
                              variant='outlined'
                              sx={{ whiteSpace: 'nowrap' }}
                              onClick={() => setExecTarget(s)}
                            >
                              {t('scm.switch_supplier.k36')}
                            </Button>
                          ) : (
                            <Chip
                              size='small'
                              color='success'
                              label={t('scm.switch_supplier.k37')}
                            />
                          )}
                        </Stack>
                      ))}
                    </Stack>
                  )}
                </Box>
              </>
            ) : null}
          </Stack>
        )}
      </DialogContent>
      <DialogActions>
        <Typography
          variant='caption'
          color='text.secondary'
          sx={{ flex: 1, ml: 1 }}
        >
          {t('scm.switch_supplier.k27')}
        </Typography>
        <Button
          size='small'
          startIcon={<RefreshCw size={14} />}
          onClick={() => void load()}
        >
          {t('scm.switch_supplier.k28')}
        </Button>
        <Button onClick={onClose}>{t('scm.switch_supplier.k29')}</Button>
      </DialogActions>

      <SwitchExecuteDialog
        open={execTarget !== null}
        supplierId={supplierId}
        targetSupplierId={execTarget?.targetSupplierId ?? ''}
        targetSupplierName={execTarget?.targetSupplierName ?? null}
        onClose={() => setExecTarget(null)}
        onDone={() => void load()}
      />

      <Dialog
        open={pick !== null}
        onClose={() => setPick(null)}
        maxWidth='sm'
        fullWidth
      >
        <DialogTitle>{t('scm.switch_supplier.k30')}</DialogTitle>
        <DialogContent dividers>
          <Stack spacing={2}>
            <Alert severity='info'>
              {t('scm.switch_supplier.k31', {
                name: pick?.supplierName ?? '',
                cov: pct(pick?.coveragePct),
                price: formatMoney(pick?.avgPrice),
                score: (pick?.score ?? 0).toFixed(1),
              })}
            </Alert>
            <TextField
              label={t('scm.switch_supplier.k32')}
              value={owner}
              onChange={(e) => setOwner(e.target.value)}
              size='small'
              fullWidth
            />
            <TextField
              label={t('scm.switch_supplier.k33')}
              value={note}
              onChange={(e) => setNote(e.target.value)}
              size='small'
              fullWidth
              multiline
              minRows={2}
              placeholder={t('scm.switch_supplier.k34')}
            />
          </Stack>
        </DialogContent>
        <DialogActions>
          <Button onClick={() => setPick(null)}>{t('scm.switch_supplier.k29')}</Button>
          <Button
            variant='contained'
            disabled={busy}
            onClick={() => void submit()}
          >
            {t('scm.switch_supplier.k35')}
          </Button>
        </DialogActions>
      </Dialog>
    </Dialog>
  );
}
