import { useEffect, useState } from 'react';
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
  Divider,
  MenuItem,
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
import { Ban, RefreshCw, ShieldCheck } from 'lucide-react';
import { supplierBlacklistApi } from '@/api/scm/supplierBlacklist';
import type {
  BlacklistBoard,
  BlacklistEntry,
  BlacklistPrecheck,
  BlacklistSeverity,
} from '@/api/scm/supplierBlacklist';
import { masterDataSuppliersApi } from '@/api/master-data/suppliers';
import type { MasterDataSupplier } from '@/api/master-data/suppliers';
import { useTranslation } from 'react-i18next';
import { useAuth } from '@/hooks/useAuth';

interface SupplierBlacklistDialogProps {
  open: boolean;
  onClose: () => void;
  /** 从 360 画像带过来的供应商名，打开即筛台账、并把这家的候选拉出来 */
  focusName?: string | null;
}

const CATEGORIES = ['quality', 'delivery', 'compliance', 'finance', 'fraud', 'other'];

const levelColor = (level: string) => {
  if (level === 'bad') return 'error.main';
  if (level === 'warn') return 'warning.main';
  return 'success.main';
};

/**
 * 供应商黑名单与恢复（T97）
 *
 * 上半是台账与解除，下半是新增拉黑——拉之前先看证据，别凭印象。
 */
