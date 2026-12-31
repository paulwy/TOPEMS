import { useEffect, useMemo, useState } from 'react';
import { useParams } from 'react-router-dom';
import { Box, Chip, LinearProgress, Typography } from '@mui/material';
import { outboundOrderApi } from '@/api/wms/outbound';
import { wmsApprovalApi } from '@/api/wms';
import type { OutboundOrder } from '@/api/wms/types';
import { WmsStatusBadge, WmsFSMActionButtons } from '@/components/wms';
import { DetailPageTemplate } from '@/components/templates';
import { useAuth } from '@/hooks/useAuth';
import i18n from '@/i18n';

const OUTBOUND_STAGES = ['created', 'confirmed', 'picking', 'packing', 'shipping', 'completed'];

function getStageLabels(): Record<string, string> {
  return {
    created: i18n.t('pages.wms_outbound_detail_page.k0'),
    confirmed: i18n.t('pages.wms_outbound_detail_page.k1'),
    picking: i18n.t('pages.wms_outbound_detail_page.k2'),
    packing: i18n.t('pages.wms_outbound_detail_page.k3'),
    shipping: i18n.t('pages.wms_outbound_detail_page.k4'),
    completed: i18n.t('pages.wms_outbound_detail_page.k5'),
  };
}

function StageProgress({ stageIndex }: { stageIndex: number }) {
  const labels = getStageLabels();
  const total = OUTBOUND_STAGES.length;

  return (
    <Box>
      <Box sx={{ display: 'flex', alignItems: 'center', mb: 2 }}>
        {OUTBOUND_STAGES.map((s, i) => {
          const completed = i <= stageIndex;
          const isLast = i === total - 1;
          return (
            <Box
              key={s}
              sx={{
                display: 'flex',
                alignItems: 'center',
                flex: isLast ? '0 0 auto' : 1,
              }}
            >
              <Chip
                size='small'
                label={i + 1}
                color={completed ? 'primary' : 'default'}
                sx={{
                  width: 28,
                  height: 28,
                  borderRadius: '50%',
                  '& .MuiChip-label': { p: 0, fontWeight: 600 },
                }}
              />
              <Typography
                variant='caption'
                sx={{
                  ml: 1,
                  mr: isLast ? 0 : 1,
                  color: completed ? 'text.primary' : 'text.secondary',
                  whiteSpace: 'nowrap',
                }}
              >
                {labels[s]}
              </Typography>
              {!isLast && (
                <Box
                  sx={{
                    flex: 1,
                    height: 2,
                    bgcolor: i < stageIndex ? 'primary.main' : 'divider',
                    mx: 1,
                  }}
                />
              )}
            </Box>
          );
        })}
      </Box>
      <LinearProgress
        variant='determinate'
        value={(stageIndex / (total - 1)) * 100}
        sx={{ height: 8, borderRadius: 'var(--radius-sm, 4px)' }}
      />
    </Box>
  );
}

