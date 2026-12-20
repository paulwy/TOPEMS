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
import { supplierCertificateRequestApi } from '@/api/scm/supplierCertificateRequest';
import type { CertRequest, CertRequestBoard } from '@/api/scm/supplierCertificateRequest';
import { useTranslation } from 'react-i18next';
import { useAuth } from '@/hooks/useAuth';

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
  const { user } = useAuth();
  const currentOwner = user?.name || user?.username || '';
  const [board, setBoard] = useState<CertBoard | null>(null);
  const [loading, setLoading] = useState(false);
  const [focus, setFocus] = useState('');
  const [busy, setBusy] = useState(false);
  const [message, setMessage] = useState<string | null>(null);
  const [errorText, setErrorText] = useState<string | null>(null);
  // T102：登记表单同时服务"续证"和"从未登记直接补录"，所以不能只存 CertRow
  const [certTarget, setCertTarget] = useState<{
    id?: string;
    requestId?: string;
    supplierId: string;
    supplierName?: string | null;
    certName: string;
    certType: string;
    oldValidTo?: string | null;
  } | null>(null);
  const [requests, setRequests] = useState<CertRequestBoard | null>(null);
  const [requestTarget, setRequestTarget] = useState<{
    supplierId: string;
    supplierName?: string | null;
    certName: string;
    certType: string;
  } | null>(null);
  const [requestForm, setRequestForm] = useState({
    owner: currentOwner,
    dueDate: '',
    note: '',
  });
  const [requestBusy, setRequestBusy] = useState(false);
  const [closeTarget, setCloseTarget] = useState<CertRequest | null>(null);
  const [closeNote, setCloseNote] = useState('');
  const [closeBusy, setCloseBusy] = useState(false);
  const [form, setForm] = useState({
    certType: 'business_license',
    certNo: '',
    validTo: '',
    issuer: '',
    owner: currentOwner,
    note: '',
  });

  const load = async (): Promise<CertBoard | null> => {
    setLoading(true);
    setErrorText(null);
    try {
      const [res, reqRes] = await Promise.all([
        supplierCertificateApi.board(),
        supplierCertificateRequestApi.board().catch(() => null),
      ]);
      if (reqRes?.success && reqRes.data) {
        setRequests(reqRes.data);
      }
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
      setCertTarget(null);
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
  }, [open]);

  const openRenew = (row: CertRow) => {
    setCertTarget({
      id: row.id,
      supplierId: row.supplierId,
      supplierName: row.supplierName,
      certName: row.certName,
      certType: row.certType,
      oldValidTo: row.validTo,
    });
    setMessage(null);
    setErrorText(null);
    setForm({
      certType: row.certType,
      certNo: '',
      validTo: '',
      issuer: row.issuer ?? '',
      owner: row.owner ?? '',
      note: '',
    });
  };

  const submitRenew = async () => {
    if (!certTarget) return;
    if (!form.validTo) {
      setErrorText(t('scm.supplier_certificate.k21'));
      return;
    }
    setBusy(true);
    setErrorText(null);
    try {
      const res = await supplierCertificateApi.register(certTarget.supplierId, {
        certType: form.certType,
        certName: certTarget.certName,
        certNo: form.certNo.trim() || undefined,
        issuer: form.issuer.trim() || undefined,
        validTo: form.validTo,
        owner: form.owner.trim() || undefined,
        note: form.note.trim() || undefined,
        supersedesId: certTarget.id,
      });
      if (res.success) {
        // 从催办一路点进来的，登记完就把这条催办收口，不用再回台账点一次
        if (certTarget.requestId && res.data?.certificate?.id) {
          await supplierCertificateRequestApi.close(certTarget.requestId, {
            status: 'done',
            certificateId: res.data.certificate.id,
          });
        }
        setMessage(t('scm.supplier_certificate.k22', { name: certTarget.supplierName ?? '' }));
        setCertTarget(null);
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

  // 未登记的直接进登记表单：不用先去别处建供应商上下文
  const openRegister = (supplier: {
    supplierId: string;
    supplierName?: string | null;
    certName?: string;
    requestId?: string;
  }) => {
    setCertTarget({
      requestId: supplier.requestId,
      supplierId: supplier.supplierId,
      supplierName: supplier.supplierName,
      certName: supplier.certName ?? t('scm.supplier_cert_request.default_business_license'),
      certType: 'business_license',
      oldValidTo: null,
    });
    setMessage(null);
    setErrorText(null);
    setForm({
      certType: 'business_license',
      certNo: '',
      validTo: '',
      issuer: '',
      owner: currentOwner,
      note: '',
    });
  };

  const submitRequest = async () => {
    if (!requestTarget) return;
    setRequestBusy(true);
    setErrorText(null);
    try {
      const res = await supplierCertificateRequestApi.create(requestTarget.supplierId, {
        certType: requestTarget.certType,
        certName: requestTarget.certName,
        owner: requestForm.owner.trim() || undefined,
        dueDate: requestForm.dueDate.trim() || undefined,
        note: requestForm.note.trim() || undefined,
      });
      if (res.success) {
        setMessage(res.message || t('scm.supplier_cert_request.k30'));
        setRequestTarget(null);
        await load();
      } else {
        setErrorText(res.message || t('scm.supplier_cert_request.k13'));
      }
    } catch {
      setErrorText(t('scm.supplier_cert_request.k13'));
    } finally {
      setRequestBusy(false);
    }
  };

  const submitClose = async () => {
    if (!closeTarget) return;
    if (closeNote.trim().length < 2) {
      setErrorText(t('scm.supplier_cert_request.k32'));
      return;
    }
    setCloseBusy(true);
    setErrorText(null);
    try {
      const res = await supplierCertificateRequestApi.close(closeTarget.id, {
        status: 'waived',
        note: closeNote.trim(),
      });
      if (res.success) {
        setMessage(t('scm.supplier_cert_request.k33'));
        setCloseTarget(null);
        setCloseNote('');
        await load();
      } else {
        setErrorText(res.message || t('scm.supplier_cert_request.k34'));
      }
    } catch {
      setErrorText(t('scm.supplier_cert_request.k34'));
    } finally {
      setCloseBusy(false);
    }
  };

  const levelChip = (row: CertRow) => {
    if (row.status === 'expired') {
      return (
        <Chip
          size='small'
          color='error'
          label={t('scm.supplier_certificate.k8')}
        />
      );
    }
    if (row.alertLevel === 'orange') {
      return (
        <Chip
          size='small'
          color='warning'
          label={t('scm.supplier_certificate.k9')}
        />
      );
    }
    if (row.alertLevel === 'yellow') {
      return (
        <Chip
          size='small'
          sx={(theme) => ({
            bgcolor: alpha(theme.palette.warning.main, 0.12),
            color: 'warning.dark',
          })}
          label={t('scm.supplier_certificate.k10')}
        />
      );
    }
    return (
      <Chip
        size='small'
        variant='outlined'
        label={t('scm.supplier_certificate.k11')}
      />
    );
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
        <Stack
          direction='row'
          spacing={1}
          sx={{ alignItems: 'center' }}
        >
          <FileCheck size={18} />
          <Typography
            variant='h6'
            component='span'
          >
            {t('scm.supplier_certificate.k1')}
          </Typography>
          <Typography
            variant='caption'
            color='text.secondary'
          >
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
                <Stack
                  direction='row'
                  spacing={1}
                  sx={{ alignItems: 'center' }}
                >
                  <TextField
                    size='small'
                    label={t('scm.supplier_certificate.k41')}
                    value={focus}
                    onChange={(e) => setFocus(e.target.value)}
                    sx={{ width: 260 }}
                  />
                  {focus.trim() ? (
                    <Typography
                      variant='caption'
                      color='text.secondary'
                    >
                      {t('scm.supplier_certificate.k42', {
                        name: focus.trim(),
                        count: focusRows.length,
                      })}
                    </Typography>
                  ) : null}
                </Stack>

                <Stack
                  direction='row'
                  spacing={2}
                  sx={{ flexWrap: 'wrap' }}
                >
                  {[
                    {
                      label: t('scm.supplier_certificate.k3'),
                      value: board.validCount,
                      color: 'text.primary',
                    },
                    {
                      label: t('scm.supplier_certificate.k4'),
                      value: board.expiringCount,
                      color: 'warning.dark',
                    },
                    {
                      label: t('scm.supplier_certificate.k5'),
                      value: board.expiredCount,
                      color: 'error.main',
                    },
                    {
                      label: t('scm.supplier_certificate.k6'),
                      value: board.missingTotal ?? board.missing.length,
                      color: 'text.secondary',
                    },
                  ].map((card) => (
                    <Box
                      key={card.label}
                      sx={{
                        border: '1px solid',
                        borderColor: 'divider',
                        borderRadius: 'var(--radius-sm, 4px)',
                        px: 2,
                        py: 1.25,
                        minWidth: 150,
                      }}
                    >
                      <Typography
                        variant='caption'
                        color='text.secondary'
                      >
                        {card.label}
                      </Typography>
                      <Typography
                        variant='h6'
                        sx={{ color: card.color }}
                      >
                        {card.value}
                      </Typography>
                    </Box>
                  ))}
                </Stack>

                {board.expiredCount > 0 ? (
                  <Alert
                    severity='error'
                    icon={<AlertTriangle size={18} />}
                  >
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
                        <TableCell
                          align='right'
                          sx={{ whiteSpace: 'nowrap' }}
                        >
                          {t('scm.supplier_certificate.k17')}
                        </TableCell>
                        <TableCell
                          align='right'
                          sx={{ whiteSpace: 'nowrap' }}
                        >
                          {t('scm.supplier_certificate.k18')}
                        </TableCell>
                        <TableCell align='right' />
                      </TableRow>
                    </TableHead>
                    <TableBody>
                      {focusRows.map((row) => (
                        <TableRow
                          key={row.id}
                          hover
                        >
                          <TableCell sx={{ minWidth: 190 }}>
                            <Typography
                              variant='body2'
                              noWrap
                            >
                              {row.supplierName ?? '-'}
                            </Typography>
                            <Typography
                              variant='caption'
                              color='text.secondary'
                              noWrap
                            >
                              {row.owner ?? '-'}
                              {row.freezeLevel
                                ? ` · ${t('scm.supplier_certificate.k19', { level: row.freezeLevel })}`
                                : ''}
                            </Typography>
                          </TableCell>
                          <TableCell sx={{ whiteSpace: 'nowrap' }}>{row.certName}</TableCell>
                          <TableCell sx={{ whiteSpace: 'nowrap' }}>
                            <Typography
                              variant='caption'
                              color='text.secondary'
                            >
                              {row.certNo ?? '-'}
                            </Typography>
                          </TableCell>
                          <TableCell sx={{ whiteSpace: 'nowrap' }}>{row.validTo}</TableCell>
                          <TableCell
                            align='right'
                            sx={{ whiteSpace: 'nowrap' }}
                          >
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
                          <TableCell
                            colSpan={7}
                            align='center'
                            sx={{ py: 4 }}
                          >
                            <Typography
                              variant='body2'
                              color='text.secondary'
                            >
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
                    <Stack
                      direction='row'
                      spacing={1}
                      sx={{ alignItems: 'baseline', mb: 0.5 }}
                    >
                      <Typography variant='subtitle2'>
                        {t('scm.supplier_certificate.k28', {
                          count: focusMissing.length,
                          total: board.missingTotal ?? focusMissing.length,
                        })}
                      </Typography>
                      <Typography
                        variant='caption'
                        color='text.secondary'
                      >
                        {t('scm.supplier_cert_request.k2')}
                      </Typography>
                    </Stack>
                    <TableContainer sx={{ maxHeight: 260 }}>
                      <Table
                        size='small'
                        stickyHeader
                      >
                        <TableHead>
                          <TableRow>
                            <TableCell>{t('scm.supplier_cert_request.k3')}</TableCell>
                            <TableCell>{t('scm.supplier_cert_request.k4')}</TableCell>
                            <TableCell>{t('scm.supplier_cert_request.k5')}</TableCell>
                            <TableCell align='right' />
                          </TableRow>
                        </TableHead>
                        <TableBody>
                          {focusMissing.map((m) => (
                            <TableRow
                              key={m.supplierId}
                              hover
                            >
                              <TableCell sx={{ minWidth: 200 }}>
                                <Typography
                                  variant='body2'
                                  noWrap
                                >
                                  {m.supplierName ?? '-'}
                                </Typography>
                              </TableCell>
                              <TableCell>
                                <Typography
                                  variant='caption'
                                  color='text.secondary'
                                >
                                  {m.supplierStatus === 'active'
                                    ? t('scm.supplier_cert_request.k6')
                                    : t('scm.supplier_cert_request.k7')}
                                </Typography>
                              </TableCell>
                              <TableCell>
                                {m.requestId ? (
                                  <Stack
                                    spacing={0.25}
                                    sx={{ alignItems: 'flex-start' }}
                                  >
                                    <Chip
                                      size='small'
                                      sx={{ width: 'fit-content' }}
                                      color={m.requestOverdueDays > 0 ? 'error' : 'info'}
                                      label={
                                        m.requestOverdueDays > 0
                                          ? t('scm.supplier_cert_request.k8', {
                                              n: m.requestOverdueDays,
                                            })
                                          : t('scm.supplier_cert_request.k9', {
                                              date: m.requestDueDate ?? '-',
                                            })
                                      }
                                    />
                                    <Typography
                                      variant='caption'
                                      color='text.secondary'
                                    >
                                      {m.requestOwner ?? '-'}
                                    </Typography>
                                  </Stack>
                                ) : (
                                  <Typography
                                    variant='caption'
                                    color='text.secondary'
                                  >
                                    {t('scm.supplier_cert_request.k10')}
                                  </Typography>
                                )}
                              </TableCell>
                              <TableCell
                                align='right'
                                sx={{ whiteSpace: 'nowrap' }}
                              >
                                <Button
                                  size='small'
                                  onClick={() =>
                                    openRegister({
                                      supplierId: m.supplierId,
                                      supplierName: m.supplierName,
                                      requestId: m.requestId ?? undefined,
                                    })
                                  }
                                >
                                  {t('scm.supplier_cert_request.k11')}
                                </Button>
                                {m.requestId ? null : (
                                  <Button
                                    size='small'
                                    onClick={() => {
                                      setRequestTarget({
                                        supplierId: m.supplierId,
                                        supplierName: m.supplierName,
                                        certName: t(
                                          'scm.supplier_cert_request.default_business_license'
                                        ),
                                        certType: 'business_license',
                                      });
                                      setRequestForm({
                                        owner: currentOwner,
                                        dueDate: '',
                                        note: '',
                                      });
                                    }}
                                  >
                                    {t('scm.supplier_cert_request.k12')}
                                  </Button>
                                )}
                              </TableCell>
                            </TableRow>
                          ))}
                        </TableBody>
                      </Table>
                    </TableContainer>
                  </Box>
                ) : null}

                {requests && requests.openCount + requests.doneCount > 0 ? (
                  <Box>
                    <Stack
                      direction='row'
                      spacing={1}
                      sx={{ alignItems: 'baseline', mb: 0.5 }}
                    >
                      <Typography variant='subtitle2'>
                        {t('scm.supplier_cert_request.k13')}
                      </Typography>
                      <Typography
                        variant='caption'
                        color='text.secondary'
                      >
                        {t('scm.supplier_cert_request.k14', {
                          open: requests.openCount,
                          overdue: requests.overdueCount,
                          done: requests.doneCount,
                        })}
                      </Typography>
                    </Stack>
                    <TableContainer sx={{ maxHeight: 240 }}>
                      <Table
                        size='small'
                        stickyHeader
                      >
                        <TableHead>
                          <TableRow>
                            <TableCell>{t('scm.supplier_cert_request.k3')}</TableCell>
                            <TableCell>{t('scm.supplier_cert_request.k15')}</TableCell>
                            <TableCell>{t('scm.supplier_cert_request.k16')}</TableCell>
                            <TableCell>{t('scm.supplier_cert_request.k17')}</TableCell>
                            <TableCell align='right' />
                          </TableRow>
                        </TableHead>
                        <TableBody>
                          {(requests.items ?? []).slice(0, 10).map((r) => (
                            <TableRow
                              key={r.id}
                              hover
                            >
                              <TableCell sx={{ minWidth: 180 }}>
                                <Typography
                                  variant='body2'
                                  noWrap
                                >
                                  {r.supplierName ?? '-'}
                                </Typography>
                              </TableCell>
                              <TableCell>
                                <Typography variant='caption'>{r.certName}</Typography>
                              </TableCell>
                              <TableCell>
                                <Typography variant='caption'>{r.owner ?? '-'}</Typography>
                              </TableCell>
                              <TableCell>
                                {r.status === 'open' ? (
                                  <Chip
                                    size='small'
                                    sx={{ width: 'fit-content' }}
                                    color={r.overdueDays > 0 ? 'error' : 'info'}
                                    label={
                                      r.overdueDays > 0
                                        ? t('scm.supplier_cert_request.k8', { n: r.overdueDays })
                                        : t('scm.supplier_cert_request.k9', {
                                            date: r.dueDate ?? '-',
                                          })
                                    }
                                  />
                                ) : (
                                  <Chip
                                    size='small'
                                    variant='outlined'
                                    label={
                                      r.status === 'done'
                                        ? t('scm.supplier_cert_request.k18')
                                        : t('scm.supplier_cert_request.k19')
                                    }
                                  />
                                )}
                              </TableCell>
                              <TableCell
                                align='right'
                                sx={{ whiteSpace: 'nowrap' }}
                              >
                                {r.status === 'open' ? (
                                  <>
                                    <Button
                                      size='small'
                                      onClick={() =>
                                        openRegister({
                                          supplierId: r.supplierId,
                                          supplierName: r.supplierName,
                                          certName: r.certName,
                                          requestId: r.id,
                                        })
                                      }
                                    >
                                      {t('scm.supplier_cert_request.k11')}
                                    </Button>
                                    <Button
                                      size='small'
                                      onClick={() => {
                                        setCloseTarget(r);
                                        setCloseNote('');
                                      }}
                                    >
                                      {t('scm.supplier_cert_request.k20')}
                                    </Button>
                                  </>
                                ) : null}
                              </TableCell>
                            </TableRow>
                          ))}
                        </TableBody>
                      </Table>
                    </TableContainer>
                  </Box>
                ) : null}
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
          {t('scm.supplier_certificate.k29')}
        </Typography>
        <Button
          size='small'
          startIcon={<RefreshCw size={14} />}
          onClick={() => void load()}
        >
          {t('scm.supplier_certificate.k30')}
        </Button>
        <Button onClick={onClose}>{t('scm.supplier_certificate.k31')}</Button>
      </DialogActions>

      <Dialog
        open={requestTarget !== null}
        onClose={() => setRequestTarget(null)}
        maxWidth='sm'
        fullWidth
      >
        <DialogTitle>{t('scm.supplier_cert_request.k21')}</DialogTitle>
        <DialogContent dividers>
          <Stack spacing={2}>
            <Alert severity='info'>
              {t('scm.supplier_cert_request.k22', {
                name: requestTarget?.supplierName ?? '',
                cert: requestTarget?.certName ?? '',
              })}
            </Alert>
            <Stack
              direction='row'
              spacing={2}
            >
              <TextField
                size='small'
                label={t('scm.supplier_cert_request.k16')}
                value={requestForm.owner}
                onChange={(e) => setRequestForm({ ...requestForm, owner: e.target.value })}
                fullWidth
              />
              <TextField
                size='small'
                label={t('scm.supplier_cert_request.k17')}
                placeholder='YYYY-MM-DD'
                helperText={t('scm.supplier_cert_request.k23')}
                value={requestForm.dueDate}
                onChange={(e) => setRequestForm({ ...requestForm, dueDate: e.target.value })}
                sx={{ width: 220 }}
              />
            </Stack>
            <TextField
              size='small'
              label={t('scm.supplier_cert_request.k24')}
              value={requestForm.note}
              onChange={(e) => setRequestForm({ ...requestForm, note: e.target.value })}
              fullWidth
              multiline
              minRows={2}
            />
          </Stack>
        </DialogContent>
        <DialogActions>
          <Button onClick={() => setRequestTarget(null)}>
            {t('scm.supplier_cert_request.k27')}
          </Button>
          <Button
            variant='contained'
            disabled={requestBusy}
            onClick={() => void submitRequest()}
          >
            {t('scm.supplier_cert_request.k21')}
          </Button>
        </DialogActions>
      </Dialog>

      <Dialog
        open={closeTarget !== null}
        onClose={() => setCloseTarget(null)}
        maxWidth='xs'
        fullWidth
      >
        <DialogTitle>{t('scm.supplier_cert_request.k20')}</DialogTitle>
        <DialogContent dividers>
          <Stack spacing={2}>
            <Alert severity='warning'>
              {t('scm.supplier_cert_request.k28', {
                name: closeTarget?.supplierName ?? '',
                cert: closeTarget?.certName ?? '',
              })}
            </Alert>
            <TextField
              size='small'
              label={t('scm.supplier_cert_request.k24')}
              value={closeNote}
              onChange={(e) => setCloseNote(e.target.value)}
              fullWidth
              multiline
              minRows={2}
            />
          </Stack>
        </DialogContent>
        <DialogActions>
          <Button onClick={() => setCloseTarget(null)}>{t('scm.supplier_cert_request.k27')}</Button>
          <Button
            variant='contained'
            disabled={closeBusy}
            onClick={() => void submitClose()}
          >
            {t('scm.supplier_cert_request.k29')}
          </Button>
        </DialogActions>
      </Dialog>

      <Dialog
        open={certTarget !== null}
        onClose={() => setCertTarget(null)}
        maxWidth='sm'
        fullWidth
      >
        <DialogTitle>
          {certTarget?.id ? t('scm.supplier_certificate.k32') : t('scm.supplier_cert_request.k25')}
        </DialogTitle>
        <DialogContent dividers>
          <Stack spacing={2}>
            <Alert severity='info'>
              {certTarget?.id
                ? t('scm.supplier_certificate.k33', {
                    name: certTarget?.supplierName ?? '',
                    cert: certTarget?.certName ?? '',
                    old: certTarget?.oldValidTo ?? '',
                  })
                : t('scm.supplier_cert_request.k26', {
                    name: certTarget?.supplierName ?? '',
                    cert: certTarget?.certName ?? '',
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
                <MenuItem
                  key={v}
                  value={v}
                >
                  {t(`scm.supplier_certificate.t_${v}`)}
                </MenuItem>
              ))}
            </TextField>
            <Stack
              direction='row'
              spacing={2}
            >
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
            <Stack
              direction='row'
              spacing={2}
            >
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
          <Button onClick={() => setCertTarget(null)}>{t('scm.supplier_certificate.k31')}</Button>
          <Button
            variant='contained'
            disabled={busy}
            onClick={() => void submitRenew()}
          >
            {t('scm.supplier_certificate.k40')}
          </Button>
        </DialogActions>
      </Dialog>
    </Dialog>
  );
}
