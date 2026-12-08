import React, { useMemo, useState } from 'react';
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { useTranslation } from 'react-i18next';
import {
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
import { QUERY_KEYS } from '@/lib/reactQuery';
import { budgetApi } from '@/api/pm';
import type { Budget, BudgetItem } from '@/api/pm';

/** 状态机来自 svc/pm `budget_status.rs`：draft → pending → approved；approved 终态，后端无驳回动作。 */
const NEXT_ACTION: Record<string, 'submit' | 'approve' | null> = {
  draft: 'submit',
  pending: 'approve',
  approved: null,
};

interface PmBudgetPanelProps {
  projectId: string;
}

interface BudgetCreateForm {
  budget_code: string;
  budget_name: string;
  budget_type: string;
  total_amount: string;
}

interface ItemCreateForm {
  item_code: string;
  item_name: string;
  category: string;
  subcategory: string;
  budget_amount: string;
}

const EMPTY_BUDGET: BudgetCreateForm = {
  budget_code: '',
  budget_name: '',
  budget_type: 'project',
  total_amount: '',
};

const EMPTY_ITEM: ItemCreateForm = {
  item_code: '',
  item_name: '',
  category: '',
  subcategory: '',
  budget_amount: '',
};

const money = (value: number | string | undefined | null): string => {
  const n = Number(value ?? 0);
  if (!Number.isFinite(n)) return '-';
  return n.toLocaleString('zh-CN', { minimumFractionDigits: 2, maximumFractionDigits: 2 });
};

const PmBudgetPanel: React.FC<PmBudgetPanelProps> = ({ projectId }) => {
  const { t } = useTranslation();
  const { success, error } = useNotification();
  const queryClient = useQueryClient();

  const baseKey = useMemo(() => QUERY_KEYS.PM.PROJECT(projectId), [projectId]);
  const [createOpen, setCreateOpen] = useState(false);
  const [createForm, setCreateForm] = useState<BudgetCreateForm>(EMPTY_BUDGET);
  const [selectedId, setSelectedId] = useState<string | null>(null);
  const [itemOpen, setItemOpen] = useState(false);
  const [itemForm, setItemForm] = useState<ItemCreateForm>(EMPTY_ITEM);

  const budgetsQuery = useQuery({
    queryKey: [...baseKey, 'budgets'],
    queryFn: () => budgetApi.list(projectId),
    enabled: !!projectId,
    staleTime: 5 * 60 * 1000,
  });

  const budgets = useMemo<Budget[]>(
    () => (budgetsQuery.data?.success && budgetsQuery.data.data ? budgetsQuery.data.data : []),
    [budgetsQuery.data]
  );

  const selected = useMemo(
    () => budgets.find((item) => item.id === selectedId) ?? null,
    [budgets, selectedId]
  );

  const invalidate = () => queryClient.invalidateQueries({ queryKey: [...baseKey, 'budgets'] });

  const itemsQuery = useQuery({
    queryKey: [...baseKey, 'budgets', selectedId, 'items'],
    queryFn: () => budgetApi.items(selectedId || ''),
    enabled: !!selectedId,
    staleTime: 60 * 1000,
  });

  const items = useMemo<BudgetItem[]>(
    () => (itemsQuery.data?.success && itemsQuery.data.data ? itemsQuery.data.data : []),
    [itemsQuery.data]
  );

  const createMutation = useMutation({
    mutationFn: (form: BudgetCreateForm) =>
      budgetApi.create(projectId, {
        budget_code: form.budget_code.trim(),
        budget_name: form.budget_name.trim(),
        budget_type: form.budget_type.trim() || undefined,
        total_amount: Number(form.total_amount),
      }),
    onSuccess: (res) => {
      if (res.success) {
        success(t('pm.budget_page.k13'));
        setCreateOpen(false);
        setCreateForm(EMPTY_BUDGET);
        void invalidate();
      } else {
        error(res.message || t('pm.budget_page.k12'));
      }
    },
    onError: () => error(t('pm.budget_page.k12')),
  });

  const actionMutation = useMutation({
    mutationFn: (input: { id: string; action: 'submit' | 'approve' }) =>
      input.action === 'submit' ? budgetApi.submit(input.id) : budgetApi.approve(input.id),
    onSuccess: (res, input) => {
      if (res.success) {
        success(input.action === 'submit' ? t('pm.budget_page.k14') : t('pm.budget_page.k15'));
        void invalidate();
      } else {
        error(res.message || t('pm.budget_page.k12'));
      }
    },
    onError: () => error(t('pm.budget_page.k12')),
  });

  const itemMutation = useMutation({
    mutationFn: (input: { id: string; form: ItemCreateForm }) =>
      budgetApi.createItem(input.id, {
        item_code: input.form.item_code.trim() || undefined,
        item_name: input.form.item_name.trim(),
        category: input.form.category.trim() || undefined,
        subcategory: input.form.subcategory.trim() || undefined,
        budget_amount: Number(input.form.budget_amount),
      }),
    onSuccess: (res) => {
      if (res.success) {
        success(t('pm.budget_page.k23'));
        setItemOpen(false);
        setItemForm(EMPTY_ITEM);
        void queryClient.invalidateQueries({
          queryKey: [...baseKey, 'budgets', selectedId, 'items'],
        });
        void invalidate();
      } else {
        error(res.message || t('pm.budget_page.k12'));
      }
    },
    onError: () => error(t('pm.budget_page.k12')),
  });

  const statusLabel = (status: string | undefined) =>
    ({
      draft: t('pm.budget_page.k8'),
      pending: t('pm.budget_page.k9'),
      approved: t('pm.budget_page.k10'),
    })[status || 'draft'] ||
    status ||
    '-';

  const handleCreate = () => {
    if (!createForm.budget_name.trim() || !createForm.budget_code.trim()) {
      error(t('pm.budget_page.k24'));
      return;
    }
    if (!(Number(createForm.total_amount) > 0)) {
      error(t('pm.budget_page.k25'));
      return;
    }
    createMutation.mutate(createForm);
  };

  const handleCreateItem = () => {
    if (!selected) return;
    if (!itemForm.item_name.trim()) {
      error(t('pm.budget_page.k24'));
      return;
    }
    if (!(Number(itemForm.budget_amount) > 0)) {
      error(t('pm.budget_page.k25'));
      return;
    }
    itemMutation.mutate({ id: selected.id, form: itemForm });
  };

  return (
    <Stack spacing={2}>
      <Card>
        <CardHeader
          title={t('pm.budget_page.k0')}
          subheader={`${t('pm.budget_page.k38')}: ${budgets.length}`}
          action={
            <Button
              variant='contained'
              size='small'
              disabled={!projectId}
              onClick={() => setCreateOpen(true)}
            >
              {t('pm.budget_page.k1')}
            </Button>
          }
        />
        <CardContent>
          {budgetsQuery.isLoading ? (
            <LinearProgress />
          ) : budgets.length === 0 ? (
            <Typography color='text.secondary'>{t('pm.budget_page.k11')}</Typography>
          ) : (
            <Table size='small'>
              <TableHead>
                <TableRow>
                  <TableCell>{t('pm.budget_page.k26')}</TableCell>
                  <TableCell>{t('pm.budget_page.k3')}</TableCell>
                  <TableCell>{t('pm.budget_page.k27')}</TableCell>
                  <TableCell align='right'>{t('pm.budget_page.k30')}</TableCell>
                  <TableCell align='right'>{t('pm.budget_page.k28')}</TableCell>
                  <TableCell align='right'>{t('pm.budget_page.k29')}</TableCell>
                  <TableCell>{t('pm.budget_page.k31')}</TableCell>
                  <TableCell>{t('pm.budget_page.k16')}</TableCell>
                </TableRow>
              </TableHead>
              <TableBody>
                {budgets.map((budget) => {
                  const action = NEXT_ACTION[budget.status || 'draft'] ?? null;
                  return (
                    <TableRow
                      key={budget.id}
                      hover
                      selected={selectedId === budget.id}
                      onClick={() => setSelectedId(budget.id)}
                      sx={{ cursor: 'pointer' }}
                    >
                      <TableCell>{budget.budget_code}</TableCell>
                      <TableCell>{budget.budget_name}</TableCell>
                      <TableCell>{budget.budget_type || '-'}</TableCell>
                      <TableCell align='right'>{money(budget.total_amount)}</TableCell>
                      <TableCell align='right'>{money(budget.allocated_amount)}</TableCell>
                      <TableCell align='right'>{money(budget.spent_amount)}</TableCell>
                      <TableCell>
                        <StatusBadge
                          status={budget.status || 'draft'}
                          label={statusLabel(budget.status)}
                        />
                      </TableCell>
                      <TableCell>
                        {action && (
                          <Button
                            size='small'
                            variant='outlined'
                            disabled={actionMutation.isPending}
                            onClick={(event) => {
                              event.stopPropagation();
                              actionMutation.mutate({ id: budget.id, action });
                            }}
                          >
                            {action === 'submit'
                              ? t('pm.budget_page.k33')
                              : t('pm.budget_page.k34')}
                          </Button>
                        )}
                      </TableCell>
                    </TableRow>
                  );
                })}
              </TableBody>
            </Table>
          )}
        </CardContent>
      </Card>

      <Card>
        <CardHeader
          title={
            selected
              ? `${t('pm.budget_page.k17')} · ${selected.budget_name}`
              : t('pm.budget_page.k17')
          }
          action={
            <Button
              variant='outlined'
              size='small'
              disabled={!selected}
              onClick={() => {
                setItemForm(EMPTY_ITEM);
                setItemOpen(true);
              }}
            >
              {t('pm.budget_page.k21')}
            </Button>
          }
        />
        <CardContent>
          {!selected ? (
            <Typography color='text.secondary'>{t('pm.budget_page.k35')}</Typography>
          ) : itemsQuery.isLoading ? (
            <LinearProgress />
          ) : items.length === 0 ? (
            <Typography color='text.secondary'>{t('pm.budget_page.k22')}</Typography>
          ) : (
            <>
              <Table size='small'>
                <TableHead>
                  <TableRow>
                    <TableCell>{t('pm.budget_page.k26')}</TableCell>
                    <TableCell>{t('pm.budget_page.k18')}</TableCell>
                    <TableCell>{t('pm.budget_page.k19')}</TableCell>
                    <TableCell>{t('pm.budget_page.k32')}</TableCell>
                    <TableCell align='right'>{t('pm.budget_page.k20')}</TableCell>
                    <TableCell align='right'>{t('pm.budget_page.k28')}</TableCell>
                    <TableCell align='right'>{t('pm.budget_page.k29')}</TableCell>
                  </TableRow>
                </TableHead>
                <TableBody>
                  {items.map((item) => (
                    <TableRow key={item.id}>
                      <TableCell>{item.item_code || '-'}</TableCell>
                      <TableCell>{item.item_name}</TableCell>
                      <TableCell>{item.category || '-'}</TableCell>
                      <TableCell>{item.subcategory || '-'}</TableCell>
                      <TableCell align='right'>{money(item.budget_amount)}</TableCell>
                      <TableCell align='right'>{money(item.allocated_amount)}</TableCell>
                      <TableCell align='right'>{money(item.spent_amount)}</TableCell>
                    </TableRow>
                  ))}
                </TableBody>
              </Table>
              <Typography
                variant='caption'
                color='text.secondary'
                sx={{ display: 'block', mt: 1 }}
              >
                {t('pm.budget_page.k36')} {money(selected.total_amount)} · {t('pm.budget_page.k37')}{' '}
                {money(items.reduce((sum, item) => sum + Number(item.budget_amount || 0), 0))}
              </Typography>
            </>
          )}
        </CardContent>
      </Card>

      <Dialog
        open={createOpen}
        onClose={() => setCreateOpen(false)}
        maxWidth='sm'
        fullWidth
      >
        <DialogTitle>{t('pm.budget_page.k1')}</DialogTitle>
        <DialogContent>
          <Stack
            spacing={2}
            sx={{ pt: 1 }}
          >
            <TextField
              required
              label={t('pm.budget_page.k2')}
              value={createForm.budget_code}
              onChange={(e) => setCreateForm({ ...createForm, budget_code: e.target.value })}
            />
            <TextField
              required
              label={t('pm.budget_page.k3')}
              value={createForm.budget_name}
              onChange={(e) => setCreateForm({ ...createForm, budget_name: e.target.value })}
            />
            <TextField
              select
              label={t('pm.budget_page.k4')}
              value={createForm.budget_type}
              onChange={(e) => setCreateForm({ ...createForm, budget_type: e.target.value })}
            >
              {['project', 'phase', 'annual'].map((type) => (
                <MenuItem
                  key={type}
                  value={type}
                >
                  {type}
                </MenuItem>
              ))}
            </TextField>
            <TextField
              required
              type='number'
              label={t('pm.budget_page.k5')}
              value={createForm.total_amount}
              onChange={(e) => setCreateForm({ ...createForm, total_amount: e.target.value })}
            />
          </Stack>
        </DialogContent>
        <DialogActions>
          <Button onClick={() => setCreateOpen(false)}>{t('pm.budget_page.k7')}</Button>
          <Button
            variant='contained'
            disabled={createMutation.isPending}
            onClick={handleCreate}
          >
            {t('pm.budget_page.k6')}
          </Button>
        </DialogActions>
      </Dialog>

      <Dialog
        open={itemOpen}
        onClose={() => setItemOpen(false)}
        maxWidth='sm'
        fullWidth
      >
        <DialogTitle>{t('pm.budget_page.k21')}</DialogTitle>
        <DialogContent>
          <Stack
            spacing={2}
            sx={{ pt: 1 }}
          >
            <TextField
              label={t('pm.budget_page.k26')}
              value={itemForm.item_code}
              onChange={(e) => setItemForm({ ...itemForm, item_code: e.target.value })}
            />
            <TextField
              required
              label={t('pm.budget_page.k18')}
              value={itemForm.item_name}
              onChange={(e) => setItemForm({ ...itemForm, item_name: e.target.value })}
            />
            <Stack
              direction={{ xs: 'column', md: 'row' }}
              spacing={2}
            >
              <TextField
                fullWidth
                label={t('pm.budget_page.k19')}
                value={itemForm.category}
                onChange={(e) => setItemForm({ ...itemForm, category: e.target.value })}
              />
              <TextField
                fullWidth
                label={t('pm.budget_page.k32')}
                value={itemForm.subcategory}
                onChange={(e) => setItemForm({ ...itemForm, subcategory: e.target.value })}
              />
            </Stack>
            <TextField
              required
              type='number'
              label={t('pm.budget_page.k20')}
              value={itemForm.budget_amount}
              onChange={(e) => setItemForm({ ...itemForm, budget_amount: e.target.value })}
            />
          </Stack>
        </DialogContent>
        <DialogActions>
          <Button onClick={() => setItemOpen(false)}>{t('pm.budget_page.k7')}</Button>
          <Button
            variant='contained'
            disabled={itemMutation.isPending}
            onClick={handleCreateItem}
          >
            {t('pm.budget_page.k6')}
          </Button>
        </DialogActions>
      </Dialog>
    </Stack>
  );
};

export default PmBudgetPanel;
