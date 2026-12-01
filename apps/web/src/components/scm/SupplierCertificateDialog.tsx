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
import { AlertTriangle, FileCheck, RefreshCw } from 'lucide-react';
import { alpha } from '@mui/material/styles';
import { supplierCertificateApi } from '@/api/scm/supplierCertificate';
import type { CertBoard, CertRow } from '@/api/scm/supplierCertificate';
import { useTranslation } from 'react-i18next';

interface SupplierCertificateDialogProps {
  open: boolean;
  onClose: () => void;
  /** 从 360 画像带过来的供应商名，打开即筛到这家 */
  focusName?: string | null;
  /** 从 360 明细点某张证照进来：直接打开这张证的续证表单 */
  focusCert?: { no?: string | null; name?: string | null } | null;
}

const CERT_TYPES = ['business_license', 'quality_system', 'environmental', 'safety', 'other'];

/**
 * 供应商资质到期预警（T95）
 *
 * 过期的直接红标并提示进冻结，临期的按 30/60 天分橙黄两级，续证后旧记录自动归档。
 */
export default function SupplierCertificateDialog({
  open,
  onClose,
  focusName,
  focusCert,
}: SupplierCertificateDialogProps) {
  const { t } = useTranslation('scm');
  const [board, setBoard] = useState<CertBoard | null>(null);
  const [loading, setLoading] = useState(false);
  const [focus, setFocus] = useState('');
  const [busy, setBusy] = useState(false);
  const [message, setMessage] = useState<string | null>(null);
  const [errorText, setErrorText] = useState<string | null>(null);
  const [renewTarget, setRenewTarget] = useState<CertRow | null>(null);
  const [form, setForm] = useState({
    certType: 'business_license',
    certNo: '',
    validTo: '',
    issuer: '',
    owner: '李采购',
    note: '',
  });

  const load = async (): Promise<CertBoard | null> => {
    setLoading(true);
    setErrorText(null);
    try {
      const res = await supplierCertificateApi.board();
      if (res.success && res.data) {
        setBoard(res.data);
        return res.data;
      }
      setErrorText(res.message || t('scm.supplier_certificate.k20'));
      return null;
    } catch {
      setErrorText(t('scm.supplier_certificate.k20'));
      return null;
    } finally {
      setLoading(false);
    }
  };

  useEffect(() => {
    if (open) {
      setBoard(null);
      setMessage(null);
      setErrorText(null);
      setFocus(focusName ?? '');
      setRenewTarget(null);
      // T101：从画像明细点某张证照进来，载完台账直接把这张证的续证表单摊开
      void load().then((data) => {
        if (!data || !focusCert) return;
        // 宁可不开，也不能摊开别家公司的证——同名证照撞车时按供应商名兜底校验
        const sameSupplier = (r: CertRow) =>
          focusName ? (r.supplierName ?? '').includes(focusName) : true;
        const hit = data.rows.find((r) => {
          if (focusCert.no && r.certNo === focusCert.no) return sameSupplier(r);
          if (!focusName || !focusCert.name) return false;
          return r.certName === focusCert.name && sameSupplier(r);
        });
        if (hit) openRenew(hit);
      });
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [open]);

  const openRenew = (row: CertRow) => {
    setRenewTarget(row);
    setMessage(null);
    setErrorText(null);
    setForm({
      certType: row.certType,
      certNo: '',
      validTo: '',
      issuer: row.issuer ?? '',
      owner: row.owner ?? '李采购',
      note: '',
    });
  };

  const submitRenew = async () => {
    if (!renewTarget) return;
    if (!form.validTo) {
      setErrorText(t('scm.supplier_certificate.k21'));
      return;
    }
    setBusy(true);
    setErrorText(null);
    try {
      const res = await supplierCertificateApi.register(renewTarget.supplierId, {
        certType: form.certType,
        certName: renewTarget.certName,
        certNo: form.certNo.trim() || undefined,
        issuer: form.issuer.trim() || undefined,
        validTo: form.validTo,
        owner: form.owner.trim() || undefined,
        note: form.note.trim() || undefined,
        supersedesId: renewTarget.id,
      });
      if (res.success) {
        setMessage(t('scm.supplier_certificate.k22', { name: renewTarget.supplierName ?? '' }));
        setRenewTarget(null);
        await load();
      } else {
        setErrorText(res.message || t('scm.supplier_certificate.k23'));
      }
    } catch {
      setErrorText(t('scm.supplier_certificate.k23'));
    } finally {
      setBusy(false);
    }
  };

  const levelChip = (row: CertRow) => {
    if (row.status === 'expired') {
      return <Chip size='small' color='error' label={t('scm.supplier_certificate.k8')} />;
    }
    if (row.alertLevel === 'orange') {
      return <Chip size='small' color='warning' label={t('scm.supplier_certificate.k9')} />;
    }
    if (row.alertLevel === 'yellow') {
      return (
        <Chip
          size='small'
          sx={(theme) => ({ bgcolor: alpha(theme.palette.warning.main, 0.12), color: 'warning.dark' })}
          label={t('scm.supplier_certificate.k10')}
        />
      );
    }
    return <Chip size='small' variant='outlined' label={t('scm.supplier_certificate.k11')} />;
  };

  const keyword = focus.trim();
  const focusRows = board
    ? keyword
      ? board.rows.filter((r) => (r.supplierName ?? '').includes(keyword))
      : board.rows
    : [];
  const focusMissing = board
    ? keyword
      ? board.missing.filter((m) => (m.supplierName ?? '').includes(keyword))
      : board.missing
    : [];

  return (
    <Dialog
      open={open}
      onClose={onClose}
      maxWidth={false}
      fullWidth
      sx={{ '& .MuiDialog-paper': { width: 1180, maxWidth: 'calc(100vw - 80px)' } }}
    >
      <DialogTitle>
        <Stack direction='row' spacing={1} sx={{ alignItems: 'center' }}>
          <FileCheck size={18} />
          <Typography variant='h6' component='span'>
            {t('scm.supplier_certificate.k1')}
          </Typography>
          <Typography variant='caption' color='text.secondary'>
            {t('scm.supplier_certificate.k2')}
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
                <Stack direction='row' spacing={1} sx={{ alignItems: 'center' }}>
                  <TextField
                    size='small'
                    label={t('scm.supplier_certificate.k41')}
                    value={focus}
                    onChange={(e) => setFocus(e.target.value)}
                    sx={{ width: 260 }}
                  />
                  {focus.trim() ? (
                    <Typography variant='caption' color='text.secondary'>
                      {t('scm.supplier_certificate.k42', { name: focus.trim(), count: focusRows.length })}
                    </Typography>
                  ) : null}
                </Stack>

                <Stack direction='row' spacing={2} sx={{ flexWrap: 'wrap' }}>
                  {[
                    { label: t('scm.supplier_certificate.k3'), value: board.validCount, color: 'text.primary' },
                    { label: t('scm.supplier_certificate.k4'), value: board.expiringCount, color: 'warning.dark' },
                    { label: t('scm.supplier_certificate.k5'), value: board.expiredCount, color: 'error.main' },
                    { label: t('scm.supplier_certificate.k6'), value: board.missing.length, color: 'text.secondary' },
                  ].map((card) => (
                    <Box
                      key={card.label}
                      sx={{
                        border: '1px solid',
                        borderColor: 'divider',
                        borderRadius: 1,
                        px: 2,
                        py: 1.25,
                        minWidth: 150,
                      }}
                    >
                      <Typography variant='caption' color='text.secondary'>
                        {card.label}
                      </Typography>
                      <Typography variant='h6' sx={{ color: card.color }}>
                        {card.value}
                      </Typography>
                    </Box>
                  ))}
                </Stack>

                {board.expiredCount > 0 ? (
                  <Alert severity='error' icon={<AlertTriangle size={18} />}>
                    {t('scm.supplier_certificate.k12', { count: board.expiredCount })}
                  </Alert>
                ) : null}

                <TableContainer>
                  <Table size='small'>
                    <TableHead>
                      <TableRow>
                        <TableCell sx={{ whiteSpace: 'nowrap' }}>
                          {t('scm.supplier_certificate.k13')}
                        </TableCell>
                        <TableCell sx={{ whiteSpace: 'nowrap' }}>
                          {t('scm.supplier_certificate.k14')}
                        </TableCell>
                        <TableCell sx={{ whiteSpace: 'nowrap' }}>
                          {t('scm.supplier_certificate.k15')}
                        </TableCell>
                        <TableCell sx={{ whiteSpace: 'nowrap' }}>
                          {t('scm.supplier_certificate.k16')}
                        </TableCell>
                        <TableCell align='right' sx={{ whiteSpace: 'nowrap' }}>
                          {t('scm.supplier_certificate.k17')}
                        </TableCell>
                        <TableCell align='right' sx={{ whiteSpace: 'nowrap' }}>
                          {t('scm.supplier_certificate.k18')}
                        </TableCell>
                        <TableCell align='right' />
                      </TableRow>
                    </TableHead>
                    <TableBody>
                      {focusRows.map((row) => (
                        <TableRow key={row.id} hover>
                          <TableCell sx={{ minWidth: 190 }}>
                            <Typography variant='body2' noWrap>
                              {row.supplierName ?? '-'}
                            </Typography>
                            <Typography variant='caption' color='text.secondary' noWrap>
                              {row.owner ?? '-'}
                              {row.freezeLevel
                                ? ` · ${t('scm.supplier_certificate.k19', { level: row.freezeLevel })}`
                                : ''}
                            </Typography>
                          </TableCell>
                          <TableCell sx={{ whiteSpace: 'nowrap' }}>{row.certName}</TableCell>
                          <TableCell sx={{ whiteSpace: 'nowrap' }}>
                            <Typography variant='caption' color='text.secondary'>
                              {row.certNo ?? '-'}
                            </Typography>
                          </TableCell>
                          <TableCell sx={{ whiteSpace: 'nowrap' }}>{row.validTo}</TableCell>
                          <TableCell align='right' sx={{ whiteSpace: 'nowrap' }}>
                            <Typography
                              variant='body2'
                              sx={{
                                color:
                                  row.daysLeft < 0
                                    ? 'error.main'
                                    : row.daysLeft <= 30
                                      ? 'warning.dark'
                                      : 'text.primary',
                                fontWeight: row.daysLeft <= 30 ? 600 : 400,
                              }}
                            >
                              {row.daysLeft < 0
                                ? t('scm.supplier_certificate.k24', { days: -row.daysLeft })
                                : t('scm.supplier_certificate.k25', { days: row.daysLeft })}
                            </Typography>
                          </TableCell>
                          <TableCell align='right'>{levelChip(row)}</TableCell>
                          <TableCell align='right'>
                            <Button
                              size='small'
                              variant='outlined'
                              sx={{ whiteSpace: 'nowrap' }}
                              onClick={() => openRenew(row)}
                            >
                              {t('scm.supplier_certificate.k26')}
                            </Button>
                          </TableCell>
                        </TableRow>
                      ))}
                      {focusRows.length === 0 ? (
                        <TableRow>
                          <TableCell colSpan={7} align='center' sx={{ py: 4 }}>
                            <Typography variant='body2' color='text.secondary'>
                              {keyword
                                ? t('scm.supplier_certificate.k43', { name: keyword })
                                : t('scm.supplier_certificate.k27')}
                            </Typography>
                          </TableCell>
                        </TableRow>
                      ) : null}
                    </TableBody>
                  </Table>
                </TableContainer>

                {focusMissing.length > 0 ? (
                  <Box>
                    <Typography variant='subtitle2' sx={{ mb: 0.5 }}>
                      {t('scm.supplier_certificate.k28', { count: focusMissing.length })}
                    </Typography>
                    <Typography variant='caption' color='text.secondary'>
                      {focusMissing
                        .slice(0, 8)
                        .map((m) => m.supplierName ?? '-')
                        .join('、')}
                      {focusMissing.length > 8 ? ' …' : ''}
                    </Typography>
                  </Box>
                ) : null}
              </>
            ) : null}
          </Stack>
        )}
      </DialogContent>
      <DialogActions>
        <Typography variant='caption' color='text.secondary' sx={{ flex: 1, ml: 1 }}>
          {t('scm.supplier_certificate.k29')}
        </Typography>
        <Button size='small' startIcon={<RefreshCw size={14} />} onClick={() => void load()}>
          {t('scm.supplier_certificate.k30')}
        </Button>
        <Button onClick={onClose}>{t('scm.supplier_certificate.k31')}</Button>
      </DialogActions>

      <Dialog open={renewTarget !== null} onClose={() => setRenewTarget(null)} maxWidth='sm' fullWidth>
        <DialogTitle>{t('scm.supplier_certificate.k32')}</DialogTitle>
        <DialogContent dividers>
          <Stack spacing={2}>
            <Alert severity='info'>
              {t('scm.supplier_certificate.k33', {
                name: renewTarget?.supplierName ?? '',
                cert: renewTarget?.certName ?? '',
                old: renewTarget?.validTo ?? '',
              })}
            </Alert>
            <TextField
              select
              size='small'
              label={t('scm.supplier_certificate.k34')}
              value={form.certType}
              onChange={(e) => setForm({ ...form, certType: e.target.value })}
            >
              {CERT_TYPES.map((v) => (
                <MenuItem key={v} value={v}>
                  {t(`scm.supplier_certificate.t_${v}`)}
                </MenuItem>
              ))}
            </TextField>
            <Stack direction='row' spacing={2}>
              <TextField
                size='small'
                label={t('scm.supplier_certificate.k35')}
                value={form.certNo}
                onChange={(e) => setForm({ ...form, certNo: e.target.value })}
                fullWidth
              />
              <TextField
                size='small'
                label={t('scm.supplier_certificate.k36')}
                placeholder='YYYY-MM-DD'
                value={form.validTo}
                onChange={(e) => setForm({ ...form, validTo: e.target.value })}
                sx={{ width: 200 }}
              />
            </Stack>
            <Stack direction='row' spacing={2}>
              <TextField
                size='small'
                label={t('scm.supplier_certificate.k37')}
                value={form.issuer}
                onChange={(e) => setForm({ ...form, issuer: e.target.value })}
                fullWidth
              />
              <TextField
                size='small'
                label={t('scm.supplier_certificate.k38')}
                value={form.owner}
                onChange={(e) => setForm({ ...form, owner: e.target.value })}
                sx={{ width: 160 }}
              />
            </Stack>
            <TextField
              size='small'
              label={t('scm.supplier_certificate.k39')}
              value={form.note}
              onChange={(e) => setForm({ ...form, note: e.target.value })}
              fullWidth
              multiline
              minRows={2}
            />
          </Stack>
        </DialogContent>
        <DialogActions>
          <Button onClick={() => setRenewTarget(null)}>{t('scm.supplier_certificate.k31')}</Button>
          <Button variant='contained' disabled={busy} onClick={() => void submitRenew()}>
            {t('scm.supplier_certificate.k40')}
          </Button>
        </DialogActions>
      </Dialog>
    </Dialog>
  );
}
