import { useState } from 'react';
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
  Divider,
  Paper,
  Stack,
  Table,
  TableBody,
  TableCell,
  TableHead,
  TableRow,
  Typography,
} from '@mui/material';
import { Building2, Link as LinkIcon, PackageCheck, RefreshCw } from 'lucide-react';
import { useQuery, useQueryClient } from '@tanstack/react-query';
import { scmApi } from '@/api/scm';
import type { OnboardingProfile, SupplierConflict } from '@/api/scm';
import { QUERY_KEYS } from '@/lib/reactQuery';
import { useNotificationStore } from '@/store/notificationStore';
import i18n from '@/i18n';

interface SupplierOnboardingDialogProps {
  open: boolean;
  /** 目标准入单 id；为空时不请求 */
  admissionId: string | null;
  onClose: () => void;
  /** 建档/关联成功后通知外层刷新列表与看板 */
  onChanged?: () => void;
}

const text = (v?: string | number | null) =>
  v === null || v === undefined || v === '' ? '-' : String(v);

/**
 * 供应商建档弹窗（T61）。
 *
 * 准入「已审批 / 已激活」之后真正要做的事：把准入单上的资料落成一条
 * `scm.suppliers` 记录，否则准入走完采购下单选不到这家供应商。
 * 弹窗先把「将写入的档案」摆出来，同名同税号先提示冲突，
 * 冲突时可以直接「关联已有」而不是硬塞重复主数据。
 */