export default function SupplierBlacklistDialog({
  open,
  onClose,
  focusName,
}: SupplierBlacklistDialogProps) {
  const { t } = useTranslation('scm');
  const { user } = useAuth();
  const currentOwner = user?.name || user?.username || '';
  const [board, setBoard] = useState<BlacklistBoard | null>(null);
  const [keyword, setKeyword] = useState('');
  const [statusFilter, setStatusFilter] = useState('all');

  const [options, setOptions] = useState<MasterDataSupplier[]>([]);
  const [supplier, setSupplier] = useState<MasterDataSupplier | null>(null);
  const [check, setCheck] = useState<BlacklistPrecheck | null>(null);
  const [severity, setSeverity] = useState<BlacklistSeverity>('soft');
  const [category, setCategory] = useState('other');
  const [reason, setReason] = useState('');
  const [effectiveTo, setEffectiveTo] = useState('');
  const [owner, setOwner] = useState(currentOwner);

  const [releaseTarget, setReleaseTarget] = useState<BlacklistEntry | null>(null);
  const [releaseOwner, setReleaseOwner] = useState(currentOwner);
  const [releaseReason, setReleaseReason] = useState('');

  const [loading, setLoading] = useState(false);
  const [busy, setBusy] = useState(false);
  const [message, setMessage] = useState<string | null>(null);
  const [errorText, setErrorText] = useState<string | null>(null);

  const loadBoard = async (kw?: string, st?: string) => {
    setLoading(true);
    try {
      const chosen = st ?? statusFilter;
      const res = await supplierBlacklistApi.board({
        keyword: (kw ?? keyword).trim() || undefined,
        status: chosen && chosen !== 'all' ? chosen : undefined,
      });
      if (res.success && res.data) {
        setBoard(res.data);
      } else {
        setErrorText(res.message || t('scm.supplier_blacklist.k30'));
      }
    } catch {
      setErrorText(t('scm.supplier_blacklist.k30'));
    } finally {
      setLoading(false);
    }
  };

  const loadOptions = async (kw?: string) => {
    try {
      const res = await masterDataSuppliersApi.list({
        page: 1,
        page_size: 50,
        keyword: kw?.trim() || undefined,
      });
      if (res.success && res.data) {
        setOptions(res.data.items ?? []);
      }
    } catch {
      /* 拉不到就手动输入编号，不打断 */
    }
  };

  const loadCheck = async (id: string) => {
    setErrorText(null);
    try {
      const res = await supplierBlacklistApi.precheck(id);
      if (res.success && res.data) {
        setCheck(res.data);
        setSeverity(res.data.suggestedSeverity);
        setCategory(res.data.suggestedCategory);
      } else {
        setErrorText(res.message || t('scm.supplier_blacklist.k31'));
      }
    } catch {
      setErrorText(t('scm.supplier_blacklist.k31'));
    }
  };

  useEffect(() => {
    if (open) {
      setSupplier(null);
      setCheck(null);
      setReason('');
      setEffectiveTo('');
      setReleaseTarget(null);
      setMessage(null);
      setErrorText(null);
      const name = focusName?.trim() ?? '';
      setKeyword(name);
      setStatusFilter('all');
      void loadOptions(name);
      void loadBoard(name, '');
    }
  }, [open]);

  const submit = async () => {
    if (!check) return;
    setBusy(true);
    setErrorText(null);
    try {
      const res = await supplierBlacklistApi.create(check.supplierId, {
        category,
        severity,
        reason: reason.trim(),
        effectiveTo: severity === 'soft' ? effectiveTo.trim() || undefined : undefined,
        owner: owner.trim() || undefined,
      });
      if (res.success && res.data) {
        setMessage(
          t('scm.supplier_blacklist.k32', {
            name: check.supplierName ?? '',
            level:
              res.data.severity === 'hard'
                ? t('scm.supplier_blacklist.k9')
                : t('scm.supplier_blacklist.k10'),
            to: res.data.effectiveTo || t('scm.supplier_blacklist.k33'),
          })
        );
        setSupplier(null);
        setCheck(null);
        setReason('');
        setEffectiveTo('');
        await loadBoard('', '');
      } else {
        setErrorText(res.message || t('scm.supplier_blacklist.k34'));
      }
    } catch {
      setErrorText(t('scm.supplier_blacklist.k34'));
    } finally {
      setBusy(false);
    }
  };

  const submitRelease = async () => {
    if (!releaseTarget) return;
    setBusy(true);
    setErrorText(null);
    try {
      const res = await supplierBlacklistApi.release(releaseTarget.supplierId, releaseTarget.id, {
        owner: releaseOwner.trim(),
        reason: releaseReason.trim() || undefined,
      });
      if (res.success && res.data) {
        setMessage(
          t('scm.supplier_blacklist.k35', {
            name: releaseTarget.supplierName ?? '',
            status: res.data.supplierStatus,
          })
        );
        setReleaseTarget(null);
        setReleaseReason('');
        await loadBoard('', '');
      } else {
        setErrorText(res.message || t('scm.supplier_blacklist.k36'));
      }
    } catch {
      setErrorText(t('scm.supplier_blacklist.k36'));
    } finally {
      setBusy(false);
    }
  };

  const canSubmit =
    !!check &&
    !check.alreadyBlocked &&
    reason.trim().length >= 4 &&
    (severity === 'hard' || effectiveTo.trim().length > 0);

  return (
    <Dialog
      open={open}
      onClose={onClose}
      maxWidth={false}
      fullWidth
      sx={{ '& .MuiDialog-paper': { width: 1200, maxWidth: 'calc(100vw - 80px)' } }}
    >
      <DialogTitle>
        <Stack
          direction='row'
          spacing={1}
          sx={{ alignItems: 'center' }}
        >
          <Ban size={18} />
          <Typography
            variant='h6'
            component='span'
          >
            {t('scm.supplier_blacklist.k1')}
          </Typography>
          <Typography
            variant='caption'
            color='text.secondary'
          >
            {t('scm.supplier_blacklist.k2')}
          </Typography>
        </Stack>
      </DialogTitle>
      <DialogContent
        dividers
        sx={{ maxHeight: 'calc(100vh - 200px)' }}
      >
        <Stack spacing={2}>
          {errorText ? <Alert severity='error'>{errorText}</Alert> : null}
          {message ? <Alert severity='success'>{message}</Alert> : null}

          <Stack
            direction='row'
            spacing={1}
            sx={{ alignItems: 'center', flexWrap: 'wrap' }}
          >
            <Chip
              size='small'
              color='error'
              variant='outlined'
              label={t('scm.supplier_blacklist.k3', { n: board?.summary.active ?? 0 })}
            />
            <Chip
              size='small'
              color='error'
              label={t('scm.supplier_blacklist.k4', { n: board?.summary.hard ?? 0 })}
            />
            <Chip
              size='small'
              color='warning'
              label={t('scm.supplier_blacklist.k5', { n: board?.summary.soft ?? 0 })}
            />
            <Chip
              size='small'
              variant='outlined'
              label={t('scm.supplier_blacklist.k6', { n: board?.summary.expiring ?? 0 })}
            />
            <Chip
              size='small'
              variant='outlined'
              color='default'
              label={t('scm.supplier_blacklist.k7', { n: board?.summary.released ?? 0 })}
            />
            <Box sx={{ flex: 1 }} />
            <TextField
              size='small'
              placeholder={t('scm.supplier_blacklist.k37')}
              value={keyword}
              onChange={(e) => setKeyword(e.target.value)}
              onKeyDown={(e) => {
                if (e.key === 'Enter') void loadBoard();
              }}
              sx={{ width: 200 }}
            />
            <TextField
              size='small'
              select
              value={statusFilter}
              onChange={(e) => {
                setStatusFilter(e.target.value);
                void loadBoard(keyword, e.target.value);
              }}
              sx={{ width: 140 }}
            >
              <MenuItem value='all'>{t('scm.supplier_blacklist.k38')}</MenuItem>
              <MenuItem value='active'>{t('scm.supplier_blacklist.k39')}</MenuItem>
              <MenuItem value='released'>{t('scm.supplier_blacklist.k40')}</MenuItem>
            </TextField>
            <Button
              size='small'
              startIcon={<RefreshCw size={14} />}
              onClick={() => void loadBoard()}
            >
              {t('scm.supplier_blacklist.k8')}
            </Button>
          </Stack>

          {loading ? (
            <Box sx={{ display: 'flex', justifyContent: 'center', py: 4 }}>
              <CircularProgress size={24} />
            </Box>
          ) : null}

          <TableContainer sx={{ maxHeight: 260 }}>
            <Table
              size='small'
              stickyHeader
            >
              <TableHead>
                <TableRow>
                  <TableCell sx={{ whiteSpace: 'nowrap' }}>
                    {t('scm.supplier_blacklist.k11')}
                  </TableCell>
                  <TableCell sx={{ whiteSpace: 'nowrap' }}>
                    {t('scm.supplier_blacklist.k12')}
                  </TableCell>
                  <TableCell sx={{ whiteSpace: 'nowrap' }}>
                    {t('scm.supplier_blacklist.k13')}
                  </TableCell>
                  <TableCell sx={{ whiteSpace: 'nowrap' }}>
                    {t('scm.supplier_blacklist.k14')}
                  </TableCell>
                  <TableCell sx={{ whiteSpace: 'nowrap' }}>
                    {t('scm.supplier_blacklist.k15')}
                  </TableCell>
                  <TableCell sx={{ whiteSpace: 'nowrap' }}>
                    {t('scm.supplier_blacklist.k16')}
                  </TableCell>
                  <TableCell sx={{ whiteSpace: 'nowrap' }}>
                    {t('scm.supplier_blacklist.k17')}
                  </TableCell>
                  <TableCell
                    sx={{ whiteSpace: 'nowrap' }}
                    align='right'
                  >
                    {t('scm.supplier_blacklist.k18')}
                  </TableCell>
                </TableRow>
              </TableHead>
              <TableBody>
                {(board?.items ?? []).length === 0 ? (
                  <TableRow>
                    <TableCell colSpan={8}>
                      <Typography
                        variant='body2'
                        color='text.secondary'
                      >
                        {t('scm.supplier_blacklist.k19')}
                      </Typography>
                    </TableCell>
                  </TableRow>
                ) : (
                  (board?.items ?? []).map((row) => (
                    <TableRow
                      key={row.id}
                      hover
                    >
                      <TableCell sx={{ whiteSpace: 'nowrap' }}>
                        {row.supplierName}
                        <Typography
                          variant='caption'
                          color='text.secondary'
                          sx={{ ml: 1 }}
                        >
                          {row.supplierNo}
                        </Typography>
                      </TableCell>
                      <TableCell sx={{ whiteSpace: 'nowrap' }}>
                        {t(`scm.supplier_blacklist.cat_${row.category}`)}
                      </TableCell>
                      <TableCell sx={{ whiteSpace: 'nowrap' }}>
                        <Chip
                          size='small'
                          color={row.severity === 'hard' ? 'error' : 'warning'}
                          variant={row.severity === 'hard' ? 'filled' : 'outlined'}
                          label={
                            row.severity === 'hard'
                              ? t('scm.supplier_blacklist.k9')
                              : t('scm.supplier_blacklist.k10')
                          }
                        />
                      </TableCell>
                      <TableCell sx={{ minWidth: 220 }}>{row.reason}</TableCell>
                      <TableCell sx={{ whiteSpace: 'nowrap' }}>
                        {row.effectiveFrom || '-'}
                      </TableCell>
                      <TableCell sx={{ whiteSpace: 'nowrap' }}>
                        {row.effectiveTo ? (
                          <>
                            {row.effectiveTo}
                            {row.status === 'active' && row.daysLeft != null ? (
                              <Typography
                                variant='caption'
                                color={
                                  (row.daysLeft ?? 0) <= 30 ? 'warning.main' : 'text.secondary'
                                }
                                sx={{ ml: 1 }}
                              >
                                {t('scm.supplier_blacklist.k20', { n: row.daysLeft ?? 0 })}
                              </Typography>
                            ) : null}
                          </>
                        ) : (
                          t('scm.supplier_blacklist.k33')
                        )}
                      </TableCell>
                      <TableCell sx={{ whiteSpace: 'nowrap' }}>
                        {row.status === 'active' ? (
                          <Chip
                            size='small'
                            color={row.severity === 'hard' ? 'error' : 'warning'}
                            label={
                              row.needsReview
                                ? t('scm.supplier_blacklist.k21')
                                : t('scm.supplier_blacklist.k22')
                            }
                          />
                        ) : row.status === 'released' ? (
                          <Chip
                            size='small'
                            variant='outlined'
                            label={t('scm.supplier_blacklist.k23', { by: row.releasedBy ?? '-' })}
                          />
                        ) : (
                          <Chip
                            size='small'
                            variant='outlined'
                            label={row.status}
                          />
                        )}
                      </TableCell>
                      <TableCell
                        sx={{ whiteSpace: 'nowrap' }}
                        align='right'
                      >
                        {row.status === 'active' ? (
                          <Button
                            size='small'
                            onClick={() => {
                              setReleaseTarget(row);
                              setReleaseReason('');
                              setMessage(null);
                              setErrorText(null);
                            }}
                          >
                            {t('scm.supplier_blacklist.k24')}
                          </Button>
                        ) : (
                          <Typography
                            variant='caption'
                            color='text.secondary'
                          >
                            {row.releasedAt || '-'}
                          </Typography>
                        )}
                      </TableCell>
                    </TableRow>
                  ))
                )}
              </TableBody>
            </Table>
          </TableContainer>

          {releaseTarget ? (
            <Box
              sx={{
                border: 1,
                borderColor: 'divider',
                borderRadius: 'var(--radius-sm, 4px)',
                p: 1.5,
              }}
            >
              <Stack
                direction='row'
                spacing={1.5}
                sx={{ alignItems: 'center', flexWrap: 'wrap' }}
              >
                <ShieldCheck size={16} />
                <Typography variant='subtitle2'>
                  {t('scm.supplier_blacklist.k25', { name: releaseTarget.supplierName ?? '' })}
                </Typography>
                <TextField
                  size='small'
                  label={t('scm.supplier_blacklist.k26')}
                  value={releaseOwner}
                  onChange={(e) => setReleaseOwner(e.target.value)}
                  sx={{ width: 130 }}
                />
                <TextField
                  size='small'
                  label={t('scm.supplier_blacklist.k27')}
                  value={releaseReason}
                  onChange={(e) => setReleaseReason(e.target.value)}
                  sx={{ width: 320 }}
                />
                <Button
                  size='small'
                  variant='contained'
                  disabled={busy || !releaseOwner.trim()}
                  onClick={() => void submitRelease()}
                >
                  {t('scm.supplier_blacklist.k28')}
                </Button>
                <Button
                  size='small'
                  onClick={() => setReleaseTarget(null)}
                >
                  {t('scm.supplier_blacklist.k29')}
                </Button>
              </Stack>
            </Box>
          ) : null}

          <Divider />

          <Typography variant='subtitle2'>{t('scm.supplier_blacklist.k41')}</Typography>

          <Autocomplete
            options={options}
            value={supplier}
            getOptionLabel={(o) => `${o.name}${o.supplier_no ? ` · ${o.supplier_no}` : ''}`}
            isOptionEqualToValue={(a, b) => a.id === b.id}
            onInputChange={(_e, value, why) => {
              if (why === 'input') void loadOptions(value);
            }}
            onChange={(_e, v) => {
              setSupplier(v);
              setCheck(null);
              setMessage(null);
              if (v) void loadCheck(v.supplier_no || v.id);
            }}
            renderInput={(params) => (
              <TextField
                {...params}
                size='small'
                label={t('scm.supplier_blacklist.k42')}
              />
            )}
            sx={{ maxWidth: 460 }}
          />

          {check ? (
            <>
              <Stack
                direction='row'
                spacing={3}
                sx={{ alignItems: 'center', flexWrap: 'wrap' }}
              >
                <Typography variant='subtitle2'>{check.supplierName}</Typography>
                <Chip
                  size='small'
                  variant='outlined'
                  label={check.supplierStatus ?? '-'}
                />
                {check.alreadyBlocked ? (
                  <Chip
                    size='small'
                    color='error'
                    label={t('scm.supplier_blacklist.k43')}
                  />
                ) : (
                  <Typography
                    variant='body2'
                    color='text.secondary'
                  >
                    {t('scm.supplier_blacklist.k44')}
                  </Typography>
                )}
              </Stack>

              <Table size='small'>
                <TableHead>
                  <TableRow>
                    <TableCell sx={{ whiteSpace: 'nowrap' }}>
                      {t('scm.supplier_blacklist.k45')}
                    </TableCell>
                    <TableCell
                      sx={{ whiteSpace: 'nowrap' }}
                      align='right'
                    >
                      {t('scm.supplier_blacklist.k46')}
                    </TableCell>
                    <TableCell sx={{ whiteSpace: 'nowrap' }}>
                      {t('scm.supplier_blacklist.k47')}
                    </TableCell>
                    <TableCell sx={{ whiteSpace: 'nowrap' }}>
                      {t('scm.supplier_blacklist.k48')}
                    </TableCell>
                  </TableRow>
                </TableHead>
                <TableBody>
                  {check.evidence.map((e) => (
                    <TableRow key={e.key}>
                      <TableCell sx={{ whiteSpace: 'nowrap' }}>{e.label}</TableCell>
                      <TableCell
                        align='right'
                        sx={{ color: levelColor(e.level) }}
                      >
                        {e.available ? `${e.value.toLocaleString()} ${e.unit}` : '-'}
                      </TableCell>
                      <TableCell sx={{ whiteSpace: 'nowrap' }}>
                        <Chip
                          size='small'
                          variant='outlined'
                          color={
                            e.level === 'bad' ? 'error' : e.level === 'warn' ? 'warning' : 'success'
                          }
                          label={
                            e.level === 'bad'
                              ? t('scm.supplier_blacklist.k49')
                              : e.level === 'warn'
                                ? t('scm.supplier_blacklist.k50')
                                : t('scm.supplier_blacklist.k51')
                          }
                        />
                      </TableCell>
                      <TableCell>{e.detail || '-'}</TableCell>
                    </TableRow>
                  ))}
                </TableBody>
              </Table>

              <Stack
                direction='row'
                spacing={1.5}
                sx={{ alignItems: 'center', flexWrap: 'wrap' }}
              >
                <TextField
                  size='small'
                  select
                  label={t('scm.supplier_blacklist.k13')}
                  value={severity}
                  onChange={(e) => {
                    const v = e.target.value as BlacklistSeverity;
                    setSeverity(v);
                    if (v === 'hard') setEffectiveTo('');
                  }}
                  sx={{ width: 140 }}
                  disabled={check.alreadyBlocked}
                >
                  <MenuItem value='soft'>{t('scm.supplier_blacklist.k10')}</MenuItem>
                  <MenuItem value='hard'>{t('scm.supplier_blacklist.k9')}</MenuItem>
                </TextField>
                <TextField
                  size='small'
                  select
                  label={t('scm.supplier_blacklist.k12')}
                  value={category}
                  onChange={(e) => setCategory(e.target.value)}
                  sx={{ width: 150 }}
                  disabled={check.alreadyBlocked}
                >
                  {CATEGORIES.map((c) => (
                    <MenuItem
                      key={c}
                      value={c}
                    >
                      {t(`scm.supplier_blacklist.cat_${c}`)}
                    </MenuItem>
                  ))}
                </TextField>
                <TextField
                  size='small'
                  label={t('scm.supplier_blacklist.k52')}
                  placeholder='YYYY-MM-DD'
                  value={effectiveTo}
                  onChange={(e) => setEffectiveTo(e.target.value)}
                  sx={{ width: 160 }}
                  disabled={check.alreadyBlocked || severity === 'hard'}
                />
                <TextField
                  size='small'
                  label={t('scm.supplier_blacklist.k53')}
                  value={reason}
                  onChange={(e) => setReason(e.target.value)}
                  sx={{ minWidth: 360, flex: 1 }}
                  disabled={check.alreadyBlocked}
                />
                <TextField
                  size='small'
                  label={t('scm.supplier_blacklist.k54')}
                  value={owner}
                  onChange={(e) => setOwner(e.target.value)}
                  sx={{ width: 120 }}
                  disabled={check.alreadyBlocked}
                />
                <Button
                  variant='contained'
                  color='error'
                  startIcon={<Ban size={16} />}
                  disabled={busy || !canSubmit}
                  onClick={() => void submit()}
                >
                  {t('scm.supplier_blacklist.k55')}
                </Button>
              </Stack>

              <Typography
                variant='caption'
                color='text.secondary'
              >
                {t('scm.supplier_blacklist.k56')}
              </Typography>
            </>
          ) : null}
        </Stack>
      </DialogContent>
      <DialogActions>
        <Button onClick={onClose}>{t('scm.supplier_blacklist.k29')}</Button>
      </DialogActions>
    </Dialog>
  );
}
