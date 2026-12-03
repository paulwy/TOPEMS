import { useEffect, useMemo, useState } from 'react';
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
  Divider,
  Paper,
  Stack,
  Table,
  TableBody,
  TableCell,
  TableHead,
  TableRow,
  TextField,
  Typography,
} from '@mui/material';
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { Scale } from 'lucide-react';
import { quotaAllocationApi } from '@/api/scm/quotaAllocation';
import type {
  AllocationPreview,
  AllocationResult,
  QuotaCandidate,
} from '@/api/scm/quotaAllocation';
import { useNotificationStore } from '@/store/notificationStore';
import { useTranslation } from 'react-i18next';

interface QuotaAllocationDialogProps {
  open: boolean;
  onClose: () => void;
  /** 生成成功后回调，外层刷新供应商物料列表 */
  onCreated?: (result: AllocationResult) => void;
}

const num = (v?: number | null, digits = 3) =>
  v === null || v === undefined
    ? '-'
    : v.toLocaleString('zh-CN', { maximumFractionDigits: digits });

/**
 * 按配额分单（T82）
 *
 * 选物料 + 填需求数量 → 后端按 quota_percentage 拆分 → 预览每家供应商的份额与金额
 * → 确认后一次生成多张草稿采购订单（同 allocationGroup）。
 */
