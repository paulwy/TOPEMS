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
import { contractApi } from '@/api/pm';
import type { Contract } from '@/api/pm';

/** 状态取值来自 svc/pm `contract_status.rs`。 */
const CONTRACT_STATUS_LABEL_KEY: Record<string, string> = {
  draft: 'k11',
  pending: 'k12',
  approved: 'k13',
  rejected: 'k16',
  active: 'k14',
  completed: 'k15',
  cancelled: 'k34',
};

interface PmContractPanelProps {
  projectId: string;
}

interface ContractCreateForm {
  contractNo: string;
  contract_name: string;
  contract_type: string;
  party_a: string;
  party_b: string;
  amount: string;
  currency: string;
  sign_date: string;
  start_date: string;
  end_date: string;
}

const EMPTY_CREATE: ContractCreateForm = {
  contractNo: '',
  contract_name: '',
  contract_type: 'service',
  party_a: '',
  party_b: '',
  amount: '',
  currency: 'CNY',
  sign_date: '',
  start_date: '',
  end_date: '',
};

const money = (value: number | undefined | null, currency: string): string => {
  if (value === undefined || value === null) return '-';
  const n = Number(value);
  if (!Number.isFinite(n)) return '-';
  return `${currency || 'CNY'} ${n.toLocaleString('zh-CN', { minimumFractionDigits: 2, maximumFractionDigits: 2 })}`;
};

