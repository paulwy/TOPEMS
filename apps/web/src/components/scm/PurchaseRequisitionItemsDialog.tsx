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
import type { PurchaseRequisitionItem, PurchaseRequisitionItemInput } from '@/api/scm';
import { useNotificationStore } from '@/store';
import i18n from '@/i18n';

interface PurchaseRequisitionItemsDialogProps {
  open: boolean;
  requisitionId: string;
  requisitionNo: string;
  /** 申请状态：只有 draft / pending 允许维护明细，与后端门禁一致 */
  requisitionStatus?: string;
  onClose: () => void;
  /** 明细变更后通知列表刷新金额与行数 */
  onChanged?: () => void;
}

/** 可维护明细的阶段；审批之后金额已对外承诺，前端同样收口。 */
const EDITABLE_STATUSES = ['draft', 'pending'];

/** 状态展示文案与列表一致（复用 purchase_requisition.k20-k25） */
const STATUS_LABEL_KEYS: Record<string, string> = {
  draft: 'scm.purchase_requisition.k20',
  pending: 'scm.purchase_requisition.k21',
  approved: 'scm.purchase_requisition.k22',
  rejected: 'scm.purchase_requisition.k23',
  cancelled: 'scm.purchase_requisition.k24',
  converted: 'scm.purchase_requisition.k25',
};

interface ItemFormState {
  product_code: string;
  item_name: string;
  specification: string;
  unit: string;
  quantity: string;
  unit_price: string;
  remarks: string;
}

const EMPTY_FORM: ItemFormState = {
  product_code: '',
  item_name: '',
  specification: '',
  unit: '',
  quantity: '1',
  unit_price: '',
  remarks: '',
};

const fmt = (value?: number | null, digits = 2): string =>
  value == null || !Number.isFinite(value) ? '-' : value.toFixed(digits);

const toForm = (line: PurchaseRequisitionItem): ItemFormState => ({
  product_code: line.product_code ?? '',
  item_name: line.item_name ?? '',
  specification: line.specification ?? '',
  unit: line.unit ?? '',
  quantity: line.quantity == null ? '' : String(line.quantity),
  unit_price: line.unit_price == null ? '' : String(line.unit_price),
  remarks: line.remarks ?? '',
});

/**
 * 采购申请明细（T36 新建）。
 *
 * 此前采购申请只有表头，写不出「买什么、买多少」，转出的订单也只能带一个
 * 表头金额。后端：GET/POST/PUT/DELETE /api/scm/purchase-requisitions/{id}/items[/{itemId}]，
 * 每次写操作都会重算申请 total_amount；仅 draft / pending 允许改。
 */
