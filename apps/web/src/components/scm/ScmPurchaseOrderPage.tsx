import { designTokens } from '@topems/tokens';
import { useCallback, useEffect, useMemo, useState } from 'react';
import { formatNumber } from '@/utils/format';
import {
  Box,
  Dialog,
  DialogActions,
  DialogContent,
  DialogTitle,
  Button,
  Paper,
  Stack,
  Alert,
  CircularProgress,
} from '@mui/material';
import {
  Ban,
  ClipboardCheck,
  Clock,
  Link,
  List,
  PackageCheck,
  Gauge,
  History,
  PackageOpen,
  Pencil,
  Scale,
  ShieldAlert,
  ShieldCheck,
  HeartPulse,
  TrendingUp,
  Wrench,
  Bell,
} from 'lucide-react';
import { useQuery, useQueryClient } from '@tanstack/react-query';
import CrudPage from '@/components/templates/CrudPage';
import type { RowAction } from '@/components/templates/list/types';
import { createCrudPageAdapter } from '@/schema-dsl/crudPageAdapter';
import { purchaseOrderSchema } from '@/schemas/scm';
import { registerPurchaseOrderItemsHandler } from '@/schemas/scm/purchaseOrder';
import { scmApi } from '@/api/scm';
import type { PurchaseOrder, PurchaseInboundOverview } from '@/api/scm';
import PurchaseOrderItemsDialog from '@/components/scm/PurchaseOrderItemsDialog';
import InboundReceiptDialog from '@/components/scm/InboundReceiptDialog';
import PurchaseOrderChangeDialog from '@/components/scm/PurchaseOrderChangeDialog';
import PurchaseOrderIntegrityDialog from '@/components/scm/PurchaseOrderIntegrityDialog';
import AllocationBatchDialog from '@/components/scm/AllocationBatchDialog';
import OrderFulfillmentDialog from '@/components/scm/OrderFulfillmentDialog';
import OrderDelayDialog from '@/components/scm/OrderDelayDialog';
import DraftReadinessDialog from '@/components/scm/DraftReadinessDialog';
import OrderApprovalDialog from '@/components/scm/OrderApprovalDialog';
import InboundTransferDialog from '@/components/scm/InboundTransferDialog';
import ReceiptBoardDialog from '@/components/scm/ReceiptBoardDialog';
import PoPriceBoardDialog from '@/components/scm/PoPriceBoardDialog';
import ChangeQuotaBoardDialog from '@/components/scm/ChangeQuotaBoardDialog';
import PoChangeLedgerDialog from '@/components/scm/PoChangeLedgerDialog';
import PoTerminationLedgerDialog from '@/components/scm/PoTerminationLedgerDialog';
import ContractLinkAuditDialog from '@/components/scm/ContractLinkAuditDialog';
import SupplierCoverageDialog from '@/components/scm/SupplierCoverageDialog';
import ContractPriceCheckDialog from '@/components/scm/ContractPriceCheckDialog';
import MaterialPriceSpreadDialog from '@/components/scm/MaterialPriceSpreadDialog';
import MaterialPriceTrendDialog from '@/components/scm/MaterialPriceTrendDialog';
import PoHealthActionDialog from '@/components/scm/PoHealthActionDialog';
import PoHealthReminderDialog from '@/components/scm/PoHealthReminderDialog';
import PoHealthClosureAuditDialog from '@/components/scm/PoHealthClosureAuditDialog';
import PoHealthCheckDialog from '@/components/scm/PoHealthCheckDialog';
import RequisitionSourceDialog from '@/components/scm/RequisitionSourceDialog';
import { allocationBatchApi } from '@/api/scm/allocationBatch';
import { purchaseOrderIntegrity } from '@/api/scm/purchaseOrderIntegrity';
import type { IntegrityOverview } from '@/api/scm/purchaseOrderIntegrity';
import PurchaseOrderTerminateDialog from '@/components/scm/PurchaseOrderTerminateDialog';
import { useTranslation } from 'react-i18next';
import { useSearchParams } from 'react-router-dom';
import { QUERY_KEYS } from '@/lib/reactQuery';
import { useNotificationStore } from '@/store/notificationStore';
import i18n from '@/i18n';

