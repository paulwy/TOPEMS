import { designTokens } from '@topems/tokens';
import { useCallback, useEffect, useState } from 'react';
import {
  Alert,
  Box,
  Button,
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
import { ShoppingCart, Search } from 'lucide-react';
import { materialCatalogApi } from '@/api/scm/materialCatalog';
import type { CatalogRow } from '@/api/scm/materialCatalog';
import { draftLineFillApi } from '@/api/scm/draftReadiness';
import type { DraftAddLineReceipt } from '@/api/scm/draftReadiness';
import { formatMoney } from '@/utils/format';
import { useTranslation } from 'react-i18next';

interface DraftAddLineDialogProps {
  open: boolean;
  orderId: string | null;
  orderNo?: string;
  onClose: () => void;
  onDone: (receipt: DraftAddLineReceipt) => void;
}

/**
 * 空壳草稿补明细（T123）
 *
 * 一行明细都没有的草稿，提交必被拦。以前得跳到采购明细页建行再回来。
 * 这里直接搜物料台账挑一颗料，数量一填，单价默认带最近成交价，补完表头金额自动对齐。
 */
export default function DraftAddLineDialog({
  open,
  orderId,
  orderNo,
  onClose,
  onDone,
}: DraftAddLineDialogProps) {
  const { t } = useTranslation();
  const [keyword, setKeyword] = useState('');
  const [rows, setRows] = useState<CatalogRow[]>([]);
  const [loading, setLoading] = useState(false);
  const [picked, setPicked] = useState<CatalogRow | null>(null);
  const [qty, setQty] = useState('100');
  const [price, setPrice] = useState('');
  const [saving, setSaving] = useState(false);
  const [errorText, setErrorText] = useState<string | null>(null);

  const search = useCallback(async (kw: string) => {
    setLoading(true);
    setErrorText(null);
    try {
      const res = await materialCatalogApi.board(kw.trim() || undefined);
      setRows(res.data?.items ?? []);
    } catch (err) {
      setErrorText(err instanceof Error ? err.message : String(err));
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => {
    if (!open) return;
    setKeyword('');
    setPicked(null);
    setQty('100');
    setPrice('');
    void search('');
  }, [open, search]);

  const pick = (row: CatalogRow) => {
    setPicked(row);
    setPrice(row.lastPrice ? String(row.lastPrice) : '');
  };

  const quantity = Number(qty);
  const unitPrice = Number(price);
  const total =
    Number.isFinite(quantity) && Number.isFinite(unitPrice)
      ? Math.round(quantity * unitPrice * 100) / 100
      : 0;

  const submit = async () => {
    if (!orderId || !picked) return;
    if (!(quantity > 0)) {
      setErrorText(t('scm.draft_fill.k20'));
      return;
    }
    setSaving(true);
    setErrorText(null);
    try {
      const res = await draftLineFillApi.addLine(orderId, {
        productCode: picked.productCode,
        productName: picked.productName,
        unit: picked.unit ?? undefined,
        quantity,
        unitPrice: unitPrice > 0 ? unitPrice : undefined,
      });
      if (res.data) onDone(res.data);
      onClose();
    } catch (err) {
      setErrorText(err instanceof Error ? err.message : String(err));
    } finally {
      setSaving(false);
    }
  };

  return (
    <Dialog
      open={open}
      onClose={onClose}
      maxWidth={false}
      sx={{ '& .MuiDialog-paper': { width: 900, maxWidth: 'calc(100vw - 60px)' } }}
    >
      <DialogTitle sx={{ display: 'flex', alignItems: 'center', gap: 1 }}>
        <ShoppingCart size={18} />
        {t('scm.draft_fill.k0')}
        {orderNo ? (
          <Typography
            component='span'
            variant='body2'
            color='text.secondary'
          >
            {orderNo}
          </Typography>
        ) : null}
      </DialogTitle>
      <DialogContent dividers>
        <Typography
          variant='caption'
          color='text.secondary'
          sx={{ display: 'block', mb: 0.75 }}
        >
          {t('scm.draft_fill.k1')}
        </Typography>
        <Stack
          direction='row'
          spacing={1}
          sx={{ mb: 1, alignItems: 'center' }}
        >
          <TextField
            size='small'
            fullWidth
            value={keyword}
            onChange={(e) => setKeyword(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === 'Enter') void search(keyword);
            }}
            placeholder={t('scm.draft_fill.k2')}
          />
          <Button
            variant='outlined'
            size='small'
            startIcon={<Search size={14} />}
            onClick={() => void search(keyword)}
            sx={{ whiteSpace: 'nowrap' }}
          >
            {t('scm.draft_fill.k3')}
          </Button>
        </Stack>

        <TableContainer
          sx={{
            maxHeight: 300,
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
                <TableCell>{t('scm.draft_fill.k4')}</TableCell>
                <TableCell sx={{ width: 90 }}>{t('scm.draft_fill.k5')}</TableCell>
                <TableCell
                  align='right'
                  sx={{ width: 100 }}
                >
                  {t('scm.draft_fill.k6')}
                </TableCell>
                <TableCell
                  align='right'
                  sx={{ width: 110 }}
                >
                  {t('scm.draft_fill.k7')}
                </TableCell>
                <TableCell sx={{ width: 84 }}>{t('scm.draft_fill.k8')}</TableCell>
              </TableRow>
            </TableHead>
            <TableBody>
              {loading ? (
                <TableRow>
                  <TableCell
                    colSpan={5}
                    align='center'
                    sx={{ py: 4 }}
                  >
                    <CircularProgress size={22} />
                  </TableCell>
                </TableRow>
              ) : rows.length === 0 ? (
                <TableRow>
                  <TableCell
                    colSpan={5}
                    align='center'
                    sx={{ py: 4 }}
                  >
                    <Typography
                      variant='body2'
                      color='text.secondary'
                    >
                      {t('scm.draft_fill.k9')}
                    </Typography>
                  </TableCell>
                </TableRow>
              ) : (
                rows.map((r) => (
                  <TableRow
                    key={r.productCode}
                    hover
                    selected={picked?.productCode === r.productCode}
                    onClick={() => pick(r)}
                    sx={{ cursor: 'pointer' }}
                  >
                    <TableCell>
                      <Typography
                        variant='body2'
                        sx={{ fontSize: designTokens.typography.fontSize.scale['0.8125rem'] }}
                      >
                        {r.productName}
                      </Typography>
                      <Typography
                        variant='caption'
                        color='text.secondary'
                        sx={{ fontSize: 'var(--type-xs)' }}
                      >
                        {r.productCode}
                      </Typography>
                    </TableCell>
                    <TableCell>
                      <Typography variant='caption'>{r.unit || '—'}</Typography>
                    </TableCell>
                    <TableCell align='right'>
                      <Typography variant='caption'>
                        {r.orderCount ? t('scm.draft_fill.k21', { count: r.orderCount }) : '—'}
                      </Typography>
                    </TableCell>
                    <TableCell align='right'>
                      <Typography variant='caption'>
                        {r.lastPrice ? formatMoney(r.lastPrice) : '—'}
                      </Typography>
                    </TableCell>
                    <TableCell>
                      <Typography
                        variant='caption'
                        color={
                          picked?.productCode === r.productCode ? 'primary.main' : 'text.secondary'
                        }
                        sx={{ fontSize: 'var(--type-xs)' }}
                      >
                        {picked?.productCode === r.productCode
                          ? t('scm.draft_fill.k10')
                          : t('scm.draft_fill.k11')}
                      </Typography>
                    </TableCell>
                  </TableRow>
                ))
              )}
            </TableBody>
          </Table>
        </TableContainer>

        {picked ? (
          <Box sx={{ mt: 1.5 }}>
            <Typography
              variant='body2'
              sx={{ fontSize: designTokens.typography.fontSize.scale['0.8125rem'], mb: 0.5 }}
            >
              {t('scm.draft_fill.k12', { name: picked.productName })}
            </Typography>
            <Stack
              direction='row'
              spacing={1.5}
            >
              <Box sx={{ width: 150 }}>
                <Typography
                  variant='caption'
                  color='text.secondary'
                >
                  {t('scm.draft_fill.k13')}
                </Typography>
                <TextField
                  size='small'
                  fullWidth
                  value={qty}
                  onChange={(e) => setQty(e.target.value)}
                />
              </Box>
              <Box sx={{ width: 160 }}>
                <Typography
                  variant='caption'
                  color='text.secondary'
                >
                  {t('scm.draft_fill.k14')}
                </Typography>
                <TextField
                  size='small'
                  fullWidth
                  value={price}
                  onChange={(e) => setPrice(e.target.value)}
                  placeholder={t('scm.draft_fill.k15')}
                />
              </Box>
              <Box sx={{ pt: 2.25 }}>
                <Typography
                  variant='body2'
                  sx={{ fontSize: designTokens.typography.fontSize.scale['0.8125rem'] }}
                >
                  {t('scm.draft_fill.k16')}
                  <Typography
                    component='span'
                    sx={{
                      fontWeight: 600,
                      fontSize: designTokens.typography.fontSize.scale['0.8125rem'],
                    }}
                  >
                    {formatMoney(total)}
                  </Typography>
                </Typography>
              </Box>
            </Stack>
          </Box>
        ) : null}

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
      </DialogContent>
      <DialogActions>
        <Button
          onClick={onClose}
          size='small'
        >
          {t('scm.draft_fill.k17')}
        </Button>
        <Button
          variant='contained'
          size='small'
          disabled={!picked || saving}
          onClick={() => void submit()}
        >
          {saving ? t('scm.draft_fill.k18') : t('scm.draft_fill.k19')}
        </Button>
      </DialogActions>
    </Dialog>
  );
}