const PurchaseRequisitionItemsDialog: React.FC<PurchaseRequisitionItemsDialogProps> = ({
  open,
  requisitionId,
  requisitionNo,
  requisitionStatus,
  onClose,
  onChanged,
}) => {
  const addNotification = useNotificationStore((state) => state.addNotification);

  const [loading, setLoading] = useState(false);
  const [saving, setSaving] = useState(false);
  const [items, setItems] = useState<PurchaseRequisitionItem[]>([]);
  const [error, setError] = useState<string | null>(null);
  const [formOpen, setFormOpen] = useState(false);
  const [editingId, setEditingId] = useState<string | null>(null);
  const [form, setForm] = useState<ItemFormState>(EMPTY_FORM);
  const [formError, setFormError] = useState<string | null>(null);
  const [pendingDelete, setPendingDelete] = useState<PurchaseRequisitionItem | null>(null);

  const editable = EDITABLE_STATUSES.includes(requisitionStatus ?? '');

  const load = useCallback(async () => {
    if (!requisitionId) return;
    setLoading(true);
    setError(null);
    try {
      const res = await scmApi.purchaseRequisitions.listItems(requisitionId);
      if (!res.success || !res.data) {
        throw new Error(res.message || i18n.t('scm.purchase_requisition.k80'));
      }
      setItems(res.data.items ?? []);
    } catch (err) {
      setItems([]);
      setError((err as { message?: string })?.message || i18n.t('scm.purchase_requisition.k80'));
    } finally {
      setLoading(false);
    }
  }, [requisitionId]);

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

  const startEdit = (line: PurchaseRequisitionItem) => {
    setEditingId(line.id);
    setForm(toForm(line));
    setFormError(null);
    setFormOpen(true);
  };

  const buildPayload = (): PurchaseRequisitionItemInput | null => {
    const name = form.item_name.trim();
    if (!name) {
      setFormError(i18n.t('scm.purchase_requisition.k83'));
      return null;
    }
    const quantity = Number(form.quantity);
    if (!Number.isFinite(quantity) || quantity <= 0) {
      setFormError(i18n.t('scm.purchase_requisition.k84'));
      return null;
    }
    const priceRaw = form.unit_price.trim();
    const unitPrice = priceRaw === '' ? null : Number(priceRaw);
    if (unitPrice != null && (!Number.isFinite(unitPrice) || unitPrice < 0)) {
      setFormError(i18n.t('scm.purchase_requisition.k85'));
      return null;
    }
    return {
      product_code: form.product_code.trim() || null,
      item_name: name,
      specification: form.specification.trim() || null,
      unit: form.unit.trim() || null,
      quantity,
      unit_price: unitPrice,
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
        ? await scmApi.purchaseRequisitions.updateItem(requisitionId, editingId, payload)
        : await scmApi.purchaseRequisitions.createItem(requisitionId, payload);
      if (!res.success) {
        throw new Error(res.message || i18n.t('scm.purchase_requisition.k81'));
      }
      addNotification({
        title: i18n.t('scm.purchase_requisition.k86'),
        message: i18n.t('scm.purchase_requisition.k86'),
        type: 'success',
      });
      resetForm();
      await load();
      onChanged?.();
    } catch (err) {
      setFormError(
        (err as { message?: string })?.message || i18n.t('scm.purchase_requisition.k81')
      );
    } finally {
      setSaving(false);
    }
  };

  const handleDelete = async () => {
    if (!pendingDelete) return;
    setSaving(true);
    try {
      const res = await scmApi.purchaseRequisitions.deleteItem(requisitionId, pendingDelete.id);
      if (!res.success) {
        throw new Error(res.message || i18n.t('scm.purchase_requisition.k82'));
      }
      addNotification({
        title: i18n.t('scm.purchase_requisition.k87'),
        message: i18n.t('scm.purchase_requisition.k87'),
        type: 'success',
      });
      setPendingDelete(null);
      await load();
      onChanged?.();
    } catch (err) {
      addNotification({
        title: i18n.t('scm.purchase_requisition.k82'),
        message: (err as { message?: string })?.message || i18n.t('scm.purchase_requisition.k82'),
        type: 'error',
      });
    } finally {
      setSaving(false);
    }
  };

  const field = (
    key: keyof ItemFormState,
    labelKey: string,
    props: { type?: string; width?: number | string } = {}
  ) => (
    <TextField
      size='small'
      label={i18n.t(labelKey)}
      value={form[key]}
      type={props.type ?? 'text'}
      onChange={(e) => setForm((prev) => ({ ...prev, [key]: e.target.value }))}
      sx={{ width: props.width ?? 160 }}
    />
  );

  const statusLabel = requisitionStatus
    ? i18n.t(STATUS_LABEL_KEYS[requisitionStatus] ?? 'scm.purchase_requisition.k19')
    : '';

  return (
    <Dialog
      open={open}
      onClose={saving ? undefined : onClose}
      maxWidth='md'
      fullWidth
    >
      <DialogTitle>
        <Box sx={{ display: 'flex', alignItems: 'center', gap: 1 }}>
          <Typography variant='h6'>{i18n.t('scm.purchase_requisition.k65')}</Typography>
          <Typography
            variant='body2'
            color='text.secondary'
          >
            {requisitionNo || '-'}
          </Typography>
          {statusLabel ? (
            <Chip
              size='small'
              label={statusLabel}
            />
          ) : null}
        </Box>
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

        {!editable && !error ? (
          <Alert
            severity='info'
            sx={{ mb: 2 }}
          >
            {i18n.t('scm.purchase_requisition.k88')}
          </Alert>
        ) : null}

        {pendingDelete ? (
          <Alert
            severity='warning'
            sx={{ mb: 2 }}
            action={
              <Box sx={{ display: 'flex', gap: 1 }}>
                <Button
                  size='small'
                  color='error'
                  variant='contained'
                  disabled={saving}
                  onClick={handleDelete}
                >
                  {i18n.t('scm.purchase_requisition.k78')}
                </Button>
                <Button
                  size='small'
                  disabled={saving}
                  onClick={() => setPendingDelete(null)}
                >
                  {i18n.t('scm.purchase_requisition.k77')}
                </Button>
              </Box>
            }
          >
            {i18n.t('scm.purchase_requisition.k67')}: {pendingDelete.item_name}
          </Alert>
        ) : null}

        {formOpen ? (
          <Box sx={{ display: 'flex', flexWrap: 'wrap', gap: 1.5, mb: 2 }}>
            {field('product_code', 'scm.purchase_requisition.k66', { width: 140 })}
            {field('item_name', 'scm.purchase_requisition.k67', { width: 200 })}
            {field('specification', 'scm.purchase_requisition.k68', { width: 160 })}
            {field('unit', 'scm.purchase_requisition.k69', { width: 100 })}
            {field('quantity', 'scm.purchase_requisition.k70', { type: 'number', width: 110 })}
            {field('unit_price', 'scm.purchase_requisition.k71', { type: 'number', width: 120 })}
            {field('remarks', 'scm.purchase_requisition.k73', { width: 200 })}
            <Box sx={{ display: 'flex', alignItems: 'center', gap: 1 }}>
              <Button
                variant='contained'
                disabled={saving}
                onClick={handleSave}
              >
                {saving ? '…' : i18n.t('scm.purchase_requisition.k76')}
              </Button>
              <Button
                disabled={saving}
                onClick={resetForm}
              >
                {i18n.t('scm.purchase_requisition.k77')}
              </Button>
            </Box>
            {formError ? (
              <Alert
                severity='error'
                sx={{ width: '100%' }}
              >
                {formError}
              </Alert>
            ) : null}
          </Box>
        ) : null}

        {loading ? (
          <Box sx={{ display: 'flex', justifyContent: 'center', py: 4 }}>
            <CircularProgress size={24} />
          </Box>
        ) : items.length === 0 ? (
          <Typography
            variant='body2'
            color='text.secondary'
            sx={{ py: 2 }}
          >
            {i18n.t('scm.purchase_requisition.k89')}
          </Typography>
        ) : (
          <TableContainer sx={{ maxHeight: 360 }}>
            <Table
              size='small'
              stickyHeader
            >
              <TableHead>
                <TableRow>
                  <TableCell>{i18n.t('scm.purchase_requisition.k90')}</TableCell>
                  <TableCell>{i18n.t('scm.purchase_requisition.k66')}</TableCell>
                  <TableCell>{i18n.t('scm.purchase_requisition.k67')}</TableCell>
                  <TableCell>{i18n.t('scm.purchase_requisition.k68')}</TableCell>
                  <TableCell>{i18n.t('scm.purchase_requisition.k69')}</TableCell>
                  <TableCell align='right'>{i18n.t('scm.purchase_requisition.k70')}</TableCell>
                  <TableCell align='right'>{i18n.t('scm.purchase_requisition.k71')}</TableCell>
                  <TableCell align='right'>{i18n.t('scm.purchase_requisition.k72')}</TableCell>
                  <TableCell>{i18n.t('scm.purchase_requisition.k73')}</TableCell>
                  {editable ? <TableCell /> : null}
                </TableRow>
              </TableHead>
              <TableBody>
                {items.map((line) => (
                  <TableRow key={line.id}>
                    <TableCell>{line.line_no}</TableCell>
                    <TableCell>{line.product_code || '-'}</TableCell>
                    <TableCell>{line.item_name}</TableCell>
                    <TableCell>{line.specification || '-'}</TableCell>
                    <TableCell>{line.unit || '-'}</TableCell>
                    <TableCell align='right'>{fmt(line.quantity, 3)}</TableCell>
                    <TableCell align='right'>{fmt(line.unit_price, 4)}</TableCell>
                    <TableCell align='right'>{fmt(line.total_price)}</TableCell>
                    <TableCell>{line.remarks || '-'}</TableCell>
                    {editable ? (
                      <TableCell align='right'>
                        <Box sx={{ display: 'flex', gap: 0.5, justifyContent: 'flex-end' }}>
                          <Button
                            size='small'
                            startIcon={<Pencil size={14} />}
                            onClick={() => startEdit(line)}
                          >
                            {i18n.t('scm.purchase_requisition.k75')}
                          </Button>
                          <Button
                            size='small'
                            color='error'
                            startIcon={<Trash2 size={14} />}
                            onClick={() => setPendingDelete(line)}
                          >
                            {i18n.t('scm.purchase_requisition.k78')}
                          </Button>
                        </Box>
                      </TableCell>
                    ) : null}
                  </TableRow>
                ))}
              </TableBody>
            </Table>
          </TableContainer>
        )}

        {items.length > 0 ? (
          <Box sx={{ display: 'flex', justifyContent: 'flex-end', mt: 1.5, gap: 2 }}>
            <Typography
              variant='body2'
              color='text.secondary'
            >
              {i18n.t('scm.purchase_requisition.k79')}
            </Typography>
            <Typography variant='subtitle2'>{total.toFixed(2)}</Typography>
          </Box>
        ) : null}
      </DialogContent>

      <DialogActions>
        {editable && !formOpen ? (
          <Button
            startIcon={<Plus size={16} />}
            onClick={startCreate}
          >
            {i18n.t('scm.purchase_requisition.k74')}
          </Button>
        ) : null}
        <Button
          onClick={onClose}
          disabled={saving}
        >
          {i18n.t('scm.purchase_requisition.k77')}
        </Button>
      </DialogActions>
    </Dialog>
  );
};

export default PurchaseRequisitionItemsDialog;
