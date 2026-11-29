import React, { useCallback, useEffect, useState } from 'react';
import {
  Alert,
  Box,
  CircularProgress,
  Dialog,
  DialogContent,
  DialogTitle,
  IconButton,
  Table,
  TableBody,
  TableCell,
  TableContainer,
  TableHead,
  TableRow,
  Typography,
} from '@mui/material';
import { X } from 'lucide-react';
import { scmApi } from '@/api/scm';
import type { PurchaseContract, PurchaseContractItem } from '@/api/scm';
import i18n from '@/i18n';

interface PurchaseContractItemsDialogProps {
  open: boolean;
  contract: PurchaseContract | null;
  onClose: () => void;
}

/** 后端 Decimal 字段（unit_price/amount）序列化为字符串，这里统一收口 */
const fmtMoney = (value?: number | string | null): string => {
  const num = typeof value === 'string' ? Number(value) : value;
  return num == null || !Number.isFinite(num) ? '-' : num.toFixed(2);
};

const fmtQty = (value?: number | null): string =>
  value == null || !Number.isFinite(value) ? '-' : String(value);

/**
 * 采购合同明细（T48）。
 *
 * 后端 GET /api/scm/purchase-contracts/{id} 返回 { ...合同头, items }；
 * 列表行不带明细，所以这里按 id 现拉一次，避免详情弹窗显示 0 行。
 */
const PurchaseContractItemsDialog: React.FC<PurchaseContractItemsDialogProps> = ({
  open,
  contract,
  onClose,
}) => {
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [items, setItems] = useState<PurchaseContractItem[]>([]);

  const load = useCallback(async () => {
    if (!contract?.id) return;
    setLoading(true);
    setError(null);
    try {
      const res = await scmApi.purchaseContracts.get(contract.id);
      if (res && res.success === false) {
        throw new Error(res.message || i18n.t('scm.purchase_contract.k54'));
      }
      const detail = (res?.data ?? {}) as { items?: PurchaseContractItem[] };
      setItems(Array.isArray(detail.items) ? detail.items : []);
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e ?? ''));
      setItems([]);
    } finally {
      setLoading(false);
    }
  }, [contract?.id]);

  useEffect(() => {
    if (open) void load();
  }, [open, load]);

  const total = items.reduce((sum, line) => sum + Number(line.amount ?? 0), 0);

  return (
    <Dialog
      open={open}
      onClose={onClose}
      maxWidth='md'
      fullWidth
    >
      <DialogTitle sx={{ display: 'flex', alignItems: 'center', gap: 1 }}>
        <Box sx={{ flex: 1 }}>
          {i18n.t('scm.purchase_contract.k40')}
          {contract?.contract_no ? ` · ${contract.contract_no}` : ''}
        </Box>
        <IconButton
          size='small'
          onClick={onClose}
          aria-label={i18n.t('scm.purchase_contract.k52')}
        >
          <X size={18} />
        </IconButton>
      </DialogTitle>
      <DialogContent dividers>
        {error ? (
          <Alert
            severity='error'
            sx={{ mb: 2 }}
          >
            {error}
          </Alert>
        ) : null}
        {loading ? (
          <Box sx={{ display: 'flex', justifyContent: 'center', py: 4 }}>
            <CircularProgress size={24} />
          </Box>
        ) : items.length === 0 ? (
          <Alert severity='info'>{i18n.t('scm.purchase_contract.k51')}</Alert>
        ) : (
          <TableContainer>
            <Table size='small'>
              <TableHead>
                <TableRow>
                  <TableCell>{i18n.t('scm.purchase_contract.k53')}</TableCell>
                  <TableCell>{i18n.t('scm.purchase_contract.k41')}</TableCell>
                  <TableCell>{i18n.t('scm.purchase_contract.k42')}</TableCell>
                  <TableCell>{i18n.t('scm.purchase_contract.k43')}</TableCell>
                  <TableCell>{i18n.t('scm.purchase_contract.k44')}</TableCell>
                  <TableCell align='right'>{i18n.t('scm.purchase_contract.k45')}</TableCell>
                  <TableCell align='right'>{i18n.t('scm.purchase_contract.k46')}</TableCell>
                  <TableCell align='right'>{i18n.t('scm.purchase_contract.k47')}</TableCell>
                  <TableCell>{i18n.t('scm.purchase_contract.k48')}</TableCell>
                  <TableCell>{i18n.t('scm.purchase_contract.k49')}</TableCell>
                </TableRow>
              </TableHead>
              <TableBody>
                {items.map((line) => (
                  <TableRow
                    key={line.id}
                    hover
                  >
                    <TableCell>{line.line_number}</TableCell>
                    <TableCell>{line.product_code || '-'}</TableCell>
                    <TableCell>{line.product_name}</TableCell>
                    <TableCell>{line.specification || '-'}</TableCell>
                    <TableCell>{line.unit || '-'}</TableCell>
                    <TableCell align='right'>{fmtQty(line.quantity)}</TableCell>
                    <TableCell align='right'>{fmtMoney(line.unit_price)}</TableCell>
                    <TableCell align='right'>{fmtMoney(line.amount)}</TableCell>
                    <TableCell>{line.delivery_date || '-'}</TableCell>
                    <TableCell>{line.remarks || '-'}</TableCell>
                  </TableRow>
                ))}
              </TableBody>
            </Table>
          </TableContainer>
        )}
        <Typography
          variant='subtitle2'
          sx={{ mt: 2, textAlign: 'right' }}
        >
          {i18n.t('scm.purchase_contract.k50')}：{fmtMoney(total)} {contract?.currency || ''}
        </Typography>
      </DialogContent>
    </Dialog>
  );
};

export default PurchaseContractItemsDialog;
