import React, { useCallback, useEffect, useMemo, useState } from 'react';
import {
  Alert,
  Box,
  Button,
  CircularProgress,
  Dialog,
  DialogActions,
  DialogContent,
  DialogTitle,
  Table,
  TableBody,
  TableCell,
  TableContainer,
  TableHead,
  TableRow,
  TextField,
  Typography,
} from '@mui/material';
import { FilePlus } from 'lucide-react';
import { inquiryQuickQuote } from '@/api/scm/inquiryQuickQuote';
import type { QuickQuoteLine } from '@/api/scm/inquiryQuickQuote';
import { useNotificationStore } from '@/store';

interface QuickQuoteDialogProps {
  open: boolean;
  inquiryId: string;
  inquiryNo?: string;
  supplierId: string;
  supplierName: string;
  /** 传入则进入改价模式：预填这份报价的单价，提交走 replace（T69） */
  quoteId?: string;
  onClose: () => void;
  onDone: () => void;
}

const fmt = (value?: number | null, digits = 2): string =>
  value == null || !Number.isFinite(value) ? '-' : value.toFixed(digits);

/**
 * 为受邀但未报价的供应商直接录一张报价单（T68）。
 *
 * 单价按目标价预填，改完即提交；提交后报价单状态为 submitted，
 * 回到比价弹窗立刻能参与最低价比较与定标。
 */
