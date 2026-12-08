import React, { useMemo, useState } from 'react';
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { useTranslation } from 'react-i18next';
import {
  Box,
  Button,
  Card,
  CardContent,
  CardHeader,
  Dialog,
  DialogActions,
  DialogContent,
  DialogTitle,
  LinearProgress,
  MenuItem,
  Stack,
  Table,
  TableBody,
  TableCell,
  TableHead,
  TableRow,
  TextField,
  Typography,
} from '@mui/material';
import { StatusBadge } from '@/components/common';
import { useNotification } from '@/hooks/useNotification';
import { usePermission } from '@/hooks/usePermission';
import { QUERY_KEYS } from '@/lib/reactQuery';
import { settlementApi } from '@/api/pm';
import type { Settlement, SettlementAdjustment, SettlementItem } from '@/api/pm';
import { formatMoney } from '@/utils/format';

/** 后端 settlement_type 为自由文本，列表页只提供常用三档（与 svc/pm 单测样例一致）。 */
const SETTLEMENT_TYPES = ['monthly', 'quarterly', 'final'] as const;

/** 后端仅在 draft/rejected 允许推进（draft↔pending、rejected→draft）；approved 不可回退，前端同步冻结写操作。 */
const WRITABLE_STATUSES = ['draft', 'rejected'];

interface PmSettlementPanelProps {
  projectId: string;
}

interface SettlementCreateForm {
  settlement_name: string;
  settlement_type: string;
  settlement_period_start: string;
  settlement_period_end: string;
  description: string;
}

interface ItemForm {
  item_name: string;
  category: string;
  budget_amount: string;
  actual_amount: string;
  description: string;
}

interface EditingItem {
  id: string;
  item_name: string;
  category: string;
  actual_amount: string;
  description: string;
}

interface AdjustmentForm {
  adjustment_type: string;
  amount: string;
  reason: string;
  description: string;
}

const EMPTY_CREATE_FORM: SettlementCreateForm = {
  settlement_name: '',
  settlement_type: 'monthly',
  settlement_period_start: '',
  settlement_period_end: '',
  description: '',
};

const EMPTY_ITEM_FORM: ItemForm = {
  item_name: '',
  category: '',
  budget_amount: '',
  actual_amount: '',
  description: '',
};

const EMPTY_ADJUSTMENT_FORM: AdjustmentForm = {
  adjustment_type: 'deduction',
  amount: '',
  reason: '',
  description: '',
};

