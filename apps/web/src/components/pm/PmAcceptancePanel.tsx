import React, { useMemo, useState } from 'react';
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { useTranslation } from 'react-i18next';
import {
  Box,
  Button,
  Card,
  CardContent,
  CardHeader,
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
import { acceptanceApi } from '@/api/pm';
import type { AcceptanceItem, AcceptancePlan, AcceptanceRecord } from '@/api/pm';

/** 后端 acceptance_type 为自由文本，按 svc/pm 单测样例给三档常用值。 */
const ACCEPTANCE_TYPES = ['interim', 'preliminary', 'final'] as const;

/** complete/cancel 后计划为终态，条目与计划要素均不可再改（与后端 is_terminal 校验一致）。 */
const TERMINAL_PLAN_STATUSES = ['completed', 'cancelled'];

interface PmAcceptancePanelProps {
  projectId: string;
}

interface PlanForm {
  plan_name: string;
  acceptance_type: string;
  expected_date: string;
  acceptance_criteria: string;
}

interface ItemForm {
  item_name: string;
  item_description: string;
  required_standard: string;
}

interface EditingItem {
  id: string;
  actual_result: string;
  is_passed: '' | 'true' | 'false';
  comments: string;
}

interface RecordForm {
  acceptance_date: string;
  conclusion: string;
  score: string;
  accepted_by: string;
}

const EMPTY_PLAN_FORM: PlanForm = {
  plan_name: '',
  acceptance_type: 'interim',
  expected_date: '',
  acceptance_criteria: '',
};

const EMPTY_ITEM_FORM: ItemForm = {
  item_name: '',
  item_description: '',
  required_standard: '',
};

const EMPTY_RECORD_FORM: RecordForm = {
  acceptance_date: new Date().toISOString().slice(0, 10),
  conclusion: '',
  score: '',
  accepted_by: '',
};

const PmAcceptancePanel: React.FC<PmAcceptancePanelProps> = ({ projectId }) => {
  const { t } = useTranslation();
  const { success, error } = useNotification();
  const queryClient = useQueryClient();

  const baseKey = useMemo(() => QUERY_KEYS.PM.PROJECT(projectId), [projectId]);
  const [planFormOpen, setPlanFormOpen] = useState(false);
  const [planForm, setPlanForm] = useState<PlanForm>(EMPTY_PLAN_FORM);
  const [selectedPlanId, setSelectedPlanId] = useState<string | null>(null);
  const [itemFormOpen, setItemFormOpen] = useState(false);
  const [itemForm, setItemForm] = useState<ItemForm>(EMPTY_ITEM_FORM);
  const [editingItem, setEditingItem] = useState<EditingItem | null>(null);
  const [recordFormOpen, setRecordFormOpen] = useState(false);
  const [recordForm, setRecordForm] = useState<RecordForm>(EMPTY_RECORD_FORM);

  const plansQuery = useQuery({
    queryKey: [...baseKey, 'acceptance_plans'],
    queryFn: () => acceptanceApi.listPlans(projectId),
    enabled: !!projectId,
    staleTime: 5 * 60 * 1000,
  });

  const itemsQuery = useQuery({
    queryKey: [...baseKey, 'acceptance_items', selectedPlanId],
    queryFn: () => acceptanceApi.listItems(selectedPlanId || ''),
    enabled: !!selectedPlanId,
    staleTime: 5 * 60 * 1000,
  });

  const recordsQuery = useQuery({
    queryKey: [...baseKey, 'acceptance_records'],
    queryFn: () => acceptanceApi.listRecords(projectId),
    enabled: !!projectId,
    staleTime: 5 * 60 * 1000,
  });

  const plans = useMemo<AcceptancePlan[]>(
    () => (plansQuery.data?.success && plansQuery.data.data ? plansQuery.data.data : []),
    [plansQuery.data]
  );
  const items = useMemo<AcceptanceItem[]>(
    () => (itemsQuery.data?.success && itemsQuery.data.data ? itemsQuery.data.data : []),
    [itemsQuery.data]
  );
  const allRecords = useMemo<AcceptanceRecord[]>(
    () => (recordsQuery.data?.success && recordsQuery.data.data ? recordsQuery.data.data : []),
    [recordsQuery.data]
  );
  const planRecords = useMemo(
    () => allRecords.filter((record) => record.plan_id === selectedPlanId),
    [allRecords, selectedPlanId]
  );
  const selectedPlan = useMemo(
    () => plans.find((plan) => plan.id === selectedPlanId) ?? null,
    [plans, selectedPlanId]
  );
  const planEditable = !!selectedPlan && !TERMINAL_PLAN_STATUSES.includes(selectedPlan.status);

  const invalidatePlans = () =>
    queryClient.invalidateQueries({ queryKey: [...baseKey, 'acceptance_plans'] });
  const invalidateItems = () => {
    if (!selectedPlanId) return;
    queryClient.invalidateQueries({
      queryKey: [...baseKey, 'acceptance_items', selectedPlanId],
    });
  };
  const invalidateRecords = () =>
    queryClient.invalidateQueries({ queryKey: [...baseKey, 'acceptance_records'] });

  const createPlanMutation = useMutation({
    mutationFn: (form: PlanForm) =>
      acceptanceApi.createPlan(projectId, {
        plan_name: form.plan_name.trim(),
        acceptance_type: form.acceptance_type,
        expected_date: form.expected_date || undefined,
        acceptance_criteria: form.acceptance_criteria.trim() || undefined,
      }),
    onSuccess: (res) => {
      if (res.success) {
        success(t('pm.acceptance_page.k20'));
        setPlanFormOpen(false);
        setPlanForm(EMPTY_PLAN_FORM);
        void invalidatePlans();
      } else {
        error(res.message || t('pm.acceptance_page.k19'));
      }
    },
    onError: () => error(t('pm.acceptance_page.k19')),
  });

  const updatePlanMutation = useMutation({
    mutationFn: (input: { id: string; status: 'in_progress' | 'completed' | 'cancelled' }) =>
      acceptanceApi.updatePlan(input.id, { status: input.status }),
    onSuccess: (res) => {
      if (res.success) {
        success(t('pm.acceptance_page.k21'));
        void invalidatePlans();
      } else {
        error(res.message || t('pm.acceptance_page.k19'));
      }
    },
    onError: () => error(t('pm.acceptance_page.k19')),
  });

  const createItemMutation = useMutation({
    mutationFn: (input: { planId: string; form: ItemForm }) =>
      acceptanceApi.createItem(input.planId, {
        item_name: input.form.item_name.trim(),
        item_description: input.form.item_description.trim() || undefined,
        required_standard: input.form.required_standard.trim() || undefined,
      }),
    onSuccess: (res) => {
      if (res.success) {
        success(t('pm.acceptance_page.k22'));
        setItemFormOpen(false);
        setItemForm(EMPTY_ITEM_FORM);
        void invalidateItems();
      } else {
        error(res.message || t('pm.acceptance_page.k19'));
      }
    },
    onError: () => error(t('pm.acceptance_page.k19')),
  });

  const updateItemMutation = useMutation({
    mutationFn: (input: { id: string; form: EditingItem }) =>
      acceptanceApi.updateItem(input.id, {
        actual_result: input.form.actual_result.trim() || undefined,
        is_passed: input.form.is_passed === '' ? undefined : input.form.is_passed === 'true',
        comments: input.form.comments.trim() || undefined,
      }),
    onSuccess: (res) => {
      if (res.success) {
        success(t('pm.acceptance_page.k22'));
        setEditingItem(null);
        void invalidateItems();
      } else {
        error(res.message || t('pm.acceptance_page.k19'));
      }
    },
    onError: () => error(t('pm.acceptance_page.k19')),
  });

  const deleteItemMutation = useMutation({
    mutationFn: (id: string) => acceptanceApi.deleteItem(id),
    onSuccess: (res) => {
      if (res.success) {
        success(t('pm.acceptance_page.k23'));
        void invalidateItems();
      } else {
        error(res.message || t('pm.acceptance_page.k19'));
      }
    },
    onError: () => error(t('pm.acceptance_page.k19')),
  });

  const createRecordMutation = useMutation({
    mutationFn: (input: { planId: string; form: RecordForm }) =>
      acceptanceApi.createRecord(input.planId, {
        plan_id: input.planId,
        acceptance_date: input.form.acceptance_date,
        // 新建记录固定为待判定，结论通过 update 推进（与状态机 pending→passed/failed 一致）。
        status: 'pending',
        conclusion: input.form.conclusion.trim() || undefined,
        score: input.form.score || undefined,
        accepted_by: input.form.accepted_by.trim() || undefined,
      }),
    onSuccess: (res) => {
      if (res.success) {
        success(t('pm.acceptance_page.k24'));
        setRecordFormOpen(false);
        setRecordForm(EMPTY_RECORD_FORM);
        void invalidateRecords();
      } else {
        error(res.message || t('pm.acceptance_page.k19'));
      }
    },
    onError: () => error(t('pm.acceptance_page.k19')),
  });

  const updateRecordMutation = useMutation({
    mutationFn: (input: {
      id: string;
      status: 'passed' | 'failed' | 'pending';
      conclusion?: string;
    }) => acceptanceApi.updateRecord(input.id, input),
    onSuccess: (res) => {
      if (res.success) {
        success(t('pm.acceptance_page.k21'));
        void invalidateRecords();
      } else {
        error(res.message || t('pm.acceptance_page.k19'));
      }
    },
    onError: () => error(t('pm.acceptance_page.k19')),
  });

  const planStatusLabel = (status: string) =>
    ({
      pending: t('pm.acceptance_page.k10'),
      in_progress: t('pm.acceptance_page.k11'),
      completed: t('pm.acceptance_page.k12'),
      cancelled: t('pm.acceptance_page.k13'),
    })[status] || status;

  const recordStatusLabel = (status: string) =>
    ({
      pending: t('pm.acceptance_page.k14'),
      passed: t('pm.acceptance_page.k15'),
      failed: t('pm.acceptance_page.k16'),
    })[status] || status;

  const typeLabel = (type: string) =>
    ({
      interim: t('pm.acceptance_page.k30'),
      preliminary: t('pm.acceptance_page.k31'),
      final: t('pm.acceptance_page.k32'),
    })[type] || type;

  const passLabel = (value?: boolean | null) => {
    if (value === true) return t('pm.acceptance_page.k15');
    if (value === false) return t('pm.acceptance_page.k16');
    return t('pm.acceptance_page.k14');
  };

  if (plansQuery.isPending) {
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
          title={t('pm.acceptance_page.k0')}
          subheader={`${plans.length}`}
          action={
            <Button
              variant='contained'
              size='small'
              onClick={() => setPlanFormOpen((prev) => !prev)}
            >
              {t('pm.acceptance_page.k1')}
            </Button>
          }
        />
        <CardContent>
          {planFormOpen && (
            <Stack
              direction={{ xs: 'column', md: 'row' }}
              spacing={2}
              sx={{ mb: 3, alignItems: { md: 'center' } }}
            >
              <TextField
                size='small'
                required
                label={t('pm.acceptance_page.k2')}
                value={planForm.plan_name}
                onChange={(e) => setPlanForm((prev) => ({ ...prev, plan_name: e.target.value }))}
              />
              <TextField
                size='small'
                select
                label={t('pm.acceptance_page.k3')}
                value={planForm.acceptance_type}
                onChange={(e) =>
                  setPlanForm((prev) => ({ ...prev, acceptance_type: e.target.value }))
                }
                sx={{ minWidth: 140 }}
              >
                {ACCEPTANCE_TYPES.map((type) => (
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
                label={t('pm.acceptance_page.k4')}
                value={planForm.expected_date}
                onChange={(e) =>
                  setPlanForm((prev) => ({ ...prev, expected_date: e.target.value }))
                }
                slotProps={{ inputLabel: { shrink: true } }}
              />
              <TextField
                size='small'
                label={t('pm.acceptance_page.k5')}
                value={planForm.acceptance_criteria}
                onChange={(e) =>
                  setPlanForm((prev) => ({ ...prev, acceptance_criteria: e.target.value }))
                }
                sx={{ minWidth: 240 }}
              />
              <Button
                variant='contained'
                disabled={!planForm.plan_name.trim() || createPlanMutation.isPending}
                onClick={() => {
                  if (!planForm.plan_name.trim()) {
                    error(t('pm.acceptance_page.k33'));
                    return;
                  }
                  createPlanMutation.mutate(planForm);
                }}
              >
                {t('pm.acceptance_page.k6')}
              </Button>
              <Button
                variant='text'
                onClick={() => {
                  setPlanFormOpen(false);
                  setPlanForm(EMPTY_PLAN_FORM);
                }}
              >
                {t('pm.acceptance_page.k7')}
              </Button>
            </Stack>
          )}

          {plans.length === 0 ? (
            <Typography sx={{ py: 4, textAlign: 'center', color: 'text.secondary' }}>
              {t('pm.acceptance_page.k9')}
            </Typography>
          ) : (
            <Table size='small'>
              <TableHead>
                <TableRow>
                  <TableCell>{t('pm.acceptance_page.k2')}</TableCell>
                  <TableCell>{t('pm.acceptance_page.k3')}</TableCell>
                  <TableCell>{t('pm.acceptance_page.k4')}</TableCell>
                  <TableCell>{t('pm.acceptance_page.k5')}</TableCell>
                  <TableCell>{t('pm.acceptance_page.k8')}</TableCell>
                  <TableCell align='right' />
                </TableRow>
              </TableHead>
              <TableBody>
                {plans.map((plan) => (
                  <TableRow
                    key={plan.id}
                    hover
                    selected={plan.id === selectedPlanId}
                    onClick={() => setSelectedPlanId(plan.id)}
                    sx={{ cursor: 'pointer' }}
                  >
                    <TableCell>{plan.plan_name}</TableCell>
                    <TableCell>{typeLabel(plan.acceptance_type)}</TableCell>
                    <TableCell>
                      {plan.expected_date ? new Date(plan.expected_date).toLocaleDateString() : '-'}
                    </TableCell>
                    <TableCell sx={{ maxWidth: 260 }}>{plan.acceptance_criteria || '-'}</TableCell>
                    <TableCell>
                      <StatusBadge
                        status={plan.status}
                        label={planStatusLabel(plan.status)}
                      />
                    </TableCell>
                    <TableCell
                      align='right'
                      onClick={(e) => e.stopPropagation()}
                    >
                      {plan.status === 'pending' && (
                        <Button
                          size='small'
                          disabled={updatePlanMutation.isPending}
                          onClick={() =>
                            updatePlanMutation.mutate({ id: plan.id, status: 'in_progress' })
                          }
                        >
                          {t('pm.acceptance_page.k17')}
                        </Button>
                      )}
                      {plan.status === 'in_progress' && (
                        <Button
                          size='small'
                          disabled={updatePlanMutation.isPending}
                          onClick={() =>
                            updatePlanMutation.mutate({ id: plan.id, status: 'completed' })
                          }
                        >
                          {t('pm.acceptance_page.k18')}
                        </Button>
                      )}
                      {(plan.status === 'pending' || plan.status === 'in_progress') && (
                        <Button
                          size='small'
                          color='error'
                          disabled={updatePlanMutation.isPending}
                          onClick={() =>
                            updatePlanMutation.mutate({ id: plan.id, status: 'cancelled' })
                          }
                        >
                          {t('pm.acceptance_page.k48')}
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

      {selectedPlan && (
        <Card>
          <CardHeader
            title={`${t('pm.acceptance_page.k25')} · ${selectedPlan.plan_name}`}
            subheader={`${planStatusLabel(selectedPlan.status)}`}
          />
          <CardContent>
            {!planEditable && (
              <Typography
                variant='body2'
                color='text.secondary'
                sx={{ mb: 2 }}
              >
                {t('pm.acceptance_page.k26')}
              </Typography>
            )}

            <Table size='small'>
              <TableHead>
                <TableRow>
                  <TableCell>{t('pm.acceptance_page.k27')}</TableCell>
                  <TableCell>{t('pm.acceptance_page.k28')}</TableCell>
                  <TableCell>{t('pm.acceptance_page.k34')}</TableCell>
                  <TableCell>{t('pm.acceptance_page.k35')}</TableCell>
                  <TableCell align='right' />
                </TableRow>
              </TableHead>
              <TableBody>
                {items.map((item) =>
                  editingItem && editingItem.id === item.id ? (
                    <TableRow key={item.id}>
                      <TableCell>{item.item_name}</TableCell>
                      <TableCell>{item.required_standard || '-'}</TableCell>
                      <TableCell>
                        <TextField
                          size='small'
                          value={editingItem.actual_result}
                          onChange={(e) =>
                            setEditingItem({ ...editingItem, actual_result: e.target.value })
                          }
                        />
                      </TableCell>
                      <TableCell>
                        <Stack
                          direction='row'
                          spacing={1}
                        >
                          <TextField
                            size='small'
                            select
                            value={editingItem.is_passed}
                            onChange={(e) =>
                              setEditingItem({
                                ...editingItem,
                                is_passed: e.target.value as '' | 'true' | 'false',
                              })
                            }
                            sx={{ minWidth: 100 }}
                          >
                            <MenuItem value=''>{t('pm.acceptance_page.k14')}</MenuItem>
                            <MenuItem value='true'>{t('pm.acceptance_page.k15')}</MenuItem>
                            <MenuItem value='false'>{t('pm.acceptance_page.k16')}</MenuItem>
                          </TextField>
                          <TextField
                            size='small'
                            label={t('pm.acceptance_page.k36')}
                            value={editingItem.comments}
                            onChange={(e) =>
                              setEditingItem({ ...editingItem, comments: e.target.value })
                            }
                          />
                        </Stack>
                      </TableCell>
                      <TableCell align='right'>
                        <Button
                          size='small'
                          disabled={updateItemMutation.isPending}
                          onClick={() =>
                            updateItemMutation.mutate({ id: item.id, form: editingItem })
                          }
                        >
                          {t('pm.acceptance_page.k6')}
                        </Button>
                        <Button
                          size='small'
                          onClick={() => setEditingItem(null)}
                        >
                          {t('pm.acceptance_page.k7')}
                        </Button>
                      </TableCell>
                    </TableRow>
                  ) : (
                    <TableRow key={item.id}>
                      <TableCell>{item.item_name}</TableCell>
                      <TableCell>{item.required_standard || '-'}</TableCell>
                      <TableCell>{item.actual_result || '-'}</TableCell>
                      <TableCell>
                        {passLabel(item.is_passed)}
                        {item.comments ? ` · ${item.comments}` : ''}
                      </TableCell>
                      <TableCell align='right'>
                        {planEditable && (
                          <>
                            <Button
                              size='small'
                              onClick={() =>
                                setEditingItem({
                                  id: item.id,
                                  actual_result: item.actual_result || '',
                                  is_passed:
                                    item.is_passed === true
                                      ? 'true'
                                      : item.is_passed === false
                                        ? 'false'
                                        : '',
                                  comments: item.comments || '',
                                })
                              }
                            >
                              {t('pm.acceptance_page.k37')}
                            </Button>
                            <Button
                              size='small'
                              color='error'
                              disabled={deleteItemMutation.isPending}
                              onClick={() => deleteItemMutation.mutate(item.id)}
                            >
                              {t('pm.acceptance_page.k23')}
                            </Button>
                          </>
                        )}
                      </TableCell>
                    </TableRow>
                  )
                )}
                {items.length === 0 && (
                  <TableRow>
                    <TableCell colSpan={5}>
                      <Typography
                        variant='body2'
                        color='text.secondary'
                      >
                        {t('pm.acceptance_page.k9')}
                      </Typography>
                    </TableCell>
                  </TableRow>
                )}
              </TableBody>
            </Table>

            {planEditable && (
              <Box sx={{ mt: 2 }}>
                <Button
                  size='small'
                  onClick={() => setItemFormOpen((prev) => !prev)}
                >
                  {t('pm.acceptance_page.k28')}
                </Button>
                {itemFormOpen && (
                  <Stack
                    direction={{ xs: 'column', md: 'row' }}
                    spacing={2}
                    sx={{ mt: 2, alignItems: { md: 'center' } }}
                  >
                    <TextField
                      size='small'
                      required
                      label={t('pm.acceptance_page.k27')}
                      value={itemForm.item_name}
                      onChange={(e) =>
                        setItemForm((prev) => ({ ...prev, item_name: e.target.value }))
                      }
                    />
                    <TextField
                      size='small'
                      label={t('pm.acceptance_page.k34')}
                      value={itemForm.required_standard}
                      onChange={(e) =>
                        setItemForm((prev) => ({ ...prev, required_standard: e.target.value }))
                      }
                    />
                    <TextField
                      size='small'
                      label={t('pm.acceptance_page.k38')}
                      value={itemForm.item_description}
                      onChange={(e) =>
                        setItemForm((prev) => ({ ...prev, item_description: e.target.value }))
                      }
                    />
                    <Button
                      variant='contained'
                      disabled={!itemForm.item_name.trim() || createItemMutation.isPending}
                      onClick={() => {
                        if (!itemForm.item_name.trim()) {
                          error(t('pm.acceptance_page.k33'));
                          return;
                        }
                        createItemMutation.mutate({
                          planId: selectedPlan.id,
                          form: itemForm,
                        });
                      }}
                    >
                      {t('pm.acceptance_page.k6')}
                    </Button>
                    <Button
                      variant='text'
                      onClick={() => {
                        setItemFormOpen(false);
                        setItemForm(EMPTY_ITEM_FORM);
                      }}
                    >
                      {t('pm.acceptance_page.k7')}
                    </Button>
                  </Stack>
                )}
              </Box>
            )}
          </CardContent>
        </Card>
      )}

      {selectedPlan && (
        <Card>
          <CardHeader
            title={t('pm.acceptance_page.k39')}
            subheader={`${planRecords.length}`}
            action={
              <Button
                variant='contained'
                size='small'
                disabled={!planEditable}
                onClick={() => setRecordFormOpen((prev) => !prev)}
              >
                {t('pm.acceptance_page.k40')}
              </Button>
            }
          />
          <CardContent>
            {recordFormOpen && planEditable && (
              <Stack
                direction={{ xs: 'column', md: 'row' }}
                spacing={2}
                sx={{ mb: 3, alignItems: { md: 'center' } }}
              >
                <TextField
                  size='small'
                  type='date'
                  required
                  label={t('pm.acceptance_page.k41')}
                  value={recordForm.acceptance_date}
                  onChange={(e) =>
                    setRecordForm((prev) => ({ ...prev, acceptance_date: e.target.value }))
                  }
                  slotProps={{ inputLabel: { shrink: true } }}
                />
                <TextField
                  size='small'
                  label={t('pm.acceptance_page.k42')}
                  value={recordForm.conclusion}
                  onChange={(e) =>
                    setRecordForm((prev) => ({ ...prev, conclusion: e.target.value }))
                  }
                  sx={{ minWidth: 220 }}
                />
                <TextField
                  size='small'
                  type='number'
                  label={t('pm.acceptance_page.k43')}
                  value={recordForm.score}
                  onChange={(e) => setRecordForm((prev) => ({ ...prev, score: e.target.value }))}
                  sx={{ width: 120 }}
                />
                <TextField
                  size='small'
                  label={t('pm.acceptance_page.k44')}
                  value={recordForm.accepted_by}
                  onChange={(e) =>
                    setRecordForm((prev) => ({ ...prev, accepted_by: e.target.value }))
                  }
                />
                <Button
                  variant='contained'
                  disabled={createRecordMutation.isPending}
                  onClick={() =>
                    createRecordMutation.mutate({
                      planId: selectedPlan.id,
                      form: recordForm,
                    })
                  }
                >
                  {t('pm.acceptance_page.k6')}
                </Button>
                <Button
                  variant='text'
                  onClick={() => {
                    setRecordFormOpen(false);
                    setRecordForm(EMPTY_RECORD_FORM);
                  }}
                >
                  {t('pm.acceptance_page.k7')}
                </Button>
              </Stack>
            )}

            <Table size='small'>
              <TableHead>
                <TableRow>
                  <TableCell>{t('pm.acceptance_page.k41')}</TableCell>
                  <TableCell>{t('pm.acceptance_page.k8')}</TableCell>
                  <TableCell>{t('pm.acceptance_page.k42')}</TableCell>
                  <TableCell align='right'>{t('pm.acceptance_page.k43')}</TableCell>
                  <TableCell>{t('pm.acceptance_page.k44')}</TableCell>
                  <TableCell align='right' />
                </TableRow>
              </TableHead>
              <TableBody>
                {planRecords.map((record) => {
                  const terminal = record.status === 'passed';
                  return (
                    <TableRow key={record.id}>
                      <TableCell>
                        {record.acceptance_date
                          ? new Date(record.acceptance_date).toLocaleDateString()
                          : '-'}
                      </TableCell>
                      <TableCell>
                        <StatusBadge
                          status={record.status}
                          label={recordStatusLabel(record.status)}
                        />
                      </TableCell>
                      <TableCell>{record.conclusion || '-'}</TableCell>
                      <TableCell align='right'>
                        {record.score !== undefined && record.score !== null
                          ? Number(record.score).toFixed(2)
                          : '-'}
                      </TableCell>
                      <TableCell>{record.accepted_by || '-'}</TableCell>
                      <TableCell align='right'>
                        {!terminal && (
                          <>
                            <Button
                              size='small'
                              color='success'
                              disabled={updateRecordMutation.isPending}
                              onClick={() =>
                                updateRecordMutation.mutate({ id: record.id, status: 'passed' })
                              }
                            >
                              {t('pm.acceptance_page.k45')}
                            </Button>
                            {record.status === 'pending' && (
                              <Button
                                size='small'
                                color='error'
                                disabled={updateRecordMutation.isPending}
                                onClick={() =>
                                  updateRecordMutation.mutate({ id: record.id, status: 'failed' })
                                }
                              >
                                {t('pm.acceptance_page.k46')}
                              </Button>
                            )}
                          </>
                        )}
                        {record.status === 'failed' && (
                          <Button
                            size='small'
                            disabled={updateRecordMutation.isPending}
                            onClick={() =>
                              updateRecordMutation.mutate({ id: record.id, status: 'pending' })
                            }
                          >
                            {t('pm.acceptance_page.k47')}
                          </Button>
                        )}
                      </TableCell>
                    </TableRow>
                  );
                })}
                {planRecords.length === 0 && (
                  <TableRow>
                    <TableCell colSpan={6}>
                      <Typography
                        variant='body2'
                        color='text.secondary'
                      >
                        {t('pm.acceptance_page.k9')}
                      </Typography>
                    </TableCell>
                  </TableRow>
                )}
              </TableBody>
            </Table>
          </CardContent>
        </Card>
      )}
    </Box>
  );
};

export default PmAcceptancePanel;