const apiAdapter = createCrudPageAdapter(scmApi.purchaseOrders);

/**
 * 转单概况卡（T57）：可转 / 已转 / 失败待重试 / 待审批。
 *
 * 后端 `POST /sync/purchase-order/{id}/to-inbound` 早就完整，但前端一直没有入口，
 * 而且全库没有一张 approved 订单 —— 这条链路在界面上等于不存在。
 */
interface InboundStatsCardsProps {
  onOpenReceipt?: () => void;
}

const InboundStatsCards: React.FC<InboundStatsCardsProps> = ({ onOpenReceipt }) => {
  const { data: overview } = useQuery<PurchaseInboundOverview | null>({
    queryKey: [...QUERY_KEYS.SCM.PURCHASE_ORDERS, 'inbound-overview'],
    queryFn: async () => {
      const res = await scmApi.purchaseOrders.inboundOverview();
      return res.success && res.data ? res.data : null;
    },
    staleTime: 30 * 1000,
  });

  if (!overview) return null;

  const cards = [
    {
      label: i18n.t('scm.purchase_order.k90'),
      value: String(overview.transferable_count),
      sub: `${i18n.t('scm.purchase_order.k92')} ${formatNumber(overview.transferable_amount)}`,
      color: overview.transferable_count > 0 ? 'primary.main' : 'text.secondary',
    },
    {
      label: i18n.t('scm.purchase_order.k91'),
      value: String(overview.transferred_count),
      sub: `${i18n.t('scm.purchase_order.k93')} ${overview.awaiting_receipt_count} · ${i18n.t('scm.inbound_receipt.k21')}`,
      color: 'success.main',
      onClick: onOpenReceipt,
      clickable: true,
    },
    {
      label: i18n.t('scm.purchase_order.k94'),
      value: String(overview.failed_count),
      sub: `${i18n.t('scm.purchase_order.k95')} ${overview.pending_count}`,
      color: overview.failed_count > 0 ? 'error.main' : 'text.secondary',
    },
    {
      label: i18n.t('scm.purchase_order.k96'),
      value: String(overview.order_total),
      sub: `${i18n.t('scm.purchase_order.k97')} ${overview.draft_count}`,
      color: 'info.main',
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
          onClick={'clickable' in c && c.clickable ? c.onClick : undefined}
          sx={{
            p: 2,
            flex: 1,
            border: '1px solid',
            borderColor: 'divider',
            borderRadius: 'var(--radius-lg, 12px)',
            cursor: 'clickable' in c && c.clickable ? 'pointer' : 'default',
            '&:hover':
              'clickable' in c && c.clickable ? { borderColor: 'success.main' } : undefined,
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

interface InboundDialogState {
  order: PurchaseOrder;
}

/**
 * SCM 采购订单页
 *
 * 此前复用 erp/PurchaseOrderPage（接 /api/erp/purchase-orders 空端点，
 * SCM 65 条真采购单不可见）；改为 schema 驱动，接 scm purchaseOrderApi。
 * T33：补「明细」行操作 —— 订单此前只有表头，明细与来源询价都看不到。
 * T57：补「转入库单」—— 后端链路完整但前端无入口，且 URL 里 `{id}` 从未插值。
 */
export default function ScmPurchaseOrderPage() {
  const { t } = useTranslation('scm');
  // T101：从画像/工作台跳进来时带着单号，落地即筛到那一笔
  const [searchParams, setSearchParams] = useSearchParams();
  const initialSearch = searchParams.get('keyword') ?? searchParams.get('supplier') ?? undefined;
  const queryClient = useQueryClient();
  const { addNotification } = useNotificationStore();
  const [itemsDialog, setItemsDialog] = useState<PurchaseOrder | null>(null);
  const [inboundDialog, setInboundDialog] = useState<InboundDialogState | null>(null);
  // T70：变更与终止剩余（仅执行中的订单）
  const [changeTarget, setChangeTarget] = useState<PurchaseOrder | null>(null);
  const [integrityOpen, setIntegrityOpen] = useState(false);
  const [batchOpen, setBatchOpen] = useState(false);
  const [fulfillmentOpen, setFulfillmentOpen] = useState(false);
  const [delayOpen, setDelayOpen] = useState(false);
  const [terminateTarget, setTerminateTarget] = useState<PurchaseOrder | null>(null);
  const [receiptOpen, setReceiptOpen] = useState(false);
  const [draftReadyOpen, setDraftReadyOpen] = useState(false);
  // T139：待审批单的审批体检 + 批量审批
  const [approvalOpen, setApprovalOpen] = useState(false);
  // T140：已审批单的转单体检 + 批量转入库
  const [transferOpen, setTransferOpen] = useState(false);
  // T141：待收入库单的收货体检 + 批量收货
  const [receiptBoardOpen, setReceiptBoardOpen] = useState(false);
  // T145：待下单明细级价格体检 + 批量改价
  const [priceOpen, setPriceOpen] = useState(false);
  // T154：改单前的合同额度预检（额度不够的单提前标出来）
  const [changeQuotaOpen, setChangeQuotaOpen] = useState(false);
  // T156：改单留痕的查询台账（加价/减价/交期调整/原因）
  const [changeLedgerOpen, setChangeLedgerOpen] = useState(false);
  // T157：终止剩余台账（谁家、什么原因、关掉多少金额）
  const [terminationLedgerOpen, setTerminationLedgerOpen] = useState(false);
  // T158：合同挂接体检（未挂/挂错供应商/挂到失效合同）
  const [linkAuditOpen, setLinkAuditOpen] = useState(false);
  const [supplierCoverageOpen, setSupplierCoverageOpen] = useState(false);
  const [contractPriceOpen, setContractPriceOpen] = useState(false);
  const [materialSpreadOpen, setMaterialSpreadOpen] = useState(false);
  const [priceTrendOpen, setPriceTrendOpen] = useState(false);
  const [healthActionOpen, setHealthActionOpen] = useState(false);
  const [healthReminderOpen, setHealthReminderOpen] = useState(false);
  const [healthAuditOpen, setHealthAuditOpen] = useState(false);
  const [healthCheckOpen, setHealthCheckOpen] = useState(false);
  const [sourceOpen, setSourceOpen] = useState(false);
  const [busy, setBusy] = useState(false);

  // T144：从「采购异常总览」跳进来时带 ?check=，落地直接打开对应体检面板
  useEffect(() => {
    const check = searchParams.get('check');
    if (!check) return;
    if (check === 'approval') setApprovalOpen(true);
    else if (check === 'transfer') setTransferOpen(true);
    else if (check === 'receipt') setReceiptBoardOpen(true);
    else if (check === 'price') setPriceOpen(true);
    else return;
    const next = new URLSearchParams(searchParams);
    next.delete('check');
    setSearchParams(next, { replace: true });
  }, [searchParams, setSearchParams]);

  // 配额分单批次里"有差异"的数量：非 0 就在订单页顶部提示，点开可核对
  const { data: allocationBatches } = useQuery({
    queryKey: ['scm', 'allocation-batches'],
    queryFn: async () => {
      const res = await allocationBatchApi.list(50);
      return res.success ? (res.data ?? []) : [];
    },
  });
  const batchAttention = useMemo(() => {
    const rows = Array.isArray(allocationBatches) ? allocationBatches : [];
    return rows.filter((b) => b.mismatchCount > 0 && b.status !== 'verified').length;
  }, [allocationBatches]);
  const [dialogError, setDialogError] = useState<string | null>(null);

  // T71：空壳订单/金额不一致的体检结果，用来在页头给出提示条
  const { data: integrity } = useQuery<IntegrityOverview | null>({
    queryKey: [...QUERY_KEYS.SCM.PURCHASE_ORDERS, 'integrity-overview'],
    queryFn: async () => {
      const res = await purchaseOrderIntegrity.overview();
      return res.success && res.data ? res.data : null;
    },
    staleTime: 60 * 1000,
  });

  // 列表"明细行数"列点击 → 打开同一明细弹窗（与行操作「明细」同一入口）
  useEffect(() => {
    registerPurchaseOrderItemsHandler((row) => setItemsDialog(row as unknown as PurchaseOrder));
    return () => registerPurchaseOrderItemsHandler(null);
  }, []);

  const closeInbound = useCallback(() => {
    setInboundDialog(null);
    setDialogError(null);
    setBusy(false);
  }, []);

  const confirmInbound = useCallback(async () => {
    if (!inboundDialog) return;
    const id = String(inboundDialog.order.id);
    setBusy(true);
    setDialogError(null);
    try {
      const res = await scmApi.purchaseOrders.toInbound(id);
      if (res && res.success === false) {
        throw new Error(res.message || i18n.t('scm.purchase_order.k101'));
      }
      const number =
        (res.data as { inbound_order_number?: string } | undefined)?.inbound_order_number ?? '';
      addNotification({
        type: 'success',
        title: i18n.t('scm.purchase_order.k99'),
        message: number
          ? i18n.t('scm.purchase_order.k102', { number })
          : i18n.t('scm.purchase_order.k100'),
      });
      void queryClient.invalidateQueries();
      closeInbound();
    } catch (e) {
      setDialogError(e instanceof Error ? e.message : String(e ?? ''));
      setBusy(false);
    }
  }, [inboundDialog, addNotification, queryClient, closeInbound]);

  const customRowActions: RowAction[] = useMemo(
    () => [
      {
        key: 'items',
        label: i18n.t('scm.purchase_order.k56'),
        icon: <List size={16} />,
        color: 'primary',
        show: () => true,
        onClick: (row) => {
          setItemsDialog(row as unknown as PurchaseOrder);
        },
      },
      {
        key: 'change',
        label: t('scm.purchase_order.k106'),
        icon: <Pencil size={16} />,
        color: 'primary',
        // 与后端守卫一致：只有已审批/已确认的订单可变更（已收货会在弹窗里说明原因）
        show: (row) => {
          const r = row as { status?: string };
          return r.status === 'approved' || r.status === 'confirmed';
        },
        onClick: (row) => setChangeTarget(row as unknown as PurchaseOrder),
      },
      {
        key: 'terminate',
        label: t('scm.purchase_order.k107'),
        icon: <Ban size={16} />,
        color: 'warning',
        show: (row) => {
          const r = row as { status?: string };
          return r.status === 'approved' || r.status === 'confirmed';
        },
        onClick: (row) => setTerminateTarget(row as unknown as PurchaseOrder),
      },
      {
        key: 'toInbound',
        label: i18n.t('scm.purchase_order.k98'),
        icon: <PackageCheck size={16} />,
        color: 'success',
        // 与后端守卫一致：只有 approved 且还没生成入库单的订单能转
        show: (row) => {
          const r = row as { status?: string; inbound_order_id?: string | null };
          return r.status === 'approved' && !r.inbound_order_id;
        },
        onClick: (row) => {
          setInboundDialog({ order: row as unknown as PurchaseOrder });
        },
      },
    ],
    []
  );

  return (
    <>
      <CrudPage
        key={initialSearch ?? 'all'}
        initialSearch={initialSearch}
        schema={purchaseOrderSchema}
        apiAdapter={apiAdapter}
        customRowActions={customRowActions}
        headerContent={
          <>
            {integrity && integrity.summary.shellOrders + integrity.summary.mismatchOrders > 0 ? (
              <Alert
                severity='warning'
                icon={<ShieldAlert size={20} />}
                onClick={() => setIntegrityOpen(true)}
                sx={{ mb: 2, cursor: 'pointer', alignItems: 'center' }}
              >
                {t('scm.purchase_order.k108', {
                  shell: integrity.summary.shellOrders,
                  mismatch: integrity.summary.mismatchOrders,
                })}
              </Alert>
            ) : null}
            <InboundStatsCards onOpenReceipt={() => setReceiptOpen(true)} />
            {batchAttention > 0 ? (
              <Alert
                severity='error'
                icon={<ShieldAlert size={20} />}
                onClick={() => setBatchOpen(true)}
                sx={{ mb: 2, cursor: 'pointer', alignItems: 'center' }}
              >
                {i18n.t('scm.allocation_batch.k31', { count: batchAttention })}
              </Alert>
            ) : null}
            <Stack
              direction='row'
              spacing={1}
              sx={{ justifyContent: 'flex-end', mb: 1 }}
            >
              <Button
                size='small'
                variant='outlined'
                onClick={() => setDraftReadyOpen(true)}
              >
                {i18n.t('scm.draft_readiness.k0')}
              </Button>
              <Button
                size='small'
                variant='outlined'
                startIcon={<ShieldCheck size={16} />}
                onClick={() => setApprovalOpen(true)}
              >
                {i18n.t('scm.order_approval.k0')}
              </Button>
              <Button
                size='small'
                variant='outlined'
                startIcon={<PackageOpen size={16} />}
                onClick={() => setTransferOpen(true)}
              >
                {i18n.t('scm.inbound_transfer.k0')}
              </Button>
              <Button
                size='small'
                variant='outlined'
                startIcon={<ClipboardCheck size={16} />}
                onClick={() => setReceiptBoardOpen(true)}
              >
                {i18n.t('scm.receipt_board.k0')}
              </Button>
              <Button
                size='small'
                variant='outlined'
                startIcon={<Scale size={16} />}
                onClick={() => setPriceOpen(true)}
              >
                {i18n.t('scm.po_price.k0')}
              </Button>
              <Button
                size='small'
                variant='outlined'
                startIcon={<ShieldAlert size={16} />}
                onClick={() => setContractPriceOpen(true)}
              >
                {i18n.t('scm.contract_price_check.k0')}
              </Button>
              <Button
                size='small'
                variant='outlined'
                startIcon={<Scale size={16} />}
                onClick={() => setMaterialSpreadOpen(true)}
              >
                {i18n.t('scm.material_spread.k0')}
              </Button>
              <Button
                size='small'
                variant='outlined'
                startIcon={<TrendingUp size={16} />}
                onClick={() => setPriceTrendOpen(true)}
              >
                {i18n.t('scm.material_trend.k22')}
              </Button>
              <Button
                size='small'
                variant='outlined'
                startIcon={<HeartPulse size={16} />}
                onClick={() => setHealthCheckOpen(true)}
              >
                {i18n.t('scm.po_health.k0')}
              </Button>
              <Button
                size='small'
                variant='outlined'
                startIcon={<Wrench size={16} />}
                onClick={() => setHealthActionOpen(true)}
              >
                {i18n.t('scm.po_health_action.k37')}
              </Button>
              <Button
                size='small'
                variant='outlined'
                startIcon={<Bell size={16} />}
                onClick={() => setHealthReminderOpen(true)}
              >
                {i18n.t('scm.po_health_reminder.k39')}
              </Button>
              <Button
                size='small'
                variant='outlined'
                startIcon={<ShieldCheck size={16} />}
                onClick={() => setHealthAuditOpen(true)}
              >
                {i18n.t('scm.po_health_audit.k25')}
              </Button>
              <Button
                size='small'
                variant='outlined'
                onClick={() => setBatchOpen(true)}
              >
                {i18n.t('scm.allocation_batch.k0')}
              </Button>
              <Button
                size='small'
                variant='outlined'
                startIcon={<PackageCheck size={16} />}
                onClick={() => setFulfillmentOpen(true)}
              >
                {i18n.t('scm.order_fulfillment.k39')}
              </Button>
              <Button
                size='small'
                variant='outlined'
                startIcon={<Clock size={16} />}
                onClick={() => setDelayOpen(true)}
              >
                {i18n.t('scm.order_delay.k55')}
              </Button>
              <Button
                size='small'
                variant='outlined'
                startIcon={<Gauge size={16} />}
                onClick={() => setChangeQuotaOpen(true)}
              >
                {i18n.t('scm.change_quota.k1')}
              </Button>
              <Button
                size='small'
                variant='outlined'
                startIcon={<History size={16} />}
                onClick={() => setChangeLedgerOpen(true)}
              >
                {i18n.t('scm.change_ledger.k22')}
              </Button>
              <Button
                size='small'
                variant='outlined'
                color='error'
                startIcon={<Ban size={16} />}
                onClick={() => setTerminationLedgerOpen(true)}
              >
                {i18n.t('scm.termination_ledger.k23')}
              </Button>
              <Button
                size='small'
                variant='outlined'
                color='warning'
                startIcon={<Link size={16} />}
                onClick={() => setLinkAuditOpen(true)}
              >
                {i18n.t('scm.contract_link.k22')}
              </Button>
              <Button
                size='small'
                variant='outlined'
                startIcon={<ShieldAlert size={16} />}
                onClick={() => setSupplierCoverageOpen(true)}
              >
                {i18n.t('scm.supplier_coverage.k26')}
              </Button>
              <Button
                size='small'
                variant='outlined'
                color='info'
                startIcon={<ClipboardCheck size={16} />}
                onClick={() => setSourceOpen(true)}
              >
                {i18n.t('scm.requisition_source.k22')}
              </Button>
            </Stack>
          </>
        }
        breadcrumbs={[{ label: 'SCM' }, { label: t('scm.purchase_order.k7') }]}
      />

      <DraftReadinessDialog
        open={draftReadyOpen}
        onClose={() => setDraftReadyOpen(false)}
      />

      <OrderApprovalDialog
        open={approvalOpen}
        onClose={() => setApprovalOpen(false)}
        onChanged={() => {
          void queryClient.invalidateQueries({ queryKey: QUERY_KEYS.SCM.PURCHASE_ORDERS });
        }}
      />

      <InboundTransferDialog
        open={transferOpen}
        onClose={() => setTransferOpen(false)}
        onChanged={() => {
          void queryClient.invalidateQueries({ queryKey: QUERY_KEYS.SCM.PURCHASE_ORDERS });
        }}
      />

      <ReceiptBoardDialog
        open={receiptBoardOpen}
        onClose={() => setReceiptBoardOpen(false)}
        onChanged={() => {
          void queryClient.invalidateQueries();
        }}
      />

      <PoPriceBoardDialog
        open={priceOpen}
        onClose={() => setPriceOpen(false)}
        onChanged={() => {
          void queryClient.invalidateQueries({ queryKey: QUERY_KEYS.SCM.PURCHASE_ORDERS });
        }}
      />

      <PurchaseOrderItemsDialog
        open={Boolean(itemsDialog)}
        orderId={String(itemsDialog?.id ?? '')}
        orderNo={String(itemsDialog?.order_number ?? '')}
        orderStatus={itemsDialog?.status}
        onClose={() => setItemsDialog(null)}
        onChanged={() => {
          void queryClient.invalidateQueries();
        }}
      />

      <ChangeQuotaBoardDialog
        open={changeQuotaOpen}
        onClose={() => setChangeQuotaOpen(false)}
      />

      <PoChangeLedgerDialog
        open={changeLedgerOpen}
        onClose={() => setChangeLedgerOpen(false)}
      />

      <PoTerminationLedgerDialog
        open={terminationLedgerOpen}
        onClose={() => setTerminationLedgerOpen(false)}
      />

      <ContractLinkAuditDialog
        open={linkAuditOpen}
        onClose={() => setLinkAuditOpen(false)}
      />

      <SupplierCoverageDialog
        open={supplierCoverageOpen}
        onClose={() => setSupplierCoverageOpen(false)}
      />

      <RequisitionSourceDialog
        open={sourceOpen}
        onClose={() => setSourceOpen(false)}
      />

      <ContractPriceCheckDialog
        open={contractPriceOpen}
        onClose={() => setContractPriceOpen(false)}
      />

      <MaterialPriceSpreadDialog
        open={materialSpreadOpen}
        onClose={() => setMaterialSpreadOpen(false)}
      />

      <MaterialPriceTrendDialog
        open={priceTrendOpen}
        onClose={() => setPriceTrendOpen(false)}
      />

      <PoHealthActionDialog
        open={healthActionOpen}
        onClose={() => setHealthActionOpen(false)}
      />

      <PoHealthReminderDialog
        open={healthReminderOpen}
        onClose={() => setHealthReminderOpen(false)}
      />

      <PoHealthClosureAuditDialog
        open={healthAuditOpen}
        onClose={() => setHealthAuditOpen(false)}
      />

      <PoHealthCheckDialog
        open={healthCheckOpen}
        onClose={() => setHealthCheckOpen(false)}
      />

      <PurchaseOrderChangeDialog
        open={Boolean(changeTarget)}
        orderId={String(changeTarget?.id ?? '')}
        orderNo={String(changeTarget?.order_number ?? '')}
        onClose={() => setChangeTarget(null)}
        onChanged={() => {
          setChangeTarget(null);
          void queryClient.invalidateQueries();
        }}
      />

      {delayOpen ? (
        <OrderDelayDialog
          open
          onClose={() => setDelayOpen(false)}
          onChanged={() => {
            void queryClient.invalidateQueries();
          }}
        />
      ) : null}

      {fulfillmentOpen ? (
        <OrderFulfillmentDialog
          open={fulfillmentOpen}
          onClose={() => setFulfillmentOpen(false)}
          onChanged={() => {
            void queryClient.invalidateQueries();
          }}
        />
      ) : null}

      {batchOpen ? (
        <AllocationBatchDialog
          open
          onClose={() => setBatchOpen(false)}
        />
      ) : null}

      <PurchaseOrderIntegrityDialog
        open={integrityOpen}
        onClose={() => setIntegrityOpen(false)}
        onFixLines={(item) => {
          setIntegrityOpen(false);
          setItemsDialog({
            id: item.id,
            order_number: item.poNo,
            status: item.status,
          } as unknown as PurchaseOrder);
        }}
        onChanged={() => {
          void queryClient.invalidateQueries();
        }}
      />

      <PurchaseOrderTerminateDialog
        open={Boolean(terminateTarget)}
        orderId={String(terminateTarget?.id ?? '')}
        orderNo={String(terminateTarget?.order_number ?? '')}
        onClose={() => setTerminateTarget(null)}
        onChanged={() => {
          setTerminateTarget(null);
          void queryClient.invalidateQueries();
        }}
      />

      <InboundReceiptDialog
        open={receiptOpen}
        onClose={() => setReceiptOpen(false)}
        onChanged={() => {
          void queryClient.invalidateQueries({ queryKey: QUERY_KEYS.SCM.PURCHASE_ORDERS });
        }}
      />

      <Dialog
        open={Boolean(inboundDialog)}
        onClose={busy ? undefined : closeInbound}
        maxWidth='sm'
        fullWidth
      >
        <DialogTitle>
          {i18n.t('scm.purchase_order.k98')}
          {inboundDialog?.order?.order_number ? ` · ${inboundDialog.order.order_number}` : ''}
        </DialogTitle>
        <DialogContent dividers>
          <Stack spacing={2}>
            {dialogError ? <Alert severity='error'>{dialogError}</Alert> : null}
            <Alert severity='info'>{i18n.t('scm.purchase_order.k103')}</Alert>
            {busy ? (
              <Box sx={{ display: 'flex', justifyContent: 'center' }}>
                <CircularProgress size={22} />
              </Box>
            ) : null}
          </Stack>
        </DialogContent>
        <DialogActions>
          <Button
            onClick={closeInbound}
            disabled={busy}
          >
            {i18n.t('scm.purchase_order.k104')}
          </Button>
          <Button
            variant='contained'
            color='success'
            onClick={() => void confirmInbound()}
            disabled={busy}
          >
            {i18n.t('scm.purchase_order.k105')}
          </Button>
        </DialogActions>
      </Dialog>
    </>
  );
}
