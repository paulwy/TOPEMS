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
  InputAdornment,
  Paper,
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
import { RefreshCw, Search } from 'lucide-react';
import { materialCatalogApi } from '@/api/scm/materialCatalog';
import MaterialSupplierDialog from './MaterialSupplierDialog';
import type { CatalogBoard, CatalogRow } from '@/api/scm/materialCatalog';
import { formatMoney, formatNumber } from '@/utils/format';
import { useTranslation } from 'react-i18next';
import { captionHintSx } from '../sharedSx';

interface MaterialCatalogDialogProps {
  open: boolean;
  onClose: () => void;
}

function spreadColor(state: string): 'error' | 'warning' | 'success' | 'default' {
  if (state === 'wide') return 'error';
  if (state === 'watch') return 'warning';
  if (state === 'stable') return 'success';
  return 'default';
}

function spreadKey(state: string): string {
  if (state === 'wide') return 'scm.material_catalog.k18';
  if (state === 'watch') return 'scm.material_catalog.k19';
  if (state === 'stable') return 'scm.material_catalog.k20';
  return 'scm.material_catalog.k21';
}

/**
 * 物料采购台账（T117）
 *
 * 「采购明细」是按订单行铺开的，同一颗料买过几回散在几十张单里。
 * 这里按物料编码卷起来：买过几单、多少量、什么价、价差多大、几家在供、还有多少在路上。
 */
