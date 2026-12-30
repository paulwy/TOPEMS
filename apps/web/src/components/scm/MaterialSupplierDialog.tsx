import { designTokens } from '@topems/tokens';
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
import { Users } from 'lucide-react';
import { materialSupplierApi } from '@/api/scm/materialCatalog';
import type { MaterialSupplierBoard, MaterialSupplierRow } from '@/api/scm/materialCatalog';
import QuickOrderDialog from './QuickOrderDialog';
import { formatMoney, formatNumber } from '@/utils/format';
import { useTranslation } from 'react-i18next';
import { captionHintSx } from '../sharedSx';

interface MaterialSupplierDialogProps {
  open: boolean;
  productCode: string;
  productName?: string;
  specification?: string | null;
  unit?: string | null;
  onClose: () => void;
}

function statusColor(selectable: boolean, status?: string | null): 'success' | 'error' | 'default' {
  if (selectable) return status === 'caution' ? 'default' : 'success';
  return 'error';
}

/**
 * 物料 × 供应商对照（T118）
 *
 * 台账告诉你「这颗料价差 32%」，但没告诉你「该找谁买」。
 * 这里把同一颗料的历次采购按供应商卷起来：谁报什么价、交期几天、还能不能下单，
 * 并给一个可用供应商内部的综合得分，首选只有一个。
 */