const PmSettlementPanel: React.FC<PmSettlementPanelProps> = ({ projectId }) => {
  const { t } = useTranslation();
  const { success, error } = useNotification();
  const { checkPermission } = usePermission();
  const canApprove = checkPermission('pm:settlement:update');
  const queryClient = useQueryClient();

  const baseKey = useMemo(() => QUERY_KEYS.PM.PROJECT(projectId), [projectId]);
  const [selectedId, setSelectedId] = useState<string | null>(null);
  const [createOpen, setCreateOpen] = useState(false);
  const [createForm, setCreateForm] = useState<SettlementCreateForm>(EMPTY_CREATE_FORM);
  const [itemFormOpen, setItemFormOpen] = useState(false);
  const [itemForm, setItemForm] = useState<ItemForm>(EMPTY_ITEM_FORM);
  const [editingItem, setEditingItem] = useState<EditingItem | null>(null);
  const [adjustmentFormOpen, setAdjustmentFormOpen] = useState(false);
  const [approveTarget, setApproveTarget] = useState<Settlement | null>(null);
  const [adjustmentForm, setAdjustmentForm] = useState<AdjustmentForm>(EMPTY_ADJUSTMENT_FORM);

  const settlementsQuery = useQuery({
    queryKey: [...baseKey, 'settlements'],
    queryFn: () => settlementApi.list(projectId),
    enabled: !!projectId,
    staleTime: 5 * 60 * 1000,
  });

  const itemsQuery = useQuery({
    queryKey: [...baseKey, 'settlement_items', selectedId],
    queryFn: () => settlementApi.items(selectedId || ''),
    enabled: !!selectedId,
    staleTime: 5 * 60 * 1000,
  });

  const adjustmentsQuery = useQuery({
    queryKey: [...baseKey, 'settlement_adjustments', selectedId],
    queryFn: () => settlementApi.adjustments(selectedId || ''),
    enabled: !!selectedId,
    staleTime: 5 * 60 * 1000,
  });

  const settlements = useMemo<Settlement[]>(
    () =>
      settlementsQuery.data?.success && settlementsQuery.data.data
        ? settlementsQuery.data.data
        : [],
    [settlementsQuery.data]
  );

  const items = useMemo<SettlementItem[]>(
    () => (itemsQuery.data?.success && itemsQuery.data.data ? itemsQuery.data.data : []),
    [itemsQuery.data]
  );

  const adjustments = useMemo<SettlementAdjustment[]>(
    () =>
      adjustmentsQuery.data?.success && adjustmentsQuery.data.data
        ? adjustmentsQuery.data.data
        : [],
    [adjustmentsQuery.data]
  );

  const selected = useMemo(
    () => settlements.find((item) => item.id === selectedId) ?? null,
    [settlements, selectedId]
  );

  const writable = !!selected && WRITABLE_STATUSES.includes(selected.status);

  const invalidateSettlements = () =>
    queryClient.invalidateQueries({ queryKey: [...baseKey, 'settlements'] });
  const invalidateDetail = () => {
    if (!selectedId) return;
    queryClient.invalidateQueries({ queryKey: [...baseKey, 'settlement_items', selectedId] });
    queryClient.invalidateQueries({
      queryKey: [...baseKey, 'settlement_adjustments', selectedId],
    });
  };

  const createMutation = useMutation({
    mutationFn: (form: SettlementCreateForm) =>
      settlementApi.create(projectId, {
        settlement_name: form.settlement_name.trim(),
        settlement_type: form.settlement_type,
        settlement_period_start: form.settlement_period_start || undefined,
        settlement_period_end: form.settlement_period_end || undefined,
        description: form.description.trim() || undefined,
      }),
    onSuccess: (res) => {
      if (res.success) {
        success(t('pm.settlement_page.k38'));
        setCreateOpen(false);
        setCreateForm(EMPTY_CREATE_FORM);
        void invalidateSettlements();
      } else {
        error(res.message || t('pm.settlement_page.k39'));
      }
    },
    onError: () => error(t('pm.settlement_page.k39')),
  });

  const statusMutation = useMutation({
    mutationFn: (input: { id: string; status: 'draft' | 'pending' }) =>
      settlementApi.update(input.id, { status: input.status }),
    onSuccess: (res, input) => {
      if (res.success) {
        success(
          input.status === 'pending' ? t('pm.settlement_page.k45') : t('pm.settlement_page.k46')
        );
        void invalidateSettlements();
      } else {
        error(res.message || t('pm.settlement_page.k39'));
      }
    },
    onError: () => error(t('pm.settlement_page.k39')),
  });

  const approveMutation = useMutation({
    mutationFn: (id: string) => settlementApi.approve(id),
    onSuccess: (res, id) => {
      if (res.success) {
        success(t('pm.settlement_page.k67'));
        setApproveTarget(null);
        setSelectedId(id);
        void invalidateSettlements();
        // 审批会回写项目 settled_amount/settled_at，需刷新项目主查询。
        void queryClient.invalidateQueries({ queryKey: baseKey, exact: true });
      } else {
        error(res.message || t('pm.settlement_page.k39'));
      }
    },
    onError: () => error(t('pm.settlement_page.k39')),
  });

  const createItemMutation = useMutation({
    mutationFn: (input: { settlementId: string; form: ItemForm }) =>
      settlementApi.createItem(input.settlementId, {
        item_name: input.form.item_name.trim(),
        category: input.form.category.trim() || undefined,
        budget_amount: input.form.budget_amount || 0,
        actual_amount: input.form.actual_amount || 0,
        description: input.form.description.trim() || undefined,
      }),
    onSuccess: (res) => {
      if (res.success) {
        success(t('pm.settlement_page.k54'));
        setItemFormOpen(false);
        setItemForm(EMPTY_ITEM_FORM);
        void invalidateDetail();
      } else {
        error(res.message || t('pm.settlement_page.k39'));
      }
    },
    onError: () => error(t('pm.settlement_page.k39')),
  });

  const updateItemMutation = useMutation({
    mutationFn: (input: { id: string; form: EditingItem }) =>
      settlementApi.updateItem(input.id, {
        item_name: input.form.item_name.trim(),
        category: input.form.category.trim() || undefined,
        actual_amount: input.form.actual_amount || 0,
        description: input.form.description.trim() || undefined,
      }),
    onSuccess: (res) => {
      if (res.success) {
        success(t('pm.settlement_page.k54'));
        setEditingItem(null);
        void invalidateDetail();
      } else {
        error(res.message || t('pm.settlement_page.k39'));
      }
    },
    onError: () => error(t('pm.settlement_page.k39')),
  });

  const deleteItemMutation = useMutation({
    mutationFn: (id: string) => settlementApi.deleteItem(id),
    onSuccess: (res) => {
      if (res.success) {
        success(t('pm.settlement_page.k55'));
        void invalidateDetail();
      } else {
        error(res.message || t('pm.settlement_page.k39'));
      }
    },
    onError: () => error(t('pm.settlement_page.k39')),
  });

  const createAdjustmentMutation = useMutation({
    mutationFn: (input: { settlementId: string; form: AdjustmentForm }) =>
      settlementApi.createAdjustment(input.settlementId, {
        adjustment_type: input.form.adjustment_type,
        amount: input.form.amount || 0,
        reason: input.form.reason.trim() || undefined,
        description: input.form.description.trim() || undefined,
      }),
    onSuccess: (res) => {
      if (res.success) {
        success(t('pm.settlement_page.k60'));
        setAdjustmentFormOpen(false);
        setAdjustmentForm(EMPTY_ADJUSTMENT_FORM);
        void invalidateDetail();
      } else {
        error(res.message || t('pm.settlement_page.k39'));
      }
    },
    onError: () => error(t('pm.settlement_page.k39')),
  });

  const itemsActualTotal = items.reduce((sum, item) => sum + Number(item.actual_amount || 0), 0);
  const mismatch =
    !!selected &&
    items.length > 0 &&
    Math.abs(itemsActualTotal - Number(selected.amount || 0)) > 0.005;

  const statusLabel = (status: string) =>
    ({
      draft: t('pm.settlement_page.k22'),
      pending: t('pm.settlement_page.k23'),
      approved: t('pm.settlement_page.k24'),
      rejected: t('pm.settlement_page.k25'),
    })[status] || status;

  const typeLabel = (type: string) =>
    ({
      monthly: t('pm.settlement_page.k40'),
      quarterly: t('pm.settlement_page.k41'),
      final: t('pm.settlement_page.k42'),
    })[type] || type;

  if (settlementsQuery.isPending) {
    return (
      <Box sx={{ p: 3 }}>
        <LinearProgress />
      </Box>
    );
  }

  return (
    <Box sx={{ display: 'flex', flexDirection: 'column', gap: 3 }}>
      <Card>
        <CardHeader
          title={t('pm.settlement_page.k0')}
          subheader={`${settlements.length}`}
          action={
            <Button
              variant='contained'
              size='small'
              onClick={() => setCreateOpen((prev) => !prev)}
            >
              {t('pm.settlement_page.k30')}
            </Button>
          }
        />
        <CardContent>
          {createOpen && (
            <Stack
              direction={{ xs: 'column', md: 'row' }}
              spacing={2}
              sx={{ mb: 3, alignItems: { md: 'center' } }}
            >
              <TextField
                size='small'
                required
                label={t('pm.settlement_page.k31')}
                value={createForm.settlement_name}
                onChange={(e) =>
                  setCreateForm((prev) => ({ ...prev, settlement_name: e.target.value }))
                }
              />
              <TextField
                size='small'
                select
                label={t('pm.settlement_page.k3')}
                value={createForm.settlement_type}
                onChange={(e) =>
                  setCreateForm((prev) => ({ ...prev, settlement_type: e.target.value }))
                }
                sx={{ minWidth: 140 }}
              >
                {SETTLEMENT_TYPES.map((type) => (
                  <MenuItem
                    key={type}
                    value={type}
                  >
                    {typeLabel(type)}
                  </MenuItem>
                ))}
              </TextField>
              <TextField
                size='small'
                type='date'
                label={t('pm.settlement_page.k33')}
                value={createForm.settlement_period_start}
                onChange={(e) =>
                  setCreateForm((prev) => ({
                    ...prev,
                    settlement_period_start: e.target.value,
                  }))
                }
                slotProps={{ inputLabel: { shrink: true } }}
              />
              <TextField
                size='small'
                type='date'
                label={t('pm.settlement_page.k34')}
                value={createForm.settlement_period_end}
                onChange={(e) =>
                  setCreateForm((prev) => ({ ...prev, settlement_period_end: e.target.value }))
                }
                slotProps={{ inputLabel: { shrink: true } }}
              />
              <TextField
                size='small'
                label={t('pm.settlement_page.k18')}
                value={createForm.description}
                onChange={(e) =>
                  setCreateForm((prev) => ({ ...prev, description: e.target.value }))
                }
              />
              <Button
                variant='contained'
                disabled={!createForm.settlement_name.trim() || createMutation.isPending}
                onClick={() => {
                  if (!createForm.settlement_name.trim()) {
                    error(t('pm.settlement_page.k64'));
                    return;
                  }
                  createMutation.mutate(createForm);
                }}
              >
                {t('pm.settlement_page.k36')}
              </Button>
              <Button
                variant='text'
                onClick={() => {
                  setCreateOpen(false);
                  setCreateForm(EMPTY_CREATE_FORM);
                }}
              >
                {t('pm.settlement_page.k37')}
              </Button>
            </Stack>
          )}

          {settlements.length === 0 ? (
            <Typography sx={{ py: 4, textAlign: 'center', color: 'text.secondary' }}>
              {t('pm.settlement_page.k9')}
            </Typography>
          ) : (
            <Table size='small'>
              <TableHead>
                <TableRow>
                  <TableCell>{t('pm.settlement_page.k1')}</TableCell>
                  <TableCell>{t('pm.settlement_page.k2')}</TableCell>
                  <TableCell>{t('pm.settlement_page.k3')}</TableCell>
                  <TableCell>{t('pm.settlement_page.k4')}</TableCell>
                  <TableCell align='right'>{t('pm.settlement_page.k5')}</TableCell>
                  <TableCell>{t('pm.settlement_page.k7')}</TableCell>
                  <TableCell>{t('pm.settlement_page.k8')}</TableCell>
                  <TableCell align='right' />
                </TableRow>
              </TableHead>
              <TableBody>
                {settlements.map((item) => (
                  <TableRow
                    key={item.id}
                    hover
                    selected={item.id === selectedId}
                    onClick={() => setSelectedId(item.id)}
                    sx={{ cursor: 'pointer' }}
                  >
                    <TableCell>{item.settlement_no || '-'}</TableCell>
                    <TableCell>{item.settlement_name || '-'}</TableCell>
                    <TableCell>{typeLabel(item.settlement_type)}</TableCell>
                    <TableCell>
                      {item.settlement_date
                        ? new Date(item.settlement_date).toLocaleDateString()
                        : '-'}
                    </TableCell>
                    <TableCell align='right'>
                      {formatMoney(Number(item.amount || 0))} {item.currency || ''}
                    </TableCell>
                    <TableCell>
                      <StatusBadge
                        status={item.status}
                        label={statusLabel(item.status)}
                      />
                    </TableCell>
                    <TableCell>
                      {item.settlement_period_start && item.settlement_period_end
                        ? `${new Date(item.settlement_period_start).toLocaleDateString()} ~ ${new Date(
                            item.settlement_period_end
                          ).toLocaleDateString()}`
                        : '-'}
                    </TableCell>
                    <TableCell
                      align='right'
                      onClick={(e) => e.stopPropagation()}
                    >
                      {item.status === 'draft' && (
                        <Button
                          size='small'
                          disabled={statusMutation.isPending}
                          onClick={() => statusMutation.mutate({ id: item.id, status: 'pending' })}
                        >
                          {t('pm.settlement_page.k43')}
                        </Button>
                      )}
                      {(item.status === 'pending' || item.status === 'rejected') && (
                        <Button
                          size='small'
                          disabled={statusMutation.isPending}
                          onClick={() => statusMutation.mutate({ id: item.id, status: 'draft' })}
                        >
                          {t('pm.settlement_page.k44')}
                        </Button>
                      )}
                      {(item.status === 'draft' || item.status === 'pending') && (
                        <Button
                          size='small'
                          color='success'
                          disabled={!canApprove}
                          title={canApprove ? undefined : t('pm.settlement_page.k68')}
                          onClick={() => setApproveTarget(item)}
                        >
                          {t('pm.settlement_page.k65')}
                        </Button>
                      )}
                    </TableCell>
                  </TableRow>
                ))}
              </TableBody>
            </Table>
          )}
        </CardContent>
      </Card>

      {selected && (
        <Card>
          <CardHeader
            title={`${t('pm.settlement_page.k10')} · ${
              selected.settlement_name || selected.settlement_no || ''
            }`}
            subheader={`${statusLabel(selected.status)}${
              selected.approved_at ? ` · ${new Date(selected.approved_at).toLocaleString()}` : ''
            }`}
          />
          <CardContent>
            {!writable && (
              <Typography
                variant='body2'
                color='text.secondary'
                sx={{ mb: 2 }}
              >
                {t('pm.settlement_page.k63')}
              </Typography>
            )}
            {mismatch && (
              <Typography
                variant='body2'
                color='warning.main'
                sx={{ mb: 2 }}
              >
                {t('pm.settlement_page.k21')}
              </Typography>
            )}

            <Table size='small'>
              <TableHead>
                <TableRow>
                  <TableCell>{t('pm.settlement_page.k48')}</TableCell>
                  <TableCell>{t('pm.settlement_page.k49')}</TableCell>
                  <TableCell align='right'>{t('pm.settlement_page.k11')}</TableCell>
                  <TableCell align='right'>{t('pm.settlement_page.k12')}</TableCell>
                  <TableCell align='right'>{t('pm.settlement_page.k13')}</TableCell>
                  <TableCell align='right'>{t('pm.settlement_page.k14')}</TableCell>
                  <TableCell align='right' />
                </TableRow>
              </TableHead>
              <TableBody>
                {items.map((item) =>
                  editingItem && editingItem.id === item.id ? (
                    <TableRow key={item.id}>
                      <TableCell>
                        <TextField
                          size='small'
                          value={editingItem.item_name}
                          onChange={(e) =>
                            setEditingItem({ ...editingItem, item_name: e.target.value })
                          }
                        />
                      </TableCell>
                      <TableCell>
                        <TextField
                          size='small'
                          value={editingItem.category}
                          onChange={(e) =>
                            setEditingItem({ ...editingItem, category: e.target.value })
                          }
                        />
                      </TableCell>
                      <TableCell align='right'>
                        {formatMoney(Number(item.budget_amount || 0))}
                      </TableCell>
                      <TableCell align='right'>
                        <TextField
                          size='small'
                          type='number'
                          value={editingItem.actual_amount}
                          onChange={(e) =>
                            setEditingItem({ ...editingItem, actual_amount: e.target.value })
                          }
                          sx={{ width: 120 }}
                        />
                      </TableCell>
                      <TableCell align='right'>
                        {formatMoney(Number(item.variance_amount || 0))}
                      </TableCell>
                      <TableCell align='right'>
                        {item.variance_percent !== undefined && item.variance_percent !== null
                          ? `${Number(item.variance_percent).toFixed(2)}%`
                          : '-'}
                      </TableCell>
                      <TableCell align='right'>
                        <Stack
                          direction='row'
                          spacing={1}
                          sx={{ justifyContent: 'flex-end' }}
                        >
                          <Button
                            size='small'
                            disabled={updateItemMutation.isPending}
                            onClick={() =>
                              updateItemMutation.mutate({ id: item.id, form: editingItem })
                            }
                          >
                            {t('pm.settlement_page.k36')}
                          </Button>
                          <Button
                            size='small'
                            onClick={() => setEditingItem(null)}
                          >
                            {t('pm.settlement_page.k37')}
                          </Button>
                        </Stack>
                      </TableCell>
                    </TableRow>
                  ) : (
                    <TableRow key={item.id}>
                      <TableCell>{item.item_name}</TableCell>
                      <TableCell>{item.category || '-'}</TableCell>
                      <TableCell align='right'>
                        {formatMoney(Number(item.budget_amount || 0))}
                      </TableCell>
                      <TableCell align='right'>
                        {formatMoney(Number(item.actual_amount || 0))}
                      </TableCell>
                      <TableCell align='right'>
                        {formatMoney(Number(item.variance_amount || 0))}
                      </TableCell>
                      <TableCell align='right'>
                        {item.variance_percent !== undefined && item.variance_percent !== null
                          ? `${Number(item.variance_percent).toFixed(2)}%`
                          : '-'}
                      </TableCell>
                      <TableCell align='right'>
                        {writable && (
                          <Stack
                            direction='row'
                            spacing={1}
                            sx={{ justifyContent: 'flex-end' }}
                          >
                            <Button
                              size='small'
                              onClick={() =>
                                setEditingItem({
                                  id: item.id,
                                  item_name: item.item_name,
                                  category: item.category || '',
                                  actual_amount: String(item.actual_amount ?? ''),
                                  description: item.description || '',
                                })
                              }
                            >
                              {t('pm.settlement_page.k52')}
                            </Button>
                            <Button
                              size='small'
                              color='error'
                              disabled={deleteItemMutation.isPending}
                              onClick={() => deleteItemMutation.mutate(item.id)}
                            >
                              {t('pm.settlement_page.k53')}
                            </Button>
                          </Stack>
                        )}
                      </TableCell>
                    </TableRow>
                  )
                )}
                {items.length === 0 && (
                  <TableRow>
                    <TableCell colSpan={7}>
                      <Typography
                        variant='body2'
                        color='text.secondary'
                      >
                        {t('pm.settlement_page.k9')}
                      </Typography>
                    </TableCell>
                  </TableRow>
                )}
              </TableBody>
            </Table>

            <Box sx={{ display: 'flex', gap: 4, mt: 2, alignItems: 'center' }}>
              <Typography variant='body2'>
                {t('pm.settlement_page.k19')}: {formatMoney(itemsActualTotal)}
              </Typography>
              <Typography variant='body2'>
                {t('pm.settlement_page.k20')}: {formatMoney(Number(selected.amount || 0))}
              </Typography>
              {writable && (
                <Button
                  size='small'
                  onClick={() => setItemFormOpen((prev) => !prev)}
                >
                  {t('pm.settlement_page.k47')}
                </Button>
              )}
            </Box>

            {writable && itemFormOpen && (
              <Stack
                direction={{ xs: 'column', md: 'row' }}
                spacing={2}
                sx={{ mt: 2, alignItems: { md: 'center' } }}
              >
                <TextField
                  size='small'
                  required
                  label={t('pm.settlement_page.k48')}
                  value={itemForm.item_name}
                  onChange={(e) => setItemForm((prev) => ({ ...prev, item_name: e.target.value }))}
                />
                <TextField
                  size='small'
                  label={t('pm.settlement_page.k49')}
                  value={itemForm.category}
                  onChange={(e) => setItemForm((prev) => ({ ...prev, category: e.target.value }))}
                />
                <TextField
                  size='small'
                  type='number'
                  label={t('pm.settlement_page.k11')}
                  value={itemForm.budget_amount}
                  onChange={(e) =>
                    setItemForm((prev) => ({ ...prev, budget_amount: e.target.value }))
                  }
                />
                <TextField
                  size='small'
                  type='number'
                  label={t('pm.settlement_page.k12')}
                  value={itemForm.actual_amount}
                  onChange={(e) =>
                    setItemForm((prev) => ({ ...prev, actual_amount: e.target.value }))
                  }
                />
                <Button
                  variant='contained'
                  disabled={!itemForm.item_name.trim() || createItemMutation.isPending}
                  onClick={() => {
                    if (!itemForm.item_name.trim()) {
                      error(t('pm.settlement_page.k64'));
                      return;
                    }
                    createItemMutation.mutate({ settlementId: selected.id, form: itemForm });
                  }}
                >
                  {t('pm.settlement_page.k36')}
                </Button>
                <Button
                  variant='text'
                  onClick={() => {
                    setItemFormOpen(false);
                    setItemForm(EMPTY_ITEM_FORM);
                  }}
                >
                  {t('pm.settlement_page.k37')}
                </Button>
              </Stack>
            )}

            <Box sx={{ display: 'flex', alignItems: 'center', mt: 4, mb: 1, gap: 2 }}>
              <Typography variant='subtitle2'>{t('pm.settlement_page.k15')}</Typography>
              {writable && (
                <Button
                  size='small'
                  onClick={() => setAdjustmentFormOpen((prev) => !prev)}
                >
                  {t('pm.settlement_page.k56')}
                </Button>
              )}
            </Box>
            <Table size='small'>
              <TableHead>
                <TableRow>
                  <TableCell>{t('pm.settlement_page.k57')}</TableCell>
                  <TableCell align='right'>{t('pm.settlement_page.k5')}</TableCell>
                  <TableCell>{t('pm.settlement_page.k17')}</TableCell>
                  <TableCell>{t('pm.settlement_page.k18')}</TableCell>
                </TableRow>
              </TableHead>
              <TableBody>
                {adjustments.map((item) => (
                  <TableRow key={item.id}>
                    <TableCell>
                      {item.adjustment_type === 'deduction'
                        ? t('pm.settlement_page.k61')
                        : item.adjustment_type === 'addition'
                          ? t('pm.settlement_page.k62')
                          : item.adjustment_type}
                    </TableCell>
                    <TableCell align='right'>{formatMoney(Number(item.amount || 0))}</TableCell>
                    <TableCell>{item.reason || '-'}</TableCell>
                    <TableCell>{item.description || '-'}</TableCell>
                  </TableRow>
                ))}
                {adjustments.length === 0 && (
                  <TableRow>
                    <TableCell colSpan={4}>
                      <Typography
                        variant='body2'
                        color='text.secondary'
                      >
                        {t('pm.settlement_page.k9')}
                      </Typography>
                    </TableCell>
                  </TableRow>
                )}
              </TableBody>
            </Table>

            {writable && adjustmentFormOpen && (
              <Stack
                direction={{ xs: 'column', md: 'row' }}
                spacing={2}
                sx={{ mt: 2, alignItems: { md: 'center' } }}
              >
                <TextField
                  size='small'
                  select
                  label={t('pm.settlement_page.k57')}
                  value={adjustmentForm.adjustment_type}
                  onChange={(e) =>
                    setAdjustmentForm((prev) => ({
                      ...prev,
                      adjustment_type: e.target.value,
                    }))
                  }
                  sx={{ minWidth: 120 }}
                >
                  <MenuItem value='deduction'>{t('pm.settlement_page.k61')}</MenuItem>
                  <MenuItem value='addition'>{t('pm.settlement_page.k62')}</MenuItem>
                </TextField>
                <TextField
                  size='small'
                  type='number'
                  label={t('pm.settlement_page.k58')}
                  value={adjustmentForm.amount}
                  onChange={(e) =>
                    setAdjustmentForm((prev) => ({ ...prev, amount: e.target.value }))
                  }
                />
                <TextField
                  size='small'
                  label={t('pm.settlement_page.k59')}
                  value={adjustmentForm.reason}
                  onChange={(e) =>
                    setAdjustmentForm((prev) => ({ ...prev, reason: e.target.value }))
                  }
                />
                <TextField
                  size='small'
                  label={t('pm.settlement_page.k18')}
                  value={adjustmentForm.description}
                  onChange={(e) =>
                    setAdjustmentForm((prev) => ({ ...prev, description: e.target.value }))
                  }
                />
                <Button
                  variant='contained'
                  disabled={createAdjustmentMutation.isPending}
                  onClick={() =>
                    createAdjustmentMutation.mutate({
                      settlementId: selected.id,
                      form: adjustmentForm,
                    })
                  }
                >
                  {t('pm.settlement_page.k36')}
                </Button>
                <Button
                  variant='text'
                  onClick={() => {
                    setAdjustmentFormOpen(false);
                    setAdjustmentForm(EMPTY_ADJUSTMENT_FORM);
                  }}
                >
                  {t('pm.settlement_page.k37')}
                </Button>
              </Stack>
            )}
          </CardContent>
        </Card>
      )}

      <Dialog
        open={!!approveTarget}
        onClose={() => setApproveTarget(null)}
        maxWidth='xs'
        fullWidth
      >
        <DialogTitle>{t('pm.settlement_page.k65')}</DialogTitle>
        <DialogContent>
          <Typography variant='body2'>{t('pm.settlement_page.k66')}</Typography>
          {approveTarget && (
            <Typography
              variant='body2'
              sx={{ mt: 1, fontWeight: 500 }}
            >
              {approveTarget.settlement_name || approveTarget.settlement_no} ·{' '}
              {formatMoney(Number(approveTarget.amount || 0))}
            </Typography>
          )}
        </DialogContent>
        <DialogActions>
          <Button onClick={() => setApproveTarget(null)}>{t('pm.settlement_page.k37')}</Button>
          <Button
            variant='contained'
            color='success'
            disabled={approveMutation.isPending}
            onClick={() => approveTarget && approveMutation.mutate(approveTarget.id)}
          >
            {t('pm.settlement_page.k65')}
          </Button>
        </DialogActions>
      </Dialog>
    </Box>
  );
};

export default PmSettlementPanel;