export default function MaterialCatalogDialog({ open, onClose }: MaterialCatalogDialogProps) {
  const { t } = useTranslation('scm');
  const [board, setBoard] = useState<CatalogBoard | null>(null);
  const [loading, setLoading] = useState(false);
  const [errorText, setErrorText] = useState<string | null>(null);
  const [keyword, setKeyword] = useState('');
  const [supplierTarget, setSupplierTarget] = useState<CatalogRow | null>(null);

  const load = async (kw: string = keyword) => {
    setLoading(true);
    setErrorText(null);
    try {
      const res = await materialCatalogApi.board(kw.trim() || undefined);
      setBoard(res.data ?? null);
    } catch (err) {
      setErrorText(err instanceof Error ? err.message : String(err));
    } finally {
      setLoading(false);
    }
  };

  useEffect(() => {
    if (open) {
      setBoard(null);
      setKeyword('');
      void load('');
    }
  }, [open]);

  const summary = board?.summary;
  const items: CatalogRow[] = board?.items ?? [];

  return (
    <Dialog
      open={open}
      onClose={onClose}
      maxWidth={false}
      sx={{ '& .MuiDialog-paper': { width: 1420, maxWidth: 'calc(100vw - 60px)' } }}
    >
      <DialogTitle sx={{ display: 'flex', alignItems: 'center', gap: 1 }}>
        <Search size={20} />
        {t('scm.material_catalog.k0')}
        <Box sx={{ flex: 1 }} />
        <Button
          size='small'
          startIcon={<RefreshCw size={16} />}
          disabled={loading}
          onClick={() => void load()}
        >
          {t('scm.supplier_freeze.k4')}
        </Button>
      </DialogTitle>
      <DialogContent dividers>
        <Typography
          variant='caption'
          color='text.secondary'
          sx={{ display: 'block', mb: 1.5 }}
        >
          {t('scm.material_catalog.k1')}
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
              {t('scm.material_catalog.k2')}
            </Typography>
            <Typography variant='h6'>{summary?.materials ?? 0}</Typography>
            <Typography
              variant='caption'
              color='text.secondary'
              sx={{ fontSize: 'var(--type-xs)' }}
            >
              {t('scm.material_catalog.k15', { n: summary?.orders ?? 0 })}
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
              {t('scm.material_catalog.k3')}
            </Typography>
            <Typography
              variant='h6'
              noWrap
              sx={{ fontSize: designTokens.typography.fontSize.base }}
            >
              {formatMoney(summary?.totalAmount ?? 0)}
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
              {t('scm.material_catalog.k4')}
            </Typography>
            <Typography
              variant='h6'
              color='error.main'
              sx={{ fontSize: designTokens.typography.fontSize.base }}
            >
              {summary?.wideCount ?? 0}
            </Typography>
            <Typography
              variant='caption'
              color='text.secondary'
              sx={{ fontSize: 'var(--type-xs)' }}
            >
              {t('scm.material_catalog.k16', {
                spread: formatNumber(summary?.widestSpread ?? 0, 0),
              })}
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
              {t('scm.material_catalog.k5')}
            </Typography>
            <Typography
              variant='h6'
              color='warning.main'
              sx={{ fontSize: designTokens.typography.fontSize.base }}
            >
              {summary?.singleSourceCount ?? 0}
            </Typography>
            <Typography
              variant='caption'
              color='text.secondary'
              sx={{ fontSize: 'var(--type-xs)' }}
            >
              {t('scm.material_catalog.k17')}
            </Typography>
          </Paper>
        </Stack>

        {summary?.widestMaterial ? (
          <Alert
            severity='warning'
            sx={{ mb: 1.5, py: 0.5 }}
          >
            {t('scm.material_catalog.k14', {
              name: summary.widestMaterial,
              spread: formatNumber(summary.widestSpread, 0),
            })}
          </Alert>
        ) : null}

        <Stack
          direction='row'
          spacing={1}
          sx={{ mb: 1.5, alignItems: 'center' }}
        >
          <TextField
            size='small'
            placeholder={t('scm.material_catalog.k13')}
            value={keyword}
            onChange={(e) => setKeyword(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === 'Enter') void load();
            }}
            sx={{ width: 320 }}
            slotProps={{
              input: {
                startAdornment: (
                  <InputAdornment position='start'>
                    <Search size={14} />
                  </InputAdornment>
                ),
              },
            }}
          />
          <Button
            size='small'
            variant='outlined'
            onClick={() => void load()}
            disabled={loading}
          >
            {t('scm.material_catalog.k22')}
          </Button>
          {keyword ? (
            <Button
              size='small'
              color='inherit'
              onClick={() => {
                setKeyword('');
                void load('');
              }}
            >
              {t('scm.material_catalog.k23')}
            </Button>
          ) : null}
        </Stack>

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
          <Alert severity='info'>{t('scm.material_catalog.k12')}</Alert>
        ) : (
          <TableContainer sx={{ maxHeight: 430 }}>
            <Table
              size='small'
              stickyHeader
              sx={{ tableLayout: 'fixed', '& td, & th': { verticalAlign: 'middle', px: 1 } }}
            >
              <TableHead>
                <TableRow>
                  <TableCell sx={{ width: 196 }}>{t('scm.material_catalog.k6')}</TableCell>
                  <TableCell
                    align='right'
                    sx={{ width: 58 }}
                  >
                    {t('scm.material_catalog.k7')}
                  </TableCell>
                  <TableCell
                    align='right'
                    sx={{ width: 118 }}
                  >
                    {t('scm.material_catalog.k8')}
                  </TableCell>
                  <TableCell
                    align='right'
                    sx={{ width: 108 }}
                  >
                    {t('scm.material_catalog.k9')}
                  </TableCell>
                  <TableCell
                    align='right'
                    sx={{ width: 132 }}
                  >
                    {t('scm.material_catalog.k10')}
                  </TableCell>
                  <TableCell
                    align='right'
                    sx={{ width: 88 }}
                  >
                    {t('scm.material_catalog.k11')}
                  </TableCell>
                  <TableCell
                    align='right'
                    sx={{ width: 82 }}
                  >
                    {t('scm.material_catalog.k24')}
                  </TableCell>
                  <TableCell
                    align='right'
                    sx={{ width: 70 }}
                  >
                    {t('scm.material_catalog.k25')}
                  </TableCell>
                  <TableCell
                    align='right'
                    sx={{ width: 92 }}
                  >
                    {t('scm.material_catalog.k26')}
                  </TableCell>
                  <TableCell>{t('scm.material_catalog.k27')}</TableCell>
                  <TableCell
                    align='center'
                    sx={{ width: 82 }}
                  >
                    {t('scm.material_supplier.k19')}
                  </TableCell>
                </TableRow>
              </TableHead>
              <TableBody>
                {items.map((row) => (
                  <TableRow
                    key={row.productCode}
                    hover
                  >
                    <TableCell>
                      <Typography
                        variant='body2'
                        sx={{
                          fontSize: designTokens.typography.fontSize.xs,
                          whiteSpace: 'nowrap',
                          overflow: 'hidden',
                          textOverflow: 'ellipsis',
                        }}
                        title={`${row.productName}${row.specification ? ` / ${row.specification}` : ''}`}
                      >
                        {row.productName}
                      </Typography>
                      <Typography
                        variant='caption'
                        color='text.secondary'
                        sx={{ fontSize: 'var(--type-xs)', display: 'block' }}
                      >
                        {row.productCode}
                        {row.specification ? ` · ${row.specification}` : ''}
                      </Typography>
                    </TableCell>
                    <TableCell align='right'>
                      <Typography
                        variant='body2'
                        sx={{ fontSize: designTokens.typography.fontSize.xs }}
                      >
                        {row.orderCount}
                      </Typography>
                    </TableCell>
                    <TableCell align='right'>
                      <Typography
                        variant='body2'
                        sx={{
                          fontSize: designTokens.typography.fontSize.xs,
                          whiteSpace: 'nowrap',
                          overflow: 'hidden',
                          textOverflow: 'ellipsis',
                        }}
                        title={`${formatNumber(row.totalQty, 0)}${row.unit ? ` ${row.unit}` : ''}`}
                      >
                        {formatNumber(row.totalQty, 0)}
                        {row.unit ? ` ${row.unit}` : ''}
                      </Typography>
                    </TableCell>
                    <TableCell align='right'>
                      <Typography
                        variant='body2'
                        sx={{ fontSize: designTokens.typography.fontSize.xs }}
                        noWrap
                      >
                        {formatMoney(row.totalAmount)}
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
                      {row.maxPrice > 0 ? (
                        <Typography
                          variant='caption'
                          color='text.secondary'
                          sx={{ fontSize: 'var(--type-xs)' }}
                        >
                          ¥{formatNumber(row.minPrice, 2)}~{formatNumber(row.maxPrice, 2)}
                        </Typography>
                      ) : null}
                    </TableCell>
                    <TableCell align='right'>
                      <Chip
                        size='small'
                        color={spreadColor(row.priceState)}
                        label={
                          row.priceState === 'single'
                            ? t(spreadKey(row.priceState))
                            : `${formatNumber(row.priceSpread, 0)}%`
                        }
                        sx={{ width: 'fit-content', height: 20, fontSize: 'var(--type-xs)' }}
                      />
                    </TableCell>
                    <TableCell align='right'>
                      <Typography
                        variant='body2'
                        sx={{ fontSize: designTokens.typography.fontSize.xs }}
                      >
                        {row.supplierCount}
                      </Typography>
                    </TableCell>
                    <TableCell align='right'>
                      <Typography
                        variant='body2'
                        sx={{
                          fontSize: designTokens.typography.fontSize.xs,
                          color: row.inflightQty > 0 ? 'warning.main' : 'inherit',
                        }}
                        noWrap
                      >
                        {row.inflightQty > 0 ? formatNumber(row.inflightQty, 0) : '-'}
                      </Typography>
                    </TableCell>
                    <TableCell align='right'>
                      <Typography
                        variant='body2'
                        sx={{ fontSize: designTokens.typography.fontSize.xs }}
                        noWrap
                      >
                        {row.lastOrderDate ?? '-'}
                      </Typography>
                      {row.lastPrice > 0 ? (
                        <Typography
                          variant='caption'
                          color='text.secondary'
                          sx={{ fontSize: 'var(--type-xs)' }}
                        >
                          {formatMoney(row.lastPrice)}
                        </Typography>
                      ) : null}
                    </TableCell>
                    <TableCell>
                      <Typography
                        variant='caption'
                        color='text.secondary'
                        sx={captionHintSx}
                      >
                        {row.hint}
                      </Typography>
                    </TableCell>
                    <TableCell align='center'>
                      <Button
                        size='small'
                        onClick={() => setSupplierTarget(row)}
                        disabled={row.supplierCount === 0}
                        sx={{
                          fontSize: designTokens.typography.fontSize.xs,
                          whiteSpace: 'nowrap',
                          minWidth: 0,
                        }}
                      >
                        {t('scm.material_supplier.k19')}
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
          {t('scm.material_catalog.k28')}
        </Typography>
        <Button onClick={onClose}>{t('scm.supplier_freeze.k34')}</Button>
      </DialogActions>
      <MaterialSupplierDialog
        open={Boolean(supplierTarget)}
        productCode={supplierTarget?.productCode ?? ''}
        productName={supplierTarget?.productName}
        specification={supplierTarget?.specification}
        unit={supplierTarget?.unit}
        onClose={() => setSupplierTarget(null)}
      />
    </Dialog>
  );
}