export default function MaterialSupplierDialog({
  open,
  productCode,
  productName,
  specification,
  unit,
  onClose,
}: MaterialSupplierDialogProps) {
  const { t } = useTranslation('scm');
  const [board, setBoard] = useState<MaterialSupplierBoard | null>(null);
  const [loading, setLoading] = useState(false);
  const [errorText, setErrorText] = useState<string | null>(null);
  const [orderTarget, setOrderTarget] = useState<MaterialSupplierRow | null>(null);
  // 建完单对照表要自己刷新：供过单 +1、最近价与最近日期都变了
  const [reloadKey, setReloadKey] = useState(0);

  useEffect(() => {
    if (!open || !productCode) return;
    let alive = true;
    setLoading(true);
    setErrorText(null);
    setBoard(null);
    materialSupplierApi
      .board(productCode)
      .then((res) => {
        if (alive) setBoard(res.data ?? null);
      })
      .catch((err: unknown) => {
        if (alive) setErrorText(err instanceof Error ? err.message : String(err));
      })
      .finally(() => {
        if (alive) setLoading(false);
      });
    return () => {
      alive = false;
    };
  }, [open, productCode, reloadKey]);

  const items = board?.items ?? [];
  const best = items.find((i) => i.best);
  const noPick = board !== null && board.suppliers > 0 && !best;

  return (
    <Dialog
      open={open}
      onClose={onClose}
      maxWidth={false}
      sx={{ '& .MuiDialog-paper': { width: 1180, maxWidth: 'calc(100vw - 60px)' } }}
    >
      <DialogTitle sx={{ display: 'flex', alignItems: 'center', gap: 1 }}>
        <Users size={20} />
        {t('scm.material_supplier.k0')}
        <Typography
          variant='body2'
          color='text.secondary'
          sx={{ ml: 0.5 }}
          noWrap
        >
          {board?.productName || productName || productCode}
        </Typography>
        <Box sx={{ flex: 1 }} />
        <Chip
          size='small'
          variant='outlined'
          label={productCode}
          sx={{ width: 'fit-content', height: 22, fontSize: 'var(--type-xs)' }}
        />
      </DialogTitle>
      <DialogContent dividers>
        <Typography
          variant='caption'
          color='text.secondary'
          sx={{ display: 'block', mb: 1.5 }}
        >
          {t('scm.material_supplier.k1')}
        </Typography>

        <Stack
          direction='row'
          spacing={1}
          sx={{ mb: 1.5 }}
        >
          <Paper
            variant='outlined'
            sx={{ px: 1.2, py: 1.1, flex: '1 1 0', minWidth: 0 }}
          >
            <Typography
              variant='caption'
              color='text.secondary'
            >
              {t('scm.material_supplier.k2')}
            </Typography>
            <Typography variant='h6'>{board?.suppliers ?? 0}</Typography>
            <Typography
              variant='caption'
              color='text.secondary'
              sx={{ fontSize: 'var(--type-xs)' }}
            >
              {t('scm.material_supplier.k3', { n: board?.selectableSuppliers ?? 0 })}
            </Typography>
          </Paper>
          <Paper
            variant='outlined'
            sx={{ px: 1.2, py: 1.1, flex: '1.2 1 0', minWidth: 0 }}
          >
            <Typography
              variant='caption'
              color='text.secondary'
            >
              {t('scm.material_supplier.k24')}
            </Typography>
            <Typography
              variant='h6'
              sx={{ fontSize: designTokens.typography.fontSize.base }}
              noWrap
            >
              {board && board.basePrice > 0 ? formatMoney(board.basePrice) : '-'}
            </Typography>
            <Typography
              variant='caption'
              color='text.secondary'
              sx={{ fontSize: 'var(--type-xs)' }}
            >
              {t('scm.material_supplier.k25')}
            </Typography>
          </Paper>
          <Paper
            variant='outlined'
            sx={{ px: 1.2, py: 1.1, flex: '1.4 1 0', minWidth: 0 }}
          >
            <Typography
              variant='caption'
              color='text.secondary'
            >
              {t('scm.material_supplier.k13')}
            </Typography>
            <Typography
              variant='h6'
              color={best ? 'success.main' : 'error.main'}
              sx={{ fontSize: 15 }}
              noWrap
              title={best?.supplierName}
            >
              {best ? best.supplierName : t('scm.material_supplier.k15')}
            </Typography>
            <Typography
              variant='caption'
              color='text.secondary'
              sx={{ fontSize: 'var(--type-xs)' }}
              noWrap
            >
              {best ? `${t('scm.material_supplier.k11')} ${formatNumber(best.score, 1)}` : ' '}
            </Typography>
          </Paper>
        </Stack>

        {noPick ? (
          <Alert
            severity='error'
            sx={{ mb: 1.5, py: 0.5 }}
          >
            {t('scm.material_supplier.k18', { n: board?.suppliers ?? 0 })}
          </Alert>
        ) : best ? (
          <Alert
            severity='success'
            sx={{ mb: 1.5, py: 0.5 }}
          >
            {t('scm.material_supplier.k17', {
              name: best.supplierName,
              n: board?.suppliers ?? 0,
              ok: board?.selectableSuppliers ?? 0,
            })}
          </Alert>
        ) : null}

        {errorText ? (
          <Alert
            severity='error'
            sx={{ mb: 2 }}
          >
            {errorText}
          </Alert>
        ) : null}

        {loading ? (
          <Box sx={{ display: 'flex', justifyContent: 'center', py: 4 }}>
            <CircularProgress size={24} />
          </Box>
        ) : items.length === 0 ? (
          <Alert severity='info'>{t('scm.material_supplier.k14')}</Alert>
        ) : (
          <TableContainer sx={{ maxHeight: 420 }}>
            <Table
              size='small'
              stickyHeader
              sx={{ tableLayout: 'fixed', '& td, & th': { verticalAlign: 'middle', px: 1 } }}
            >
              <TableHead>
                <TableRow>
                  <TableCell sx={{ width: 232 }}>{t('scm.material_supplier.k5')}</TableCell>
                  <TableCell sx={{ width: 84 }}>{t('scm.material_supplier.k6')}</TableCell>
                  <TableCell
                    align='right'
                    sx={{ width: 66 }}
                  >
                    {t('scm.material_supplier.k7')}
                  </TableCell>
                  <TableCell
                    align='right'
                    sx={{ width: 92 }}
                  >
                    {t('scm.material_supplier.k8')}
                  </TableCell>
                  <TableCell
                    align='right'
                    sx={{ width: 168 }}
                  >
                    {t('scm.material_supplier.k9')}
                  </TableCell>
                  <TableCell
                    align='right'
                    sx={{ width: 72 }}
                  >
                    {t('scm.material_supplier.k10')}
                  </TableCell>
                  <TableCell
                    align='right'
                    sx={{ width: 66 }}
                  >
                    {t('scm.material_supplier.k11')}
                  </TableCell>
                  <TableCell>{t('scm.material_supplier.k12')}</TableCell>
                  <TableCell
                    align='center'
                    sx={{ width: 86 }}
                  >
                    {t('scm.quick_order.k17')}
                  </TableCell>
                </TableRow>
              </TableHead>
              <TableBody>
                {items.map((row) => (
                  <TableRow
                    key={row.supplierId}
                    hover
                    selected={row.best}
                  >
                    <TableCell>
                      <Stack
                        direction='row'
                        spacing={0.5}
                        sx={{ alignItems: 'center' }}
                      >
                        <Typography
                          variant='body2'
                          sx={{
                            fontSize: designTokens.typography.fontSize.xs,
                            whiteSpace: 'nowrap',
                            overflow: 'hidden',
                            textOverflow: 'ellipsis',
                          }}
                          title={row.supplierName}
                        >
                          {row.supplierName}
                        </Typography>
                        {row.best ? (
                          <Chip
                            size='small'
                            color='success'
                            label={t('scm.material_supplier.k26')}
                            sx={{ width: 'fit-content', height: 18, fontSize: 10 }}
                          />
                        ) : null}
                      </Stack>
                      {row.lastDate ? (
                        <Typography
                          variant='caption'
                          color='text.secondary'
                          sx={{ fontSize: 'var(--type-xs)' }}
                        >
                          {t('scm.material_supplier.k27', { date: row.lastDate })}
                        </Typography>
                      ) : null}
                    </TableCell>
                    <TableCell>
                      <Chip
                        size='small'
                        color={statusColor(row.selectable, row.supplierStatus)}
                        variant={row.selectable ? 'filled' : 'outlined'}
                        label={
                          row.selectable
                            ? t('scm.material_supplier.k28')
                            : t('scm.material_supplier.k15')
                        }
                        sx={{ width: 'fit-content', height: 20, fontSize: 'var(--type-xs)' }}
                      />
                    </TableCell>
                    <TableCell align='right'>
                      <Typography
                        variant='body2'
                        sx={{ fontSize: designTokens.typography.fontSize.xs }}
                      >
                        {row.orders}
                      </Typography>
                    </TableCell>
                    <TableCell align='right'>
                      <Typography
                        variant='body2'
                        sx={{ fontSize: designTokens.typography.fontSize.xs }}
                        noWrap
                      >
                        {formatNumber(row.qty, 0)}
                      </Typography>
                    </TableCell>
                    <TableCell align='right'>
                      <Typography
                        variant='body2'
                        sx={{ fontSize: designTokens.typography.fontSize.xs }}
                        noWrap
                      >
                        {row.avgPrice > 0 ? formatMoney(row.avgPrice) : '-'}
                      </Typography>
                      <Typography
                        variant='caption'
                        color='text.secondary'
                        sx={{ fontSize: 'var(--type-xs)' }}
                      >
                        {row.minPrice > 0 ? formatMoney(row.minPrice) : '-'} /{' '}
                        {row.lastPrice > 0 ? formatMoney(row.lastPrice) : '-'}
                      </Typography>
                    </TableCell>
                    <TableCell align='right'>
                      <Typography
                        variant='body2'
                        sx={{ fontSize: designTokens.typography.fontSize.xs }}
                        noWrap
                      >
                        {row.leadTimeDays != null
                          ? `${row.leadTimeDays}${t('scm.material_supplier.k16')}`
                          : t('scm.material_supplier.k22')}
                      </Typography>
                    </TableCell>
                    <TableCell align='right'>
                      <Typography
                        variant='body2'
                        color={row.best ? 'success.main' : 'text.primary'}
                        sx={{
                          fontSize: designTokens.typography.fontSize.xs,
                          fontWeight: row.best ? 600 : 400,
                        }}
                      >
                        {formatNumber(row.score, 1)}
                      </Typography>
                    </TableCell>
                    <TableCell>
                      <Typography
                        variant='caption'
                        color={row.selectable ? 'text.secondary' : 'error.main'}
                        sx={captionHintSx}
                      >
                        {row.reason}
                      </Typography>
                    </TableCell>
                    <TableCell align='center'>
                      <Button
                        size='small'
                        variant={row.selectable ? 'outlined' : 'text'}
                        disabled={!row.selectable}
                        onClick={() => setOrderTarget(row)}
                        title={row.selectable ? undefined : t('scm.quick_order.k18')}
                        sx={{
                          fontSize: designTokens.typography.fontSize.xs,
                          whiteSpace: 'nowrap',
                          minWidth: 0,
                        }}
                      >
                        {t('scm.quick_order.k17')}
                      </Button>
                    </TableCell>
                  </TableRow>
                ))}
              </TableBody>
            </Table>
          </TableContainer>
        )}
      </DialogContent>
      <DialogActions>
        <Typography
          variant='caption'
          color='text.secondary'
          sx={{ flex: 1, ml: 1 }}
        >
          {t('scm.material_supplier.k23')}
        </Typography>
        <Button onClick={onClose}>{t('scm.supplier_freeze.k34')}</Button>
      </DialogActions>
      <QuickOrderDialog
        open={Boolean(orderTarget)}
        productCode={board?.productCode ?? productCode}
        productName={board?.productName ?? productName}
        specification={specification}
        unit={unit}
        row={orderTarget}
        onClose={() => setOrderTarget(null)}
        onCreated={() => setReloadKey((k) => k + 1)}
      />
    </Dialog>
  );
}
