import { designTokens } from '@topems/tokens';
import { useCallback, useEffect, useMemo, useState } from 'react';
import { formatNumber } from '@/utils/format';
import {
  Ban,
  BarChart3,
  CalendarCheck,
  CheckCircle2,
  ClipboardCheck,
  List,
  RotateCcw,
  Send,
  ShieldAlert,
  ShieldCheck,
  TrendingDown,
  XCircle,
} from 'lucide-react';
import {
  Alert,
  Box,
  Button,
  Dialog,
  DialogActions,
  DialogContent,
  DialogTitle,
  Paper,
  Stack,
  TextField,
} from '@mui/material';
import CrudPage from '@/components/templates/CrudPage';
import type { RowAction } from '@/components/templates/list/types';
import { createCrudPageAdapter } from '@/schema-dsl/crudPageAdapter';
import { purchaseContractWizardSchema } from '@/schemas/scm';
import type { EntitySchema } from '@/schema-dsl';
import type { SchemaExtensions } from '@/schema-dsl/schemaExtensions';
import { scmApi } from '@/api/scm';
import type { PurchaseContract, ExecutionSummary } from '@/api/scm';
import PurchaseContractItemsDialog from '@/components/scm/PurchaseContractItemsDialog';
import ContractExecutionDialog from '@/components/scm/ContractExecutionDialog';
import ContractRenewalDialog from '@/components/scm/ContractRenewalDialog';
import ContractRenewalFollowupDialog from '@/components/scm/ContractRenewalFollowupDialog';
import ContractOrderabilityDialog from '@/components/scm/ContractOrderabilityDialog';
import ContractExecutionDeviationDialog from '@/components/scm/ContractExecutionDeviationDialog';
import ContractCompletenessDialog from '@/components/scm/ContractCompletenessDialog';
import ContractItemExecutionDialog from '@/components/scm/ContractItemExecutionDialog';
import { QUERY_KEYS } from '@/lib/reactQuery';
import { useTranslation } from 'react-i18next';
import { useQuery, useQueryClient } from '@tanstack/react-query';
import { useNotificationStore } from '@/store/notificationStore';
import i18n from '@/i18n';
import { useSearchParams } from 'react-router-dom';

const apiAdapter = createCrudPageAdapter(scmApi.purchaseContracts);

/** 合同执行总览（T56）：合同额 / 已下单额 / 执行率 / 未挂合同订单 */
const StatsCards: React.FC = () => {
  const { data: summary } = useQuery<ExecutionSummary | null>({
    queryKey: [...QUERY_KEYS.SCM.PURCHASE_CONTRACTS, 'execution-summary'],
    queryFn: async () => {
      const response = await scmApi.contractExecution.summary();
      if (response.success && response.data) {
        return response.data;
      }
      return null;
    },
    staleTime: 60 * 1000,
  });

  if (!summary) return null;

  const cards = [
    {
      label: i18n.t('scm.purchase_contract.k87'),
      value: String(summary.contract_active),
      sub: i18n.t('scm.purchase_contract.k91', { n: summary.contract_total }),
      color: 'primary.main',
    },
    {
      label: i18n.t('scm.purchase_contract.k88'),
      value: formatNumber(summary.contract_amount),
      sub: `${i18n.t('scm.purchase_contract.k79')} ${summary.execution_rate}%`,
      color: 'text.primary',
    },
    {
      label: i18n.t('scm.purchase_contract.k89'),
      value: formatNumber(summary.ordered_amount),
      sub: `${i18n.t('scm.purchase_contract.k90')} ${summary.order_unlinked}`,
      color: 'success.main',
    },
    {
      label: i18n.t('scm.purchase_contract.k90'),
      value: String(summary.order_unlinked),
      sub: `${i18n.t('scm.purchase_contract.k84')} ${formatNumber(summary.order_unlinked_amount)}`,
      color: summary.order_unlinked > 0 ? 'warning.main' : 'info.main',
    },
  ];

  return (
    <Stack
      direction='row'
      spacing={2}
      sx={{ mb: 2 }}
    >
      {cards.map((c) => (
        <Paper
          key={c.label}
          elevation={0}
          sx={{
            p: 2,
            flex: 1,
            border: '1px solid',
            borderColor: 'divider',
            borderRadius: 'var(--radius-lg, 12px)',
          }}
        >
          <Box
            sx={{ color: 'text.secondary', fontSize: designTokens.typography.fontSize.sm, mb: 0.5 }}
          >
            {c.label}
          </Box>
          <Box sx={{ fontSize: 26, fontWeight: 600, color: c.color }}>{c.value}</Box>
          <Box
            sx={{ color: 'text.secondary', fontSize: designTokens.typography.fontSize.xs, mt: 0.5 }}
          >
            {c.sub}
          </Box>
        </Paper>
      ))}
    </Stack>
  );
};