export default function QuotaAllocationDialog({
  open,
  onClose,
  onCreated,
}: QuotaAllocationDialogProps) {
  const { t } = useTranslation('scm');
  const { addNotification } = useNotificationStore();
  const queryClient = useQueryClient();

  const [material, setMaterial] = useState<QuotaCandidate | null>(null);
  const [quantityText, setQuantityText] = useState('');
  const [respectMinOrder, setRespectMinOrder] = useState(true);
  const [expectedDate, setExpectedDate] = useState('');
  const [remarks, setRemarks] = useState('');
  const [preview, setPreview] = useState<AllocationPreview | null>(null);
  const [result, setResult] = useState<AllocationResult | null>(null);
  const [error, setError] = useState<string | null>(null);

  const quantity = Number(quantityText);
  const quantityValid = Number.isFinite(quantity) && quantity > 0;

  const candidatesQuery = useQuery({
    queryKey: ['scm', 'quota-allocation', 'candidates'],
    queryFn: async () => {
      const res = await quotaAllocationApi.candidates();
      return res.success ? (res.data ?? []) : [];
    },
    enabled: open,
  });

  useEffect(() => {
    if (!open) {
      setMaterial(null);
      setQuantityText('');
      setRespectMinOrder(true);
      setExpectedDate('');
      setRemarks('');
      setPreview(null);
      setResult(null);
      setError(null);
    }
  }, [open]);

  // 需求数量或物料变化时清掉旧预览，避免"看到的份额"和当前输入不一致
  useEffect(() => {
    setPreview(null);
    setResult(null);
    setError(null);
  }, [material?.materialCode, quantityText]);

  const previewMutation = useMutation({
    mutationFn: async () => {
      if (!material) throw new Error(t('scm.quota_allocation.k6'));
      const res = await quotaAllocationApi.preview(material.materialCode, quantity);
      if (!res.success || !res.data) throw new Error(res.message || t('scm.quota_allocation.k7'));
      return res.data;
    },
    onSuccess: (data) => {
      setPreview(data);
      setError(null);
    },
    onError: (e: Error) => setError(e.message),
  });

  const commitMutation = useMutation({
    mutationFn: async () => {
      if (!material) throw new Error(t('scm.quota_allocation.k6'));
      const res = await quotaAllocationApi.commit({
        materialCode: material.materialCode,
        quantity,
        respectMinOrder,
        expectedDate: expectedDate || undefined,
        remarks: remarks || undefined,
      });
      if (!res.success || !res.data) throw new Error(res.message || t('scm.quota_allocation.k8'));
      return res.data;
    },
    onSuccess: (data) => {
      setResult(data);
      setError(null);
      addNotification({
        type: 'success',
        message: t('scm.quota_allocation.k9', {
          count: data.orders.length,
          quantity: num(data.allocatedQuantity),
        }),
      });
      void queryClient.invalidateQueries({ queryKey: ['scm'] });
      onCreated?.(data);
    },
    onError: (e: Error) => setError(e.message),
  });

  const totalAmount = useMemo(
    () => (preview?.lines ?? []).reduce((sum, l) => sum + (l.amount ?? 0), 0),
    [preview]
  );
  const raisedCount = useMemo(
    () => (preview?.lines ?? []).filter((l) => l.raisedToMinOrder).length,
    [preview]
  );

  return (
    <Dialog
      open={open}
      onClose={onClose}
      maxWidth='md'
      fullWidth
    >
      <DialogTitle>
        <Stack
          direction='row'
          spacing={1}
          sx={{ alignItems: 'center' }}
        >
          <Scale size={18} />
          <span>{t('scm.quota_allocation.k0')}</span>
        </Stack>
      </DialogTitle>
      <DialogContent dividers>
        <Typography
          variant='body2'
          color='text.secondary'
          sx={{ mb: 2 }}
        >
          {t('scm.quota_allocation.k1')}
        </Typography>

        <Stack
          direction={{ xs: 'column', sm: 'row' }}
          spacing={2}
          sx={{ mb: 2 }}
        >
          <Autocomplete
            sx={{ flex: 1.4, minWidth: 260 }}
            options={candidatesQuery.data ?? []}
            loading={candidatesQuery.isLoading}
            value={material}
            onChange={(_, v) => setMaterial(v)}
            getOptionLabel={(o) => `${o.materialCode} · ${o.materialName}`}
            isOptionEqualToValue={(a, b) => a.materialCode === b.materialCode}
            renderOption={(props, o) => (
              <li
                {...props}
                key={o.materialCode}
              >
                <Stack
                  direction='row'
                  spacing={1}
                  sx={{ alignItems: 'center' }}
                >
                  <span>{`${o.materialCode} · ${o.materialName}`}</span>
                  <Chip
                    size='small'
                    variant='outlined'
                    label={t('scm.quota_allocation.k2', { count: o.supplierCount })}
                  />
                  <Typography
                    variant='caption'
                    color='text.secondary'
                  >
                    {t('scm.quota_allocation.k3', { quota: num(o.totalQuota, 2) })}
                  </Typography>
                </Stack>
              </li>
            )}
            renderInput={(params) => (
              <TextField
                {...params}
                label={t('scm.quota_allocation.k4')}
                size='small'
              />
            )}
            noOptionsText={
              candidatesQuery.isLoading
                ? t('scm.quota_allocation.k5')
                : t('scm.quota_allocation.k10')
            }
          />
          <TextField
            sx={{ flex: 1, minWidth: 160 }}
            size='small'
            label={t('scm.quota_allocation.k11')}
            value={quantityText}
            onChange={(e) => setQuantityText(e.target.value.replace(/[^\d.]/g, ''))}
            error={quantityText !== '' && !quantityValid}
            helperText={
              material?.totalQuota
                ? t('scm.quota_allocation.k12', {
                    unit: preview?.unit ?? '-',
                    quota: num(material.totalQuota, 2),
                  })
                : undefined
            }
          />
          <TextField
            sx={{ width: 170 }}
            size='small'
            type='date'
            label={t('scm.quota_allocation.k13')}
            value={expectedDate}
            onChange={(e) => setExpectedDate(e.target.value)}
            slotProps={{ inputLabel: { shrink: true } }}
          />
        </Stack>

        <TextField
          fullWidth
          size='small'
          label={t('scm.quota_allocation.k14')}
          value={remarks}
          onChange={(e) => setRemarks(e.target.value)}
          sx={{ mb: 2 }}
        />

        <Stack
          direction='row'
          spacing={2}
          sx={{ alignItems: 'center', mb: 1.5 }}
        >
          <Button
            variant='contained'
            disabled={!material || !quantityValid || previewMutation.isPending}
            onClick={() => previewMutation.mutate()}
            startIcon={
              previewMutation.isPending ? <CircularProgress size={14} /> : <Scale size={14} />
            }
          >
            {t('scm.quota_allocation.k15')}
          </Button>
          <Typography
            variant='caption'
            color='text.secondary'
          >
            {t('scm.quota_allocation.k16')}
          </Typography>
          {preview && preview.lines.some((l) => l.raisedToMinOrder) ? (
            <Typography
              variant='caption'
              color={respectMinOrder ? 'warning.main' : 'error.main'}
              sx={{ cursor: 'pointer' }}
              onClick={() => setRespectMinOrder((v) => !v)}
            >
              {respectMinOrder
                ? t('scm.quota_allocation.k17', { count: raisedCount })
                : t('scm.quota_allocation.k18', { count: raisedCount })}
            </Typography>
          ) : null}
        </Stack>

        {error ? (
          <Alert
            severity='error'
            sx={{ mb: 2 }}
          >
            {error}
          </Alert>
        ) : null}

        {preview ? (
          <>
            {preview.note ? (
              <Alert
                severity='warning'
                sx={{ mb: 2 }}
              >
                {preview.note}
              </Alert>
            ) : null}
            <Paper variant='outlined'>
              <Table size='small'>
                <TableHead>
                  <TableRow>
                    <TableCell>{t('scm.quota_allocation.k19')}</TableCell>
                    <TableCell align='right'>{t('scm.quota_allocation.k20')}</TableCell>
                    <TableCell align='right'>{t('scm.quota_allocation.k21')}</TableCell>
                    <TableCell align='right'>{t('scm.quota_allocation.k22')}</TableCell>
                    <TableCell align='right'>{t('scm.quota_allocation.k23')}</TableCell>
                  </TableRow>
                </TableHead>
                <TableBody>
                  {preview.lines.map((l) => (
                    <TableRow key={l.supplierId}>
                      <TableCell>
                        <Stack
                          direction='row'
                          spacing={1}
                          sx={{ alignItems: 'center' }}
                        >
                          <span>{l.supplierName}</span>
                          {l.raisedToMinOrder ? (
                            <Chip
                              size='small'
                              color='warning'
                              variant='outlined'
                              label={t('scm.quota_allocation.k24', {
                                qty: num(l.minOrderQty),
                              })}
                            />
                          ) : null}
                        </Stack>
                      </TableCell>
                      <TableCell align='right'>{`${num(l.quotaPercentage, 2)}%`}</TableCell>
                      <TableCell align='right'>
                        {respectMinOrder ? num(l.quantityWithMinOrder) : num(l.quantity)}
                      </TableCell>
                      <TableCell align='right'>{formatMoney(l.unitPrice)}</TableCell>
                      <TableCell align='right'>
                        {formatMoney(
                          respectMinOrder
                            ? l.unitPrice == null
                              ? null
                              : l.quantityWithMinOrder * l.unitPrice
                            : l.amount
                        )}
                      </TableCell>
                    </TableRow>
                  ))}
                  <TableRow>
                    <TableCell
                      colSpan={2}
                      sx={{ fontWeight: 600 }}
                    >
                      {t('scm.quota_allocation.k25')}
                    </TableCell>
                    <TableCell
                      align='right'
                      sx={{ fontWeight: 600 }}
                    >
                      {num(respectMinOrder ? preview.adjustedTotal : preview.quantity)}
                    </TableCell>
                    <TableCell />
                    <TableCell
                      align='right'
                      sx={{ fontWeight: 600 }}
                    >
                      {formatMoney(totalAmount)}
                    </TableCell>
                  </TableRow>
                </TableBody>
              </Table>
            </Paper>
            {preview.adjustedTotal !== preview.quantity ? (
              <Typography
                variant='caption'
                color='warning.main'
                sx={{ display: 'block', mt: 1 }}
              >
                {t('scm.quota_allocation.k26', {
                  requested: num(preview.quantity),
                  adjusted: num(preview.adjustedTotal),
                })}
              </Typography>
            ) : null}
          </>
        ) : null}

        {result ? (
          <Box sx={{ mt: 2 }}>
            <Divider sx={{ mb: 1.5 }} />
            <Typography
              variant='subtitle2'
              sx={{ mb: 1 }}
            >
              {t('scm.quota_allocation.k27', { count: result.orders.length })}
            </Typography>
            <Stack spacing={0.5}>
              {result.orders.map((o) => (
                <Stack
                  key={o.id}
                  direction='row'
                  spacing={1.5}
                  sx={{ alignItems: 'center' }}
                >
                  <Typography
                    variant='body2'
                    sx={{ fontFamily: 'monospace' }}
                  >
                    {o.orderNumber}
                  </Typography>
                  <Typography variant='body2'>{o.supplierName}</Typography>
                  <Typography
                    variant='caption'
                    color='text.secondary'
                  >
                    {`${num(o.quantity)} × ${formatMoney(o.amount)}`}
                  </Typography>
                </Stack>
              ))}
            </Stack>
            <Typography
              variant='caption'
              color='text.secondary'
              sx={{ display: 'block', mt: 1 }}
            >
              {t('scm.quota_allocation.k28', { group: result.allocationGroup.slice(0, 8) })}
            </Typography>
          </Box>
        ) : null}
      </DialogContent>
      <DialogActions>
        <Button onClick={onClose}>
          {result ? t('scm.quota_allocation.k30') : t('scm.quota_allocation.k29')}
        </Button>
        <Button
          variant='contained'
          disabled={!preview || commitMutation.isPending || result != null}
          onClick={() => commitMutation.mutate()}
          startIcon={commitMutation.isPending ? <CircularProgress size={14} /> : undefined}
        >
          {t('scm.quota_allocation.k31')}
        </Button>
      </DialogActions>
    </Dialog>
  );
}