const PmContractPanel: React.FC<PmContractPanelProps> = ({ projectId }) => {
  const { t } = useTranslation();
  const { success, error } = useNotification();
  const queryClient = useQueryClient();

  const baseKey = useMemo(() => QUERY_KEYS.PM.PROJECT(projectId), [projectId]);
  const [createOpen, setCreateOpen] = useState(false);
  const [createForm, setCreateForm] = useState<ContractCreateForm>(EMPTY_CREATE);

  const contractsQuery = useQuery({
    queryKey: [...baseKey, 'contracts'],
    queryFn: () => contractApi.listForProject(projectId),
    enabled: !!projectId,
    staleTime: 5 * 60 * 1000,
  });

  const contracts = useMemo<Contract[]>(
    () =>
      contractsQuery.data?.success && contractsQuery.data.data ? contractsQuery.data.data : [],
    [contractsQuery.data]
  );

  const invalidate = () => queryClient.invalidateQueries({ queryKey: [...baseKey, 'contracts'] });

  const createMutation = useMutation({
    mutationFn: (form: ContractCreateForm) =>
      contractApi.createForProject(projectId, {
        contractNo: form.contractNo.trim(),
        contract_name: form.contract_name.trim(),
        contract_type: form.contract_type,
        party_a: form.party_a.trim(),
        party_b: form.party_b.trim(),
        amount: form.amount ? Number(form.amount) : undefined,
        currency: form.currency || 'CNY',
        sign_date: form.sign_date || undefined,
        start_date: form.start_date || undefined,
        end_date: form.end_date || undefined,
      }),
    onSuccess: (res) => {
      if (res.success) {
        success(t('pm.contract_page.k21'));
        setCreateOpen(false);
        setCreateForm(EMPTY_CREATE);
        void invalidate();
      } else {
        error(res.message || t('pm.contract_page.k20'));
      }
    },
    onError: () => error(t('pm.contract_page.k20')),
  });

  const actionMutation = useMutation({
    mutationFn: (input: { id: string; action: 'submit' | 'approve' | 'reject' }) => {
      if (input.action === 'submit') return contractApi.submit(input.id);
      if (input.action === 'approve') return contractApi.approve(input.id);
      return contractApi.reject(input.id);
    },
    onSuccess: (res, input) => {
      if (res.success) {
        success(
          input.action === 'submit'
            ? t('pm.contract_page.k22')
            : input.action === 'approve'
              ? t('pm.contract_page.k23')
              : t('pm.contract_page.k24')
        );
        void invalidate();
      } else {
        error(res.message || t('pm.contract_page.k20'));
      }
    },
    onError: () => error(t('pm.contract_page.k20')),
  });

  const statusLabel = (status: string) => {
    const key = CONTRACT_STATUS_LABEL_KEY[status];
    return key ? t(`pm.contract_page.${key}`) : status;
  };

  const actionsOf = (status: string): Array<'submit' | 'approve' | 'reject'> => {
    if (status === 'draft') return ['submit'];
    if (status === 'pending') return ['approve', 'reject'];
    return [];
  };

  const handleCreate = () => {
    if (!createForm.contractNo.trim() || !createForm.contract_name.trim()) {
      error(t('pm.contract_page.k25'));
      return;
    }
    if (!createForm.party_a.trim() || !createForm.party_b.trim()) {
      error(t('pm.contract_page.k26'));
      return;
    }
    createMutation.mutate(createForm);
  };

  return (
    <Stack spacing={2}>
      <Card>
        <CardHeader
          title={t('pm.contract_page.k0')}
          subheader={`${t('pm.contract_page.k30')}: ${contracts.length}`}
          action={
            <Button
              variant='contained'
              size='small'
              disabled={!projectId}
              onClick={() => setCreateOpen(true)}
            >
              {t('pm.contract_page.k1')}
            </Button>
          }
        />
        <CardContent>
          {contractsQuery.isLoading ? (
            <LinearProgress />
          ) : contracts.length === 0 ? (
            <Typography color='text.secondary'>{t('pm.contract_page.k17')}</Typography>
          ) : (
            <Table size='small'>
              <TableHead>
                <TableRow>
                  <TableCell>{t('pm.contract_page.k2')}</TableCell>
                  <TableCell>{t('pm.contract_page.k3')}</TableCell>
                  <TableCell>{t('pm.contract_page.k4')}</TableCell>
                  <TableCell>{t('pm.contract_page.k5')}</TableCell>
                  <TableCell align='right'>{t('pm.contract_page.k6')}</TableCell>
                  <TableCell>{t('pm.contract_page.k7')}</TableCell>
                  <TableCell>{t('pm.contract_page.k8')}</TableCell>
                </TableRow>
              </TableHead>
              <TableBody>
                {contracts.map((contract) => (
                  <TableRow key={contract.id}>
                    <TableCell>{contract.contractNo || '-'}</TableCell>
                    <TableCell>{contract.contract_name}</TableCell>
                    <TableCell>{contract.contract_type || '-'}</TableCell>
                    <TableCell>{contract.party_b || '-'}</TableCell>
                    <TableCell align='right'>{money(contract.amount, contract.currency)}</TableCell>
                    <TableCell>
                      <StatusBadge
                        status={contract.status}
                        label={statusLabel(contract.status)}
                      />
                    </TableCell>
                    <TableCell>
                      {contract.end_date ? contract.end_date.slice(0, 10) : '-'}
                    </TableCell>
                    <TableCell>
                      <Stack
                        direction='row'
                        spacing={1}
                      >
                        {actionsOf(contract.status).map((action) => (
                          <Button
                            key={action}
                            size='small'
                            variant='outlined'
                            disabled={actionMutation.isPending}
                            onClick={() => actionMutation.mutate({ id: contract.id, action })}
                          >
                            {action === 'submit'
                              ? t('pm.contract_page.k9')
                              : action === 'approve'
                                ? t('pm.contract_page.k10')
                                : t('pm.contract_page.k29')}
                          </Button>
                        ))}
                      </Stack>
                    </TableCell>
                  </TableRow>
                ))}
              </TableBody>
            </Table>
          )}
        </CardContent>
      </Card>

      <Dialog
        open={createOpen}
        onClose={() => setCreateOpen(false)}
        maxWidth='md'
        fullWidth
      >
        <DialogTitle>{t('pm.contract_page.k1')}</DialogTitle>
        <DialogContent>
          <Stack
            spacing={2}
            sx={{ pt: 1 }}
          >
            <Stack
              direction={{ xs: 'column', md: 'row' }}
              spacing={2}
            >
              <TextField
                fullWidth
                required
                label={t('pm.contract_page.k2')}
                value={createForm.contractNo}
                onChange={(e) => setCreateForm({ ...createForm, contractNo: e.target.value })}
              />
              <TextField
                fullWidth
                required
                label={t('pm.contract_page.k3')}
                value={createForm.contract_name}
                onChange={(e) => setCreateForm({ ...createForm, contract_name: e.target.value })}
              />
            </Stack>
            <Stack
              direction={{ xs: 'column', md: 'row' }}
              spacing={2}
            >
              <TextField
                fullWidth
                select
                label={t('pm.contract_page.k4')}
                value={createForm.contract_type}
                onChange={(e) => setCreateForm({ ...createForm, contract_type: e.target.value })}
              >
                {['service', 'purchase', 'sales', 'lease', 'subcontract'].map((type) => (
                  <MenuItem
                    key={type}
                    value={type}
                  >
                    {type}
                  </MenuItem>
                ))}
              </TextField>
              <TextField
                fullWidth
                required
                label={t('pm.contract_page.k18')}
                value={createForm.party_a}
                onChange={(e) => setCreateForm({ ...createForm, party_a: e.target.value })}
              />
              <TextField
                fullWidth
                required
                label={t('pm.contract_page.k19')}
                value={createForm.party_b}
                onChange={(e) => setCreateForm({ ...createForm, party_b: e.target.value })}
              />
            </Stack>
            <Stack
              direction={{ xs: 'column', md: 'row' }}
              spacing={2}
            >
              <TextField
                fullWidth
                type='number'
                label={t('pm.contract_page.k6')}
                value={createForm.amount}
                onChange={(e) => setCreateForm({ ...createForm, amount: e.target.value })}
              />
              <TextField
                fullWidth
                select
                label={t('pm.contract_page.k27')}
                value={createForm.currency}
                onChange={(e) => setCreateForm({ ...createForm, currency: e.target.value })}
              >
                {['CNY', 'USD', 'EUR'].map((currency) => (
                  <MenuItem
                    key={currency}
                    value={currency}
                  >
                    {currency}
                  </MenuItem>
                ))}
              </TextField>
            </Stack>
            <Stack
              direction={{ xs: 'column', md: 'row' }}
              spacing={2}
            >
              <TextField
                fullWidth
                type='date'
                label={t('pm.contract_page.k28')}
                value={createForm.sign_date}
                onChange={(e) => setCreateForm({ ...createForm, sign_date: e.target.value })}
                slotProps={{ inputLabel: { shrink: true } }}
              />
              <TextField
                fullWidth
                type='date'
                label={t('pm.contract_page.k31')}
                value={createForm.start_date}
                onChange={(e) => setCreateForm({ ...createForm, start_date: e.target.value })}
                slotProps={{ inputLabel: { shrink: true } }}
              />
              <TextField
                fullWidth
                type='date'
                label={t('pm.contract_page.k8')}
                value={createForm.end_date}
                onChange={(e) => setCreateForm({ ...createForm, end_date: e.target.value })}
                slotProps={{ inputLabel: { shrink: true } }}
              />
            </Stack>
          </Stack>
        </DialogContent>
        <DialogActions>
          <Button onClick={() => setCreateOpen(false)}>{t('pm.contract_page.k32')}</Button>
          <Button
            variant='contained'
            disabled={createMutation.isPending}
            onClick={handleCreate}
          >
            {t('pm.contract_page.k33')}
          </Button>
        </DialogActions>
      </Dialog>
    </Stack>
  );
};

export default PmContractPanel;