const QuickQuoteDialog: React.FC<QuickQuoteDialogProps> = ({
  open,
  inquiryId,
  inquiryNo,
  supplierId,
  supplierName,
  quoteId,
  onClose,
  onDone,
}) => {
  const editing = Boolean(quoteId);
  const addNotification = useNotificationStore((state) => state.addNotification);
  const [loading, setLoading] = useState(false);
  const [saving, setSaving] = useState(false);
  const [lines, setLines] = useState<QuickQuoteLine[]>([]);
  const [prices, setPrices] = useState<Record<string, string>>({});
  const [deliveryDays, setDeliveryDays] = useState('');
  const [error, setError] = useState<string | null>(null);

  const load = useCallback(async () => {
    setLoading(true);
    setError(null);
    try {
      const [linesRes, detailRes] = await Promise.all([
        inquiryQuickQuote.lines(inquiryId),
        quoteId ? inquiryQuickQuote.detail(inquiryId, quoteId) : Promise.resolve(null),
      ]);
      if (!linesRes.success || !linesRes.data) {
        throw new Error(linesRes.message || '读取询价明细失败');
      }
      setLines(linesRes.data);
      const init: Record<string, string> = {};
      if (detailRes && detailRes.success && detailRes.data) {
        // 改价：优先用原报价单价，缺失的行退回目标价
        const quoted = new Map(
          detailRes.data.items.map((item) => [item.inquiryItemId, item.unitPrice])
        );
        linesRes.data.forEach((line) => {
          const value = quoted.get(line.inquiryItemId);
          init[line.inquiryItemId] =
            value != null
              ? String(value)
              : line.targetPrice == null
                ? ''
                : String(line.targetPrice);
        });
        setDeliveryDays(
          detailRes.data.deliveryDays != null ? String(detailRes.data.deliveryDays) : ''
        );
      } else {
        linesRes.data.forEach((line) => {
          init[line.inquiryItemId] = line.targetPrice == null ? '' : String(line.targetPrice);
        });
        setDeliveryDays('');
      }
      setPrices(init);
    } catch (err) {
      setLines([]);
      setError((err as { message?: string })?.message || '读取询价明细失败');
    } finally {
      setLoading(false);
    }
  }, [inquiryId, quoteId]);

  useEffect(() => {
    if (open) {
      void load();
    } else {
      setLines([]);
      setPrices({});
    }
  }, [load, open]);

  const parsed = useMemo(
    () =>
      lines.map((line) => ({
        line,
        price: prices[line.inquiryItemId] === '' ? null : Number(prices[line.inquiryItemId]),
      })),
    [lines, prices]
  );

  const total = useMemo(
    () =>
      parsed.reduce((sum, row) => {
        if (row.price == null || !Number.isFinite(row.price) || row.price < 0) return sum;
        return sum + row.price * row.line.quantity;
      }, 0),
    [parsed]
  );

  const invalid = useMemo(
    () => parsed.some((row) => row.price == null || !Number.isFinite(row.price) || row.price < 0),
    [parsed]
  );

  const handleSubmit = async () => {
    setSaving(true);
    setError(null);
    try {
      const items = parsed
        .filter((row) => row.price != null)
        .map((row) => ({
          inquiryItemId: row.line.inquiryItemId,
          unitPrice: Number(row.price),
        }));
      const payload = {
        items,
        deliveryDays: deliveryDays.trim() ? Number(deliveryDays) : undefined,
      };
      const res =
        editing && quoteId
          ? await inquiryQuickQuote.replace(inquiryId, quoteId, payload)
          : await inquiryQuickQuote.create(inquiryId, { ...payload, supplierId, submit: true });
      if (!res.success || !res.data) {
        throw new Error(res.message || (editing ? '修改报价失败' : '录入报价失败'));
      }
      addNotification({
        title: editing ? '报价已更新' : '报价已录入',
        message: `${supplierName} · ${res.data.quoteNo} · 合计 ${fmt(res.data.totalAmount)}`,
        type: 'success',
      });
      onDone();
    } catch (err) {
      setError(
        (err as { message?: string })?.message || (editing ? '修改报价失败' : '录入报价失败')
      );
    } finally {
      setSaving(false);
    }
  };

  return (
    <Dialog
      open={open}
      onClose={onClose}
      maxWidth='md'
      fullWidth
    >
      <DialogTitle>
        {editing ? '修改报价' : '录入报价'}
        {supplierName ? ` · ${supplierName}` : ''}
        {inquiryNo ? `（${inquiryNo}）` : ''}
      </DialogTitle>
      <DialogContent dividers>
        {loading ? (
          <Box sx={{ display: 'flex', justifyContent: 'center', py: 6 }}>
            <CircularProgress size={28} />
          </Box>
        ) : lines.length === 0 ? (
          <Alert severity='info'>这张询价单没有明细行，无法录入报价。</Alert>
        ) : (
          <Box sx={{ display: 'flex', flexDirection: 'column', gap: 2 }}>
            <Alert severity='info'>
              {editing
                ? '这是该供应商已提交的报价，改完直接保存即覆盖原报价；定标之后不能再改。'
                : '单价按目标价预填，按实际情况修改后提交。提交后该供应商立即计入「已提交」，可回到比价弹窗定标。'}
            </Alert>
            <TableContainer>
              <Table size='small'>
                <TableHead>
                  <TableRow>
                    <TableCell>物料</TableCell>
                    <TableCell align='right'>数量</TableCell>
                    <TableCell align='right'>目标价</TableCell>
                    <TableCell
                      align='right'
                      sx={{ width: 150 }}
                    >
                      报价单价
                    </TableCell>
                    <TableCell align='right'>小计</TableCell>
                  </TableRow>
                </TableHead>
                <TableBody>
                  {parsed.map(({ line, price }) => {
                    const lineTotal =
                      price == null || !Number.isFinite(price) || price < 0
                        ? null
                        : price * line.quantity;
                    return (
                      <TableRow key={line.inquiryItemId}>
                        <TableCell>
                          <Typography variant='body2'>{line.itemName}</Typography>
                          {line.specification ? (
                            <Typography
                              variant='caption'
                              color='text.secondary'
                            >
                              {line.specification}
                            </Typography>
                          ) : null}
                        </TableCell>
                        <TableCell align='right'>
                          {fmt(line.quantity, 0)} {line.unit || ''}
                        </TableCell>
                        <TableCell align='right'>{fmt(line.targetPrice)}</TableCell>
                        <TableCell align='right'>
                          <TextField
                            size='small'
                            type='number'
                            value={prices[line.inquiryItemId] ?? ''}
                            onChange={(e) =>
                              setPrices((prev) => ({
                                ...prev,
                                [line.inquiryItemId]: e.target.value,
                              }))
                            }
                            slotProps={{ htmlInput: { min: 0, step: 0.01 } }}
                            sx={{ width: 130 }}
                          />
                        </TableCell>
                        <TableCell align='right'>{fmt(lineTotal)}</TableCell>
                      </TableRow>
                    );
                  })}
                </TableBody>
              </Table>
            </TableContainer>
            <Box sx={{ display: 'flex', gap: 2, alignItems: 'center', flexWrap: 'wrap' }}>
              <TextField
                size='small'
                type='number'
                label='交期（天）'
                value={deliveryDays}
                onChange={(e) => setDeliveryDays(e.target.value)}
                slotProps={{ htmlInput: { min: 0 } }}
                sx={{ width: 150 }}
              />
              <Box sx={{ flexGrow: 1 }} />
              <Typography variant='body2'>
                合计：<strong>{fmt(total)}</strong>
              </Typography>
            </Box>
            {error && <Alert severity='error'>{error}</Alert>}
          </Box>
        )}
      </DialogContent>
      <DialogActions>
        <Button onClick={onClose}>取消</Button>
        <Button
          variant='contained'
          startIcon={<FilePlus size={16} />}
          disabled={saving || loading || lines.length === 0 || invalid}
          onClick={() => void handleSubmit()}
        >
          {editing ? '保存修改' : '提交报价'}
        </Button>
      </DialogActions>
    </Dialog>
  );
};

export default QuickQuoteDialog;