export default function WmsOutboundDetailPage() {
  const { id } = useParams<{ id: string }>();
  const { user, hasPermission } = useAuth();
  const operator = user?.username ?? 'unknown';
  const [order, setOrder] = useState<OutboundOrder | null>(null);
  const [approvalState, setApprovalState] = useState<'none' | 'pending'>('none');
  const [approvalSubmittedBy, setApprovalSubmittedBy] = useState<string | null>(null);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const [actionLoading, setActionLoading] = useState(false);

  const loadOrder = (orderId: string) => {
    setLoading(true);
    setError(null);
    // 审批状态不在单据字段里（packing + in_progress 既可能是「待提交」也可能是「审批中」），
    // 由后端按审批事件派生；拿不到时按「未提交」处理，不阻塞详情页
    Promise.all([
      outboundOrderApi.get(orderId),
      outboundOrderApi.getApproval(orderId).catch(() => null),
    ])
      .then(([res, approval]) => {
        setOrder(res.data ?? null);
        setApprovalState(approval?.data?.approval_state ?? 'none');
        setApprovalSubmittedBy(approval?.data?.submitted_by ?? null);
        setLoading(false);
      })
      .catch((err) => {
        setError(err?.message ?? 'Failed to load outbound order');
        setLoading(false);
      });
  };

  useEffect(() => {
    if (!id) {
      setLoading(false);
      return;
    }
    loadOrder(id);
  }, [id]);

  const handleAction = async (action: string, _from: string, _to: string) => {
    if (!id) return;
    setActionLoading(true);
    try {
      switch (action) {
        case 'confirm':
          await outboundOrderApi.confirm(id);
          break;
        case 'start_pick':
          await outboundOrderApi.pick(id);
          break;
        case 'start_pack':
          // 打包必须走 /pack：通用更新明确拒绝改状态，之前传 status 必 400
          await outboundOrderApi.pack(id);
          break;
        case 'start_approval':
          await wmsApprovalApi.outbound.start(id, { operator });
          break;
        case 'approve':
          await wmsApprovalApi.outbound.approve(id, { operator });
          break;
        case 'reject_pack':
          // packing → picking 是审批驳回回流，只能经审批接口
          await wmsApprovalApi.outbound.reject(id, { operator });
          break;
        case 'start_ship': {
          // 发货必须带明细：空数组会被后端拒绝，也会让单据「发货成功但库存不动」。
          // 默认按剩余未发量（应收 - 已发）整批发货。
          const itemsRes = await outboundOrderApi.listItems(id);
          const shipItems = (itemsRes.data?.items ?? [])
            .map((item) => ({
              item_id: item.id,
              shipped_quantity:
                Number(item.requested_quantity) - Number(item.shipped_quantity ?? 0),
            }))
            .filter((item) => item.shipped_quantity > 0);
          if (shipItems.length === 0) {
            throw new Error(i18n.t('pages.wms_outbound_detail_page.ship_nothing_pending'));
          }
          await outboundOrderApi.ship(id, shipItems);
          break;
        }
        case 'complete':
          await outboundOrderApi.complete(id);
          break;
        case 'cancel':
          // 取消走专用接口，通用更新不带状态
          await outboundOrderApi.cancel(id);
          break;
        default:
          console.warn(`Unknown action: ${action}`);
      }
      loadOrder(id);
    } catch (err) {
      console.error('Action failed:', err);
      setError(err instanceof Error ? err.message : 'Action failed');
    } finally {
      setActionLoading(false);
    }
  };

  const stageIndex = useMemo(() => {
    const i = OUTBOUND_STAGES.indexOf(order?.status ?? '');
    return i < 0 ? 0 : i;
  }, [order]);

  // 审批权在后端是 WmsPermission::OutboundApprove → wms:admin（没有更细的审批码），
  // 前端按同一口径判断，避免无审批权的人看到按钮、点了才 403
  const canApprove = hasPermission('wms:admin');

  const hiddenActions = useMemo(() => {
    const hidden: string[] = [];
    if (approvalState === 'pending') {
      // 已在审批中：不能再提交一次（后端 409），保留「审批通过 / 驳回」给审批人
      hidden.push('start_approval');
    } else {
      // 未提交审批：没有可审批的单据，通过/驳回都不该出现
      hidden.push('approve', 'reject_pack');
    }
    if (!canApprove) {
      hidden.push('approve', 'reject_pack');
    }
    return hidden;
  }, [approvalState, canApprove]);

  if (loading) {
    return (
      <Box sx={{ p: 3 }}>
        <Typography>{i18n.t('common.loading')}</Typography>
      </Box>
    );
  }

  if (error || !order) {
    return (
      <Box sx={{ p: 3 }}>
        <Typography color='error'>
          {error ?? i18n.t('pages.wms_outbound_detail_page.k0')}
        </Typography>
      </Box>
    );
  }

  return (
    <DetailPageTemplate
      emptyState={{ show: !loading && !order }}
      title={i18n.t('wms:wms_outbound_detail_page.v0_3', { v0: order.order_number })}
      subtitle={i18n.t('wms:wms_outbound_detail_page.v0_2', { v0: order.customer_name ?? '-' })}
      detailItemName={order.order_number}
      headerContent={
        <Box sx={{ display: 'flex', alignItems: 'center', gap: 2 }}>
          <WmsStatusBadge
            fsm='outbound'
            status={order.status}
          />
          {approvalState === 'pending' && (
            <Chip
              size='small'
              color='warning'
              variant='outlined'
              label={i18n.t('pages.wms_outbound_detail_page.approval_pending')}
              title={
                approvalSubmittedBy
                  ? i18n.t('pages.wms_outbound_detail_page.approval_pending_tooltip', {
                      v0: approvalSubmittedBy,
                    })
                  : undefined
              }
            />
          )}
          <WmsFSMActionButtons
            fsm='outbound'
            currentStatus={order.status}
            onAction={handleAction}
            disabled={actionLoading}
            hiddenActions={hiddenActions}
          />
        </Box>
      }
      infoCard={{
        title: order.order_number,
        subtitle: i18n.t('wms:wms_outbound_detail_page.v0_2', { v0: order.customer_name ?? '-' }),
        tags: [order.warehouse_name ?? '-', order.carrier ?? '-'],
        stats: [
          {
            label: i18n.t('pages.wms_outbound_detail_page.k7'),
            value: order.warehouse_name ?? '-',
          },
          {
            label: i18n.t('wms:wms_outbound_detail_page.k1'),
            value: `${order.carrier ?? '-'} / ${order.tracking_number ?? '-'}`,
          },
          {
            label: i18n.t('wms:wms_outbound_detail_page.k0'),
            value: `${order.picked_quantity ?? 0} / ${order.shipped_quantity ?? 0}`,
          },
          {
            label: i18n.t('pages.wms_outbound_detail_page.k8'),
            value: `¥${(order.total_amount ?? 0).toLocaleString()}`,
          },
        ],
      }}
      sections={[
        {
          id: 'progress',
          title: i18n.t('pages.wms_outbound_detail_page.k6'),
          content: <StageProgress stageIndex={stageIndex} />,
        },
      ]}
    />
  );
}
