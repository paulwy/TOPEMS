import React, { useCallback, useEffect, useMemo, useState } from 'react';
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
  Table,
  TableBody,
  TableCell,
  TableContainer,
  TableHead,
  TableRow,
  TextField,
  Typography,
} from '@mui/material';
import { Pencil, Plus, Trash2 } from 'lucide-react';
import { scmApi } from '@/api/scm';
import type { PurchaseOrderItem, PurchaseOrderItemInput } from '@/api/scm';
import { useNotificationStore } from '@/store';
import i18n from '@/i18n';

interface PurchaseOrderItemsDialogProps {
  open: boolean;
  orderId: string;
  orderNo: string;
  /** 订单状态：只有 draft / pending 允许维护明细，与后端门禁一致 */
  orderStatus?: string;
  onClose: () => void;
  /** 明细变更后通知列表刷新金额与行数 */
  onChanged?: () => void;
}

/** 可维护明细的阶段；审批之后金额已对外承诺，前端同样收口。 */
const EDITABLE_STATUSES = ['draft', 'pending'];

/** 状态展示文案与列表一致，避免弹窗里露出 pending/draft 之类的代码值 */
const STATUS_LABEL_KEYS: Record<string, string> = {
  draft: 'scm.purchase_order.k14',
  pending: 'scm.purchase_order.k15',
  approved: 'scm.purchase_order.k16',
  confirmed: 'scm.purchase_order.k17',
  completed: 'scm.purchase_order.k18',
  cancelled: 'scm.purchase_order.k19',
};

interface ItemFormState {
  item_name: string;
  specification: string;
  unit: string;
  quantity: string;
  unit_price: string;
  lead_time_days: string;
  remarks: string;
}

const EMPTY_FORM: ItemFormState = {
  item_name: '',
  specification: '',
  unit: '',
  quantity: '1',
  unit_price: '',
  lead_time_days: '',
  remarks: '',
};

const fmt = (value?: number | null, digits = 2): string =>
  value == null || !Number.isFinite(value) ? '-' : value.toFixed(digits);

const toForm = (line: PurchaseOrderItem): ItemFormState => ({
  item_name: line.item_name ?? '',
  specification: line.specification ?? '',
  unit: line.unit ?? '',
  quantity: line.quantity == null ? '' : String(line.quantity),
  unit_price: line.unit_price == null ? '' : String(line.unit_price),
  lead_time_days: line.lead_time_days == null ? '' : String(line.lead_time_days),
  remarks: line.remarks ?? '',
});

/**
 * 采购订单明细（T33 只读 → T34 可维护）。
 *
 * 后端：POST/PUT/DELETE /api/scm/purchase-orders/{id}/items[/{itemId}]，
 * 每次写操作都会重算订单 total_amount；仅 draft / pending 允许改。
 */