/** 草稿与被驳回可改：已提交/审批中的合同金额与条款必须冻结 */
const EDITABLE_STATUSES = ['draft', 'rejected'];
/** 审批中可被驳回 */
const REJECTABLE_STATUSES = ['pending'];
/** 已审批（已生效）可终止 */
const TERMINABLE_STATUSES = ['approved'];
/** 到期/已终止可续签回草稿 */
const RENEWABLE_STATUSES = ['expired', 'terminated'];

type WorkflowKind = 'reject' | 'terminate' | 'renew';

interface WorkflowDialogState {
  kind: WorkflowKind;
  target: PurchaseContract;
}

/**
 * SCM 采购合同页。
 *
 * T48：后端 submit/approve/reject/cancel/terminate/renew 六个状态机动作此前在页面上
 * 一个入口都没有，只能靠「编辑」直接改 status 绕过审批；这里补齐行操作，
 * 并按状态收口「编辑/删除」，避免点了才报 400。
 */
export default function ScmPurchaseContractPage() {
  const { t } = useTranslation('scm');
  const queryClient = useQueryClient();
  const addNotification = useNotificationStore((state) => state.addNotification);

  const [itemsTarget, setItemsTarget] = useState<PurchaseContract | null>(null);
  const [executionTarget, setExecutionTarget] = useState<PurchaseContract | null>(null);
  const [dialog, setDialog] = useState<WorkflowDialogState | null>(null);
  // T151：合同快到期却只能等它过期后才续签 —— 集中看板 + 提前发起续签
  const [renewalOpen, setRenewalOpen] = useState(false);
  // T152：续签退回草稿后没人重新提审 —— 单独队列 + 一键提审
  const [followupOpen, setFollowupOpen] = useState(false);
  // T153：下单前的合同额度体检 —— 过期/超额度会被后端拦，先在这里看
  const [orderabilityOpen, setOrderabilityOpen] = useState(false);
  // T155：合同执行得跟不跟得上时间 —— 时间进度 vs 金额执行进度
  const [deviationOpen, setDeviationOpen] = useState(false);
  const [completenessOpen, setCompletenessOpen] = useState(false);
  const [itemExecOpen, setItemExecOpen] = useState(false);
  const [searchParams, setSearchParams] = useSearchParams();

  useEffect(() => {
    const check = searchParams.get('check');
    if (
      check !== 'renewal' &&
      check !== 'renewal-followup' &&
      check !== 'orderability' &&
      check !== 'deviation'
    ) {
      return;
    }
    if (check === 'renewal') setRenewalOpen(true);
    else if (check === 'renewal-followup') setFollowupOpen(true);
    else if (check === 'deviation') setDeviationOpen(true);
    else setOrderabilityOpen(true);
    const next = new URLSearchParams(searchParams);
    next.delete('check');
    setSearchParams(next, { replace: true });
  }, [searchParams, setSearchParams]);
  const [reason, setReason] = useState('');
  const [renewExpiry, setRenewExpiry] = useState('');
  const [busy, setBusy] = useState(false);
  const [dialogError, setDialogError] = useState<string | null>(null);

  const runAction = useCallback(
    async (id: string, action: 'submit' | 'approve', successText: string) => {
      const api = scmApi.purchaseContracts;
      try {
        const res = action === 'submit' ? await api.submit(id) : await api.approve(id);
        if (res && res.success === false) {
          throw new Error(res.message || successText);
        }
        addNotification({ type: 'success', title: successText, message: '' });
        void queryClient.invalidateQueries();
      } catch (error) {
        addNotification({
          type: 'error',
          title: i18n.t('scm.purchase_contract.k65'),
          message: error instanceof Error ? error.message : String(error ?? ''),
        });
      }
    },
    [addNotification, queryClient]
  );

  const closeDialog = useCallback(() => {
    setDialog(null);
    setReason('');
    setRenewExpiry('');
    setDialogError(null);
    setBusy(false);
  }, []);

  const submitDialog = useCallback(async () => {
    if (!dialog) return;
    const api = scmApi.purchaseContracts;
    const id = String(dialog.target.id);
    setBusy(true);
    setDialogError(null);
    try {
      const res =
        dialog.kind === 'reject'
          ? await api.reject(id, reason || undefined)
          : dialog.kind === 'terminate'
            ? await api.terminate(id, reason || undefined)
            : await api.renew(id, renewExpiry ? { expiry_date: renewExpiry } : undefined);
      if (res && res.success === false) {
        throw new Error(res.message || i18n.t('scm.purchase_contract.k65'));
      }
      const successKey =
        dialog.kind === 'reject'
          ? 'scm.purchase_contract.k60'
          : dialog.kind === 'terminate'
            ? 'scm.purchase_contract.k62'
            : 'scm.purchase_contract.k64';
      addNotification({ type: 'success', title: i18n.t(successKey), message: '' });
      void queryClient.invalidateQueries();
      closeDialog();
    } catch (error) {
      setDialogError(error instanceof Error ? error.message : String(error ?? ''));
      setBusy(false);
    }
  }, [dialog, reason, renewExpiry, addNotification, queryClient, closeDialog]);

  const customRowActions: RowAction[] = useMemo(
    () => [
      {
        key: 'items',
        label: i18n.t('scm.purchase_contract.k67'),
        icon: <List size={16} />,
        color: 'primary',
        show: () => true,
        onClick: (row) => setItemsTarget(row as unknown as PurchaseContract),
      },
      {
        key: 'execution',
        label: i18n.t('scm.purchase_contract.k75'),
        icon: <BarChart3 size={16} />,
        color: 'primary',
        show: () => true,
        onClick: (row) => setExecutionTarget(row as unknown as PurchaseContract),
      },
      {
        key: 'submit',
        label: i18n.t('scm.purchase_contract.k55'),
        icon: <Send size={16} />,
        color: 'primary',
        show: (row) => EDITABLE_STATUSES.includes(String((row as { status?: string }).status)),
        onClick: (row) => {
          void runAction(
            String((row as { id?: string }).id),
            'submit',
            i18n.t('scm.purchase_contract.k56')
          );
        },
      },
      {
        key: 'approve',
        label: i18n.t('scm.purchase_contract.k57'),
        icon: <CheckCircle2 size={16} />,
        color: 'success',
        show: (row) => (row as { status?: string }).status === 'pending',
        onClick: (row) => {
          void runAction(
            String((row as { id?: string }).id),
            'approve',
            i18n.t('scm.purchase_contract.k58')
          );
        },
      },
      {
        key: 'reject',
        label: i18n.t('scm.purchase_contract.k59'),
        icon: <XCircle size={16} />,
        color: 'error',
        show: (row) => REJECTABLE_STATUSES.includes(String((row as { status?: string }).status)),
        onClick: (row) => {
          setDialog({ kind: 'reject', target: row as unknown as PurchaseContract });
        },
      },
      {
        key: 'terminate',
        label: i18n.t('scm.purchase_contract.k61'),
        icon: <Ban size={16} />,
        color: 'error',
        show: (row) => TERMINABLE_STATUSES.includes(String((row as { status?: string }).status)),
        onClick: (row) => {
          setDialog({ kind: 'terminate', target: row as unknown as PurchaseContract });
        },
      },
      {
        key: 'renew',
        label: i18n.t('scm.purchase_contract.k63'),
        icon: <RotateCcw size={16} />,
        color: 'primary',
        show: (row) => RENEWABLE_STATUSES.includes(String((row as { status?: string }).status)),
        onClick: (row) => {
          setDialog({ kind: 'renew', target: row as unknown as PurchaseContract });
        },
      },
    ],
    [runAction]
  );

  const rowActionGuard = useCallback(
    (_action: 'edit' | 'delete', row: Record<string, unknown>) =>
      EDITABLE_STATUSES.includes(String(row.status)),
    []
  );

  const dialogTitle = dialog
    ? dialog.kind === 'reject'
      ? i18n.t('scm.purchase_contract.k59')
      : dialog.kind === 'terminate'
        ? i18n.t('scm.purchase_contract.k61')
        : i18n.t('scm.purchase_contract.k63')
    : '';

  return (
    <>
      <CrudPage
        schema={purchaseContractWizardSchema as EntitySchema & SchemaExtensions}
        apiAdapter={apiAdapter}
        customRowActions={customRowActions}
        headerContent={
          <>
            <StatsCards />
            <Box sx={{ display: 'flex', justifyContent: 'flex-end', gap: 1, mb: 1 }}>
              <Button
                size='small'
                variant='outlined'
                startIcon={<CalendarCheck size={16} />}
                onClick={() => setRenewalOpen(true)}
              >
                {i18n.t('scm.contract_renewal.k33')}
              </Button>
              <Button
                size='small'
                variant='outlined'
                color='warning'
                startIcon={<ClipboardCheck size={16} />}
                onClick={() => setFollowupOpen(true)}
              >
                {i18n.t('scm.contract_renewal_followup.k29')}
              </Button>
              <Button
                size='small'
                variant='outlined'
                color='success'
                startIcon={<ShieldCheck size={16} />}
                onClick={() => setOrderabilityOpen(true)}
              >
                {i18n.t('scm.contract_orderability.k24')}
              </Button>
              <Button
                size='small'
                variant='outlined'
                color='warning'
                startIcon={<TrendingDown size={16} />}
                onClick={() => setDeviationOpen(true)}
              >
                {i18n.t('scm.contract_deviation.k26')}
              </Button>
              <Button
                size='small'
                variant='outlined'
                color='error'
                startIcon={<ShieldAlert size={16} />}
                onClick={() => setCompletenessOpen(true)}
              >
                {i18n.t('scm.contract_completeness.k23')}
              </Button>
              <Button
                size='small'
                variant='outlined'
                startIcon={<List size={16} />}
                onClick={() => setItemExecOpen(true)}
              >
                {i18n.t('scm.contract_item_exec.k24')}
              </Button>
            </Box>
          </>
        }
        rowActionGuard={rowActionGuard}
        breadcrumbs={[
          { label: t('scm.scm_purchase_contract_page.k1') },
          { label: t('scm.scm_purchase_contract_page.k0') },
        ]}
        // 后端合同增删改校验 scm:write（ModulePermission::PurchaseOrderWrite）。
        createPermission='scm:write'
        editPermission='scm:write'
        deletePermission='scm:write'
      />

      <PurchaseContractItemsDialog
        open={Boolean(itemsTarget)}
        contract={itemsTarget}
        onClose={() => setItemsTarget(null)}
      />

      <ContractRenewalDialog
        open={renewalOpen}
        onClose={() => setRenewalOpen(false)}
        onChanged={() => void queryClient.invalidateQueries()}
      />

      <ContractRenewalFollowupDialog
        open={followupOpen}
        onClose={() => setFollowupOpen(false)}
        onChanged={() => void queryClient.invalidateQueries()}
      />

      <ContractOrderabilityDialog
        open={orderabilityOpen}
        onClose={() => setOrderabilityOpen(false)}
      />

      <ContractExecutionDeviationDialog
        open={deviationOpen}
        onClose={() => setDeviationOpen(false)}
      />

      <ContractCompletenessDialog
        open={completenessOpen}
        onClose={() => setCompletenessOpen(false)}
      />

      <ContractItemExecutionDialog
        open={itemExecOpen}
        onClose={() => setItemExecOpen(false)}
      />

      <ContractExecutionDialog
        open={Boolean(executionTarget)}
        contract={executionTarget}
        onClose={() => setExecutionTarget(null)}
      />

      <Dialog
        open={Boolean(dialog)}
        onClose={busy ? undefined : closeDialog}
        maxWidth='sm'
        fullWidth
      >
        <DialogTitle>
          {dialogTitle}
          {dialog?.target?.contract_no ? ` · ${dialog.target.contract_no}` : ''}
        </DialogTitle>
        <DialogContent dividers>
          <Stack spacing={2}>
            {dialogError ? <Alert severity='error'>{dialogError}</Alert> : null}
            {dialog?.kind === 'renew' ? (
              <TextField
                label={i18n.t('scm.purchase_contract.k74')}
                type='date'
                size='small'
                value={renewExpiry}
                onChange={(e) => setRenewExpiry(e.target.value)}
                slotProps={{ inputLabel: { shrink: true } }}
                helperText={i18n.t('scm.purchase_contract.k71')}
              />
            ) : (
              <TextField
                label={
                  dialog?.kind === 'terminate'
                    ? i18n.t('scm.purchase_contract.k69')
                    : i18n.t('scm.purchase_contract.k68')
                }
                size='small'
                multiline
                minRows={2}
                value={reason}
                onChange={(e) => setReason(e.target.value)}
              />
            )}
            <Alert severity='info'>{i18n.t('scm.purchase_contract.k66')}</Alert>
          </Stack>
        </DialogContent>
        <DialogActions>
          <Button
            onClick={closeDialog}
            disabled={busy}
          >
            {i18n.t('scm.purchase_contract.k73')}
          </Button>
          <Button
            variant='contained'
            onClick={() => void submitDialog()}
            disabled={busy}
          >
            {i18n.t('scm.purchase_contract.k72')}
          </Button>
        </DialogActions>
      </Dialog>
    </>
  );
}