export default function SupplierOnboardingDialog({
  open,
  admissionId,
  onClose,
  onChanged,
}: SupplierOnboardingDialogProps) {
  const queryClient = useQueryClient();
  const { addNotification } = useNotificationStore();
  const [busy, setBusy] = useState(false);

  const t = (k: string, opts?: Record<string, unknown>) =>
    i18n.t(`scm.supplier_onboarding.${k}`, opts) as string;

  const STATUS_LABEL: Record<string, string> = {
    draft: t('k44'),
    pending: t('k45'),
    approved: t('k46'),
    rejected: t('k47'),
    active: t('k48'),
  };

  const CONFLICT_LABEL: Record<string, string> = {
    same_name: t('k49'),
    same_tax_id: t('k50'),
  };

  const profileQuery = useQuery<OnboardingProfile | null>({
    queryKey: ['scm', 'supplier-admissions', 'onboard-profile', admissionId],
    enabled: open && !!admissionId,
    queryFn: async () => {
      if (!admissionId) return null;
      const res = await scmApi.supplierOnboarding.profile(admissionId);
      if (!res.success || !res.data) {
        throw new Error(res.message || t('k40'));
      }
      return res.data;
    },
  });

  const profile = profileQuery.data ?? null;
  const conflicts: SupplierConflict[] = Array.isArray(profile?.conflicts) ? profile!.conflicts : [];
  const admission = profile?.admission;
  const proposed = profile?.proposed;

  const refreshAll = async () => {
    await queryClient.invalidateQueries({
      queryKey: ['scm', 'supplier-admissions'],
      exact: false,
      refetchType: 'active',
    });
    await queryClient.invalidateQueries({
      queryKey: ['scm', 'suppliers'],
      exact: false,
      refetchType: 'active',
    });
    await queryClient.invalidateQueries({
      queryKey: QUERY_KEYS.SCM.OVERVIEW,
      exact: false,
      refetchType: 'active',
    });
  };

  const submitMaterialize = async (existingSupplierId?: string) => {
    if (!admissionId) return;
    setBusy(true);
    try {
      const res = await scmApi.supplierOnboarding.materialize(
        admissionId,
        existingSupplierId ? { existingSupplierId } : {}
      );
      if (res.success && res.data) {
        addNotification({
          type: 'success',
          title: t('k41'),
          message: res.data.message || '',
        });
        await refreshAll();
        onChanged?.();
        onClose();
      } else {
        addNotification({
          type: 'error',
          title: t('k42'),
          message: res.message || '',
        });
      }
    } catch (err) {
      addNotification({
        type: 'error',
        title: t('k42'),
        message: err instanceof Error ? err.message : String(err),
      });
    } finally {
      setBusy(false);
    }
  };

  const busyNow = busy || profileQuery.isFetching;
  const canMaterialize = Boolean(profile?.canMaterialize) && !busy;

  return (
    <Dialog
      open={open}
      onClose={busy ? undefined : onClose}
      maxWidth='md'
      fullWidth
    >
      <DialogTitle sx={{ display: 'flex', alignItems: 'center', gap: 1 }}>
        <Building2 size={20} />
        {t('k0')}
        {admission ? (
          <Chip
            size='small'
            label={STATUS_LABEL[admission.status] ?? admission.status}
            color={admission.status === 'active' ? 'success' : 'warning'}
            sx={{ ml: 1 }}
          />
        ) : null}
        <Box sx={{ flex: 1 }} />
        <Button
          size='small'
          startIcon={<RefreshCw size={16} />}
          onClick={() => profileQuery.refetch()}
          disabled={busyNow}
        >
          {t('k1')}
        </Button>
      </DialogTitle>
      <DialogContent dividers>
        {profileQuery.isLoading ? (
          <Box sx={{ display: 'flex', justifyContent: 'center', py: 6 }}>
            <CircularProgress size={28} />
          </Box>
        ) : profileQuery.isError ? (
          <Alert severity='error'>{(profileQuery.error as Error)?.message || t('k40')}</Alert>
        ) : !profile || !admission || !proposed ? (
          <Alert severity='info'>{t('k43')}</Alert>
        ) : (
          <Stack spacing={2}>
            {profile.blockReason ? (
              <Alert severity={profile.alreadyMaterialized ? 'success' : 'warning'}>
                {profile.blockReason}
                {profile.supplier
                  ? `：${profile.supplier.name}（${text(profile.supplier.code)}）`
                  : ''}
              </Alert>
            ) : null}

            {/* 准入单资料 */}
            <Box>
              <Typography
                variant='subtitle2'
                color='text.secondary'
                sx={{ mb: 1 }}
              >
                {t('k2')}
              </Typography>
              <Paper
                variant='outlined'
                sx={{ p: 2 }}
              >
                <Box
                  sx={{
                    display: 'grid',
                    gridTemplateColumns: { xs: '1fr', sm: 'repeat(3, 1fr)' },
                    gap: 1.5,
                  }}
                >
                  {[
                    [t('k3'), admission.admissionNo],
                    [t('k4'), admission.supplierName],
                    [t('k5'), admission.shortName],
                    [t('k6'), admission.supplierCategory],
                    [t('k7'), admission.riskLevel],
                    [t('k8'), admission.applicant],
                    [t('k9'), admission.contactPerson],
                    [t('k10'), admission.contactPhone],
                    [t('k11'), admission.contactEmail],
                    [t('k12'), admission.taxRegistration],
                    [t('k13'), admission.legalRepresentative],
                    [t('k14'), admission.businessLicense],
                  ].map(([label, value]) => (
                    <Box key={label}>
                      <Typography
                        variant='caption'
                        color='text.secondary'
                      >
                        {label}
                      </Typography>
                      <Typography variant='body2'>{text(value)}</Typography>
                    </Box>
                  ))}
                  <Box sx={{ gridColumn: { xs: '1', sm: 'span 3' } }}>
                    <Typography
                      variant='caption'
                      color='text.secondary'
                    >
                      {t('k15')}
                    </Typography>
                    <Typography variant='body2'>{text(admission.address)}</Typography>
                  </Box>
                </Box>
              </Paper>
            </Box>

            <Divider />

            {/* 将写入的档案 */}
            <Box>
              <Typography
                variant='subtitle2'
                color='text.secondary'
                sx={{ mb: 1 }}
              >
                {t('k16')}
              </Typography>
              <Paper
                variant='outlined'
                sx={{ p: 2 }}
              >
                <Box
                  sx={{
                    display: 'grid',
                    gridTemplateColumns: { xs: '1fr', sm: 'repeat(4, 1fr)' },
                    gap: 1.5,
                  }}
                >
                  {[
                    [t('k17'), proposed.code],
                    [t('k18'), proposed.name],
                    [t('k6'), proposed.category],
                    [t('k7'), proposed.riskLevel],
                  ].map(([label, value]) => (
                    <Box key={label}>
                      <Typography
                        variant='caption'
                        color='text.secondary'
                      >
                        {label}
                      </Typography>
                      <Typography
                        variant='body2'
                        sx={{ fontWeight: 600 }}
                      >
                        {text(value)}
                      </Typography>
                    </Box>
                  ))}
                </Box>
                <Typography
                  variant='caption'
                  color='text.secondary'
                  sx={{ display: 'block', mt: 1.5 }}
                >
                  {t('k19')}
                </Typography>
              </Paper>
            </Box>

            {conflicts.length > 0 ? (
              <Box>
                <Alert
                  severity='warning'
                  sx={{ mb: 1 }}
                >
                  {t('k20', { v1: conflicts.length })}
                </Alert>
                <Table size='small'>
                  <TableHead>
                    <TableRow>
                      <TableCell>{t('k21')}</TableCell>
                      <TableCell>{t('k17')}</TableCell>
                      <TableCell>{t('k22')}</TableCell>
                      <TableCell align='right'>{t('k23')}</TableCell>
                    </TableRow>
                  </TableHead>
                  <TableBody>
                    {conflicts.map((c) => (
                      <TableRow key={`${c.supplierId}-${c.reason}`}>
                        <TableCell>{text(c.supplierName)}</TableCell>
                        <TableCell>{text(c.supplierCode)}</TableCell>
                        <TableCell>
                          <Chip
                            size='small'
                            variant='outlined'
                            label={CONFLICT_LABEL[c.reason] ?? c.reason}
                          />
                        </TableCell>
                        <TableCell align='right'>
                          <Button
                            size='small'
                            startIcon={<LinkIcon size={14} />}
                            disabled={!canMaterialize}
                            onClick={() => submitMaterialize(c.supplierId)}
                          >
                            {t('k24')}
                          </Button>
                        </TableCell>
                      </TableRow>
                    ))}
                  </TableBody>
                </Table>
              </Box>
            ) : null}

            {profile.alreadyMaterialized && profile.supplier ? (
              <Alert
                severity='success'
                icon={<PackageCheck size={20} />}
              >
                {t('k25', {
                  v1: profile.supplier.name,
                  v2: text(profile.supplier.code),
                })}
              </Alert>
            ) : (
              <Alert severity='info'>{t('k26')}</Alert>
            )}
          </Stack>
        )}
      </DialogContent>
      <DialogActions sx={{ px: 3, py: 2 }}>
        <Button
          onClick={onClose}
          disabled={busy}
        >
          {t('k27')}
        </Button>
        <Button
          variant='contained'
          startIcon={
            busy ? (
              <CircularProgress
                size={16}
                color='inherit'
              />
            ) : (
              <Building2 size={16} />
            )
          }
          disabled={!canMaterialize}
          onClick={() => submitMaterialize()}
        >
          {t('k28')}
        </Button>
      </DialogActions>
    </Dialog>
  );
}
