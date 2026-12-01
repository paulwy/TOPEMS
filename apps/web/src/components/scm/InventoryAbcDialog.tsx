import React, { useCallback, useEffect, useState } from 'react';
import {
  Alert,
  Box,
  CircularProgress,
  Dialog,
  DialogContent,
  DialogTitle,
  IconButton,
  LinearProgress,
  Table,
  TableBody,
  TableCell,
  TableHead,
  TableRow,
  Typography,
} from '@mui/material';
import { X } from 'lucide-react';
import { useTranslation } from 'react-i18next';

import { scmApi } from '@/api/scm';
import { formatNumber } from '@/utils/format';
import type { AbcAnalysisItem, TurnoverAnalysisQueryParams } from '@/api/scm/types';

interface InventoryAbcDialogProps {
  open: boolean;
  onClose: () => void;
  params: TurnoverAnalysisQueryParams;
}

/**
 * ABC 分类分析：按库存金额占比把物料分成 A / B / C 三档。
 *
 * 数据来自 `GET /inventory-turnover/abc-analysis`，返回按 abc_category 聚合的
 * 汇总行（不是单品清单），因此这里展示的是每一档的 SKU 数与金额占比，
 * 不做单品下钻。
 */
const InventoryAbcDialog: React.FC<InventoryAbcDialogProps> = ({ open, onClose, params }) => {
  const { t } = useTranslation('scm');
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [rows, setRows] = useState<AbcAnalysisItem[]>([]);

  const load = useCallback(async () => {
    setLoading(true);
    setError(null);
    try {
      const res = await scmApi.inventoryTurnover.abcClassification(params);
      if (res.success && res.data) {
        setRows(res.data.abc_analysis || []);
      } else {
        setRows([]);
        setError(res.message || t('scm.inventory_turnover_page.k61'));
      }
    } catch (e) {
      const err = e as { response?: { data?: { message?: string } }; message?: string };
      setRows([]);
      setError(err.response?.data?.message || err.message || t('scm.inventory_turnover_page.k61'));
    } finally {
      setLoading(false);
    }
  }, [params, t]);

  useEffect(() => {
    if (open) void load();
  }, [open, load]);

  const money = (v: number) =>
    Number(v ?? 0).toLocaleString(undefined, {
      minimumFractionDigits: 2,
      maximumFractionDigits: 2,
    });

  return (
    <Dialog
      open={open}
      onClose={onClose}
      maxWidth='md'
      fullWidth
    >
      <DialogTitle sx={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between' }}>
        <Typography
          component='span'
          variant='h6'
        >
          {t('scm.inventory_turnover_page.k52')}
        </Typography>
        <IconButton
          aria-label={t('scm.inventory_turnover_page.k55')}
          size='small'
          onClick={onClose}
        >
          <X size={18} />
        </IconButton>
      </DialogTitle>
      <DialogContent dividers>
        {error && (
          <Alert
            severity='error'
            sx={{ mb: 2 }}
          >
            {error}
          </Alert>
        )}
        {loading ? (
          <Box sx={{ display: 'flex', justifyContent: 'center', py: 6 }}>
            <CircularProgress size={28} />
          </Box>
        ) : rows.length === 0 ? (
          <Alert severity='info'>{t('scm.inventory_turnover_page.k62')}</Alert>
        ) : (
          <Table size='small'>
            <TableHead>
              <TableRow>
                <TableCell>{t('scm.inventory_turnover_page.k63')}</TableCell>
                <TableCell align='right'>{t('scm.inventory_turnover_page.k64')}</TableCell>
                <TableCell align='right'>{t('scm.inventory_turnover_page.k65')}</TableCell>
                <TableCell align='right'>{t('scm.inventory_turnover_page.k66')}</TableCell>
                <TableCell sx={{ minWidth: 160 }}>{t('scm.inventory_turnover_page.k67')}</TableCell>
                <TableCell align='right'>{t('scm.inventory_turnover_page.k68')}</TableCell>
                <TableCell align='right'>{t('scm.inventory_turnover_page.k59')}</TableCell>
              </TableRow>
            </TableHead>
            <TableBody>
              {rows.map((row) => (
                <TableRow
                  key={row.category}
                  hover
                >
                  <TableCell>{row.category || '-'}</TableCell>
                  <TableCell align='right'>{Number(row.sku_count ?? 0).toLocaleString()}</TableCell>
                  <TableCell align='right'>{`${formatNumber(row.sku_percentage, 1)}%`}</TableCell>
                  <TableCell align='right'>{money(row.inventory_value)}</TableCell>
                  <TableCell>
                    <Box sx={{ display: 'flex', alignItems: 'center', gap: 1 }}>
                      <LinearProgress
                        variant='determinate'
                        value={Math.min(Number(row.value_percentage ?? 0), 100)}
                        sx={{ flex: 1, height: 6, borderRadius: 3 }}
                      />
                      <Typography
                        variant='caption'
                        color='text.secondary'
                      >
                        {`${formatNumber(row.value_percentage, 1)}%`}
                      </Typography>
                    </Box>
                  </TableCell>
                  <TableCell align='right'>
                    {formatNumber(row.avg_turnover_rate, 2)}
                  </TableCell>
                  <TableCell align='right'>
                    {formatNumber(row.avg_turnover_days, 1)}
                  </TableCell>
                </TableRow>
              ))}
            </TableBody>
          </Table>
        )}
      </DialogContent>
    </Dialog>
  );
};

export default InventoryAbcDialog;