const PurchaseOrderItemsDialog: React.FC<PurchaseOrderItemsDialogProps> = ({
  open,
  orderId,
  orderNo,
  orderStatus,
  onClose,
  onChanged,
}) => {
  const addNotification = useNotificationStore((state) => state.addNotification);

  const [loading, setLoading] = useState(false);
  const [saving, setSaving] = useState(false);
  const [items, setItems] = useState<PurchaseOrderItem[]>([]);
  const [error, setError] = useState<string | null>(null);
  const [formOpen, setFormOpen] = useState(false);
  const [editingId, setEditingId] = useState<string | null>(null);
  const [form, setForm] = useState<ItemFormState>(EMPTY_FORM);
  const [formError, setFormError] = useState<string | null>(null);
  const [pendingDelete, setPendingDelete] = useState<PurchaseOrderItem | null>(null);

  const editable = EDITABLE_STATUSES.includes(orderStatus ?? '');

  /** T43：来自采购明细页的行在本弹窗只读（后端写入走另一条链路） */
  const isRowReadonly = (line: PurchaseOrderItem) =>
    line.editable === false || line.source === 'purchase';
  const readonlyLines = useMemo(() => items.filter((line) => isRowReadonly(line)).length, [items]);

  const load = useCallback(async () => {
    if (!orderId) return;
    setLoading(true);
    setError(null);
    try {
      const res = await scmApi.purchaseOrders.listItems(orderId);
      if (!res.success || !res.data) {
        throw new Error(res.message || i18n.t('scm.purchase_order.k67'));
      }
      setItems(res.data.items ?? []);
    } catch (err) {
      setItems([]);
      setError((err as { message?: string })?.message || i18n.t('scm.purchase_order.k67'));
    } finally {
      setLoading(false);
    }
  }, [orderId]);

  useEffect(() => {
    if (open) {
      void load();
    } else {
      setItems([]);
      setError(null);
      setFormOpen(false);
      setEditingId(null);
      setForm(EMPTY_FORM);
      setFormError(null);
      setPendingDelete(null);
    }
  }, [load, open]);

  const total = useMemo(
    () =>
      items.reduce((sum, line) => {
        const lineTotal = line.total_price ?? (line.quantity ?? 0) * (line.unit_price ?? 0);
        return sum + (Number.isFinite(lineTotal) ? lineTotal : 0);
      }, 0),
    [items]
  );

  const resetForm = () => {
    setFormOpen(false);
    setEditingId(null);
    setForm(EMPTY_FORM);
    setFormError(null);
  };

  const startCreate = () => {
    setEditingId(null);
    setForm(EMPTY_FORM);
    setFormError(null);
    setFormOpen(true);
  };

  const startEdit = (line: PurchaseOrderItem) => {
    setEditingId(line.id);
    setForm(toForm(line));
    setFormError(null);
    setFormOpen(true);
  };

  const buildPayload = (): PurchaseOrderItemInput | null => {
    const name = form.item_name.trim();
    if (!name) {
      setFormError(i18n.t('scm.purchase_order.k78'));
      return null;
    }
    const quantity = Number(form.quantity);
    if (!Number.isFinite(quantity) || quantity <= 0) {
      setFormError(i18n.t('scm.purchase_order.k77'));
      return null;
    }
    const priceRaw = form.unit_price.trim();
    const unitPrice = priceRaw === '' ? null : Number(priceRaw);
    if (unitPrice != null && (!Number.isFinite(unitPrice) || unitPrice < 0)) {
      setFormError(i18n.t('scm.purchase_order.k83'));
      return null;
    }
    const leadRaw = form.lead_time_days.trim();
    const leadDays = leadRaw === '' ? null : Number(leadRaw);
    return {
      item_name: name,
      specification: form.specification.trim() || null,
      unit: form.unit.trim() || null,
      quantity,
      unit_price: unitPrice,
      lead_time_days: leadDays != null && Number.isFinite(leadDays) ? Math.trunc(leadDays) : null,
      remarks: form.remarks.trim() || null,
    };
  };

  const handleSave = async () => {
    const payload = buildPayload();
    if (!payload) return;
    setSaving(true);
    setFormError(null);
    try {
      const res = editingId
        ? await scmApi.purchaseOrders.updateItem(orderId, editingId, payload)
        : await scmApi.purchaseOrders.createItem(orderId, payload);
      if (!res.success) {
        throw new Error(res.message || i18n.t('scm.purchase_order.k75'));
      }
      addNotification({
        title: i18n.t('scm.purchase_order.k75'),
        message: i18n.t('scm.purchase_order.k75'),
        type: 'success',
      });
      resetForm();
      await load();
      onChanged?.();
    } catch (err) {
      setFormError((err as { message?: string })?.message || i18n.t('scm.purchase_order.k75'));
    } finally {
      setSaving(false);
    }
  };

  const handleDelete = async () => {
    if (!pendingDelete) return;
    setSaving(true);
    try {
      const res = await scmApi.purchaseOrders.deleteItem(orderId, pendingDelete.id);
      if (!res.success) {
        throw new Error(res.message || i18n.t('scm.purchase_order.k76'));
      }
      addNotification({
        title: i18n.t('scm.purchase_order.k76'),
        message: i18n.t('scm.purchase_order.k76'),
        type: 'success',
      });
      setPendingDelete(null);
      await load();
      onChanged?.();
    } catch (err) {
      addNotification({
        title: i18n.t('scm.purchase_order.k76'),
        message: (err as { message?: string })?.message || i18n.t('scm.purchase_order.k76'),
        type: 'error',
      });
    } finally {
      setSaving(false);
    }
  };

  const field = (
    key: keyof ItemFormState,
    labelKey: string,
    extra: Record<string, unknown> = {}
  ) => (
    <TextField
      size='small'
      label={i18n.t(labelKey)}
      value={form[key]}
      onChange={(e) => setForm((prev) => ({ ...prev, [key]: e.target.value }))}
      fullWidth
      {...extra}
    />
  );

  return (
    <Dialog
      open={open}
      onClose={onClose}
      maxWidth='md'
      fullWidth
    >
      <DialogTitle>
        <Box sx={{ display: 'flex', alignItems: 'center', gap: 1 }}>
          <span>
            {i18n.t('scm.purchase_order.k56')}
            {orderNo ? ` · ${orderNo}` : ''}
          </span>
          {orderStatus && (
            <Chip
              size='small'
              variant='outlined'
              label={
                STATUS_LABEL_KEYS[orderStatus]
                  ? i18n.t(STATUS_LABEL_KEYS[orderStatus])
                  : orderStatus
              }
              sx={{ ml: 'auto' }}
            />
          )}
        </Box>
      </DialogTitle>
      <DialogContent dividers>
        {readonlyLines > 0 && (
          <Alert
            severity='info'
            sx={{ mb: 1.5 }}
          >
            {`${readonlyLines} ${i18n.t('scm.purchase_order.k86')}`}
          </Alert>
        )}

        {editable ? (
          <Box sx={{ display: 'flex', justifyContent: 'flex-end', pb: 1.5 }}>
            <Button
              size='small'
              variant='outlined'
              startIcon={<Plus size={16} />}
              onClick={startCreate}
              disabled={saving || loading || (formOpen && editingId == null)}
            >
              {i18n.t('scm.purchase_order.k69')}
            </Button>
          </Box>
        ) : (
          <Alert
            severity='info'
            sx={{ mb: 1.5 }}
          >
            {i18n.t('scm.purchase_order.k80')}
          </Alert>
        )}

        {formOpen && (
          <Box
            sx={{
              border: '1px solid',
              borderColor: 'divider',
              borderRadius: 'var(--radius-sm, 4px)',
              p: 1.5,
              mb: 1.5,
              backgroundColor: 'action.hover',
            }}
          >
            <Typography
              variant='subtitle2'
              sx={{ mb: 1 }}
            >
              {editingId ? i18n.t('scm.purchase_order.k70') : i18n.t('scm.purchase_order.k81')}
            </Typography>
            <Box
              sx={{
                display: 'grid',
                gap: 1,
                gridTemplateColumns: { xs: '1fr', sm: 'repeat(3, minmax(0, 1fr))' },
              }}
            >
              {field('item_name', 'scm.purchase_order.k58', { autoFocus: true })}
              {field('specification', 'scm.purchase_order.k59')}
              {field('unit', 'scm.purchase_order.k60')}
              {field('quantity', 'scm.purchase_order.k61', { type: 'number' })}
              {field('unit_price', 'scm.purchase_order.k62', { type: 'number' })}
              {field('lead_time_days', 'scm.purchase_order.k64', { type: 'number' })}
              <Box sx={{ gridColumn: { xs: '1', sm: '1 / span 3' } }}>
                {field('remarks', 'scm.purchase_order.k82')}
              </Box>
            </Box>
            {formError && (
              <Alert
                severity='error'
                sx={{ mt: 1 }}
              >
                {formError}
              </Alert>
            )}
            <Box sx={{ display: 'flex', justifyContent: 'flex-end', gap: 1, pt: 1 }}>
              <Button
                size='small'
                onClick={resetForm}
                disabled={saving}
              >
                {i18n.t('scm.purchase_order.k73')}
              </Button>
              <Button
                size='small'
                variant='contained'
                onClick={() => void handleSave()}
                disabled={saving}
              >
                {i18n.t('scm.purchase_order.k72')}
              </Button>
            </Box>
          </Box>
        )}

        {pendingDelete && (
          <Alert
            severity='warning'
            sx={{ mb: 1.5 }}
            action={
              <Box sx={{ display: 'flex', gap: 1 }}>
                <Button
                  size='small'
                  color='error'
                  variant='contained'
                  disabled={saving}
                  onClick={() => void handleDelete()}
                >
                  {i18n.t('scm.purchase_order.k74')}
                </Button>
                <Button
                  size='small'
                  onClick={() => setPendingDelete(null)}
                  disabled={saving}
                >
                  {i18n.t('scm.purchase_order.k73')}
                </Button>
              </Box>
            }
          >
            {`${i18n.t('scm.purchase_order.k71')} #${pendingDelete.line_no} ${pendingDelete.item_name}？`}
          </Alert>
        )}

        {loading ? (
          <Box sx={{ display: 'flex', justifyContent: 'center', py: 6 }}>
            <CircularProgress size={28} />
          </Box>
        ) : error ? (
          <Typography
            variant='body2'
            color='error'
          >
            {error}
          </Typography>
        ) : items.length === 0 ? (
          <Typography
            variant='body2'
            color='text.secondary'
          >
            {i18n.t('scm.purchase_order.k66')}
          </Typography>
        ) : (
          <TableContainer>
            <Table size='small'>
              <TableHead>
                <TableRow>
                  <TableCell>{i18n.t('scm.purchase_order.k57')}</TableCell>
                  <TableCell>{i18n.t('scm.purchase_order.k58')}</TableCell>
                  <TableCell align='right'>{i18n.t('scm.purchase_order.k61')}</TableCell>
                  <TableCell align='right'>{i18n.t('scm.purchase_order.k62')}</TableCell>
                  <TableCell align='right'>{i18n.t('scm.purchase_order.k63')}</TableCell>
                  <TableCell align='right'>{i18n.t('scm.purchase_order.k64')}</TableCell>
                  {editable && (
                    <TableCell align='right'>{i18n.t('scm.purchase_order.k79')}</TableCell>
                  )}
                </TableRow>
              </TableHead>
              <TableBody>
                {items.map((line) => (
                  <TableRow key={line.id}>
                    <TableCell>
                      {line.line_no}
                      {isRowReadonly(line) && line.item_no ? ` (${line.item_no})` : ''}
                    </TableCell>
                    <TableCell>
                      <Typography variant='body2'>{line.item_name}</Typography>
                      <Typography
                        variant='caption'
                        color='text.secondary'
                      >
                        {line.specification ? `${line.specification} · ` : ''}
                        {line.unit || '-'}
                      </Typography>
                    </TableCell>
                    <TableCell align='right'>{fmt(line.quantity, 3)}</TableCell>
                    <TableCell align='right'>{fmt(line.unit_price, 4)}</TableCell>
                    <TableCell align='right'>{fmt(line.total_price)}</TableCell>
                    <TableCell align='right'>{line.lead_time_days ?? '-'}</TableCell>
                    {editable && (
                      <TableCell align='right'>
                        {isRowReadonly(line) ? (
                          <Typography
                            variant='caption'
                            color='text.secondary'
                          >
                            {i18n.t('scm.purchase_order.k87')}
                          </Typography>
                        ) : (
                          <Box sx={{ display: 'flex', gap: 0.5, justifyContent: 'flex-end' }}>
                            <Button
                              size='small'
                              startIcon={<Pencil size={14} />}
                              onClick={() => startEdit(line)}
                              disabled={saving}
                            >
                              {i18n.t('scm.purchase_order.k70')}
                            </Button>
                            <Button
                              size='small'
                              color='error'
                              startIcon={<Trash2 size={14} />}
                              onClick={() => setPendingDelete(line)}
                              disabled={saving}
                            >
                              {i18n.t('scm.purchase_order.k71')}
                            </Button>
                          </Box>
                        )}
                      </TableCell>
                    )}
                  </TableRow>
                ))}
              </TableBody>
            </Table>
          </TableContainer>
        )}

        {!loading && !error && items.length > 0 && (
          <Box sx={{ display: 'flex', justifyContent: 'flex-end', pt: 2 }}>
            <Typography variant='body2'>
              {i18n.t('scm.purchase_order.k65')}：{fmt(total)}
            </Typography>
          </Box>
        )}
      </DialogContent>
      <DialogActions>
        <Button onClick={onClose}>{i18n.t('scm.purchase_order.k68')}</Button>
      </DialogActions>
    </Dialog>
  );
};

export default PurchaseOrderItemsDialog;
