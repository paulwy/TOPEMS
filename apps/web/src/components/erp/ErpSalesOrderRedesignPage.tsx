import { designTokens } from '@topems/tokens';
import React, { useState, useEffect, useMemo, useCallback } from 'react';
import styles from './ErpSalesOrderRedesignPage.module.css';
import { useQuery, useMutation, useQueryClient } from '@tanstack/react-query';
import {
  Plus,
  Search,
  RefreshCw,
  Eye,
  Edit2,
  Trash2,
  FileText,
  DollarSign,
  Truck,
  Clock,
  CheckCircle2,
  XCircle,
} from 'lucide-react';

import {
  Badge,
  Button,
  Card,
  Drawer,
  Input,
  ListPageTemplate,
  Modal,
  Pagination,
  Select,
  StatTile,
  Tabs,
  ToastContainer,
} from '@/components/ui';
import type { DataTableColumn, Toast } from '@/components/ui';
import { useTranslation } from 'react-i18next';
import { salesOrderApi } from '@/api/erp/core/salesOrder';
import { customerApi } from '@/api/erp/core/customer';
import type {
  SalesOrder,
  SalesOrderStatus,
  CreateSalesOrderRequest,
  UpdateSalesOrderRequest,
} from '@/api/erp/core/types';

import '@/theme/redesign-tokens.css';
import '@/theme/redesign-global.css';

const QUERY_KEY = ['erp', 'sales-orders'];

// 详情/卡片重复样式（等价抽取，值不变）
const detailLabel: React.CSSProperties = {
  fontSize: 'var(--type-xs)',
  color: 'var(--text-secondary)',
};
const detailValue: React.CSSProperties = {
  fontSize: 'var(--type-sm)',
  fontWeight: 'var(--font-weight-medium)',
};
const colGap4: React.CSSProperties = {
  display: 'flex',
  flexDirection: 'column',
  gap: 'var(--space-4)',
};
const sectionTitle: React.CSSProperties = {
  display: 'block',
  marginBottom: 4,
  fontSize: designTokens.typography.fontSize.scale['0.8125rem'],
  fontWeight: 500,
};

/** tab 值直接就是后端 status 值域（all 表示不过滤） */
type SalesOrderTab = 'all' | 'pending' | 'approved' | 'shipped' | 'completed';

type OrderAction = 'approve' | 'ship' | 'complete' | 'cancel';

/** App 契约里 success:false 也会返回 HTTP 200，必须显式判失败，否则「点了就成功」 */
const ensureSuccess = (res: { success: boolean; message?: string }): void => {
  if (!res.success) {
    throw new Error(res.message || 'request failed');
  }
};

interface OrderFormState {
  order_no: string;
  customer_id: string;
  order_date: string;
  delivery_date: string;
  total_amount: string;
  remark: string;
}

const toDateInput = (value?: string) => (value ? String(value).slice(0, 10) : '');

const todayInput = () => new Date().toISOString().slice(0, 10);

const emptyForm = (): OrderFormState => ({
  order_no: '',
  customer_id: '',
  order_date: todayInput(),
  delivery_date: '',
  total_amount: '',
  remark: '',
});

const ErpSalesOrderRedesignPage: React.FC = () => {
  const { t } = useTranslation();
  const queryClient = useQueryClient();

  // 金额格式化（含"万"单位，需 t() 取数，故置于组件内）
  const formatAmount = useCallback(
    (value: number) => {
      if (!Number.isFinite(value)) return '¥0';
      if (value >= 10000) {
        return t('erp.erp_sales_order_redesign.format.amount_wan', {
          v0: (value / 10000).toFixed(1),
        });
      }
      return `¥${value.toLocaleString('zh-CN')}`;
    },
    [t]
  );

  const statusConfig = useMemo(
    () =>
      ({
        draft: {
          label: t('erp.erp_sales_order_redesign.status.draft'),
          variant: 'default' as const,
        },
        pending: {
          label: t('erp.erp_sales_order_redesign.status.pending'),
          variant: 'info' as const,
        },
        approved: {
          label: t('erp.erp_sales_order_redesign.status.approved'),
          variant: 'info' as const,
        },
        shipped: {
          label: t('erp.erp_sales_order_redesign.status.shipped'),
          variant: 'warning' as const,
        },
        completed: {
          label: t('erp.erp_sales_order_redesign.status.completed'),
          variant: 'success' as const,
        },
        cancelled: {
          label: t('erp.erp_sales_order_redesign.status.cancelled'),
          variant: 'error' as const,
        },
      }) as Record<
        SalesOrderStatus,
        { label: string; variant: 'default' | 'info' | 'warning' | 'success' | 'error' }
      >,
    [t]
  );

  const [activeTab, setActiveTab] = useState<SalesOrderTab>('all');
  const [searchQuery, setSearchQuery] = useState('');
  const [debouncedSearch, setDebouncedSearch] = useState('');
  const [currentPage, setCurrentPage] = useState(1);
  const [pageSize, setPageSize] = useState(10);

  const [detailDrawerOpen, setDetailDrawerOpen] = useState(false);
  const [selectedOrder, setSelectedOrder] = useState<SalesOrder | null>(null);
  const [formModalOpen, setFormModalOpen] = useState(false);
  const [editingOrder, setEditingOrder] = useState<SalesOrder | null>(null);
  const [formState, setFormState] = useState<OrderFormState>(emptyForm);
  const [deleteTarget, setDeleteTarget] = useState<SalesOrder | null>(null);
  const [toasts, setToasts] = useState<Toast[]>([]);

  useEffect(() => {
    const timer = setTimeout(() => setDebouncedSearch(searchQuery.trim()), 300);
    return () => clearTimeout(timer);
  }, [searchQuery]);

  const pushToast = useCallback((type: Toast['variant'], message: string) => {
    const id = Date.now().toString();
    setToasts((prev) => [...prev, { id, variant: type, message }]);
    setTimeout(() => setToasts((prev) => prev.filter((x) => x.id !== id)), 3000);
  }, []);

  const { data, isLoading, error, refetch } = useQuery({
    queryKey: [...QUERY_KEY, currentPage, pageSize, debouncedSearch, activeTab],
    queryFn: async () => {
      const res = await salesOrderApi.list({
        page: currentPage,
        pageSize,
        search: debouncedSearch || undefined,
        status: activeTab !== 'all' ? activeTab : undefined,
      });
      return { orders: res.data.orders, total: res.data.total };
    },
  });

  const orders = data?.orders ?? [];
  const totalItems = data?.total ?? 0;
  const totalPages = Math.max(1, Math.ceil(totalItems / pageSize));

  // 服务端统计：角标与汇总金额不再用当前页求和
  const { data: statsData } = useQuery({
    queryKey: [...QUERY_KEY, 'stats'],
    queryFn: async () => {
      const res = await salesOrderApi.stats();
      return res.success ? res.data : null;
    },
  });

  const countByStatus = useCallback(
    (status: SalesOrderStatus) =>
      statsData?.by_status?.find((item) => item.status === status)?.count ?? 0,
    [statsData]
  );

  // 客户下拉：真实 /erp/customers（PaginatedResponse.items 已在 api 层归一）
  const { data: customerOptions } = useQuery({
    queryKey: ['erp', 'customers', 'sales-order-options'],
    queryFn: async () => {
      const res = await customerApi.list({ page: 1, pageSize: 200 });
      return (res.data?.customers ?? []).map((c) => ({
        value: c.id,
        label: [c.customer_code, c.customer_name].filter(Boolean).join(' - ') || c.customer_name,
      }));
    },
    staleTime: 5 * 60 * 1000,
  });

  useEffect(() => {
    setCurrentPage(1);
  }, [activeTab, debouncedSearch]);

  const invalidateAll = useCallback(() => {
    queryClient.invalidateQueries({ queryKey: QUERY_KEY });
  }, [queryClient]);

  const createMutation = useMutation({
    mutationFn: async (form: OrderFormState) => {
      const payload: CreateSalesOrderRequest = {
        order_no: form.order_no.trim(),
        customer_id: form.customer_id,
        order_date: form.order_date || undefined,
        delivery_date: form.delivery_date || undefined,
        total_amount: form.total_amount ? Number(form.total_amount) : undefined,
        remark: form.remark.trim() || undefined,
      };
      const res = await salesOrderApi.create(payload);
      ensureSuccess(res);
      return res.data;
    },
    onSuccess: () => {
      invalidateAll();
      setFormModalOpen(false);
      pushToast('success', t('erp.erp_sales_order_redesign.toast.create_success'));
    },
    onError: (e: Error) => {
      pushToast('error', e.message || t('erp.erp_sales_order_redesign.toast.create_failed'));
    },
  });

  const updateMutation = useMutation({
    mutationFn: async ({ id, form }: { id: string; form: OrderFormState }) => {
      // 状态变更只走 /approve /ship /complete /cancel，此处不提交 status
      const payload: UpdateSalesOrderRequest = {
        customer_id: form.customer_id || undefined,
        delivery_date: form.delivery_date || undefined,
        total_amount: form.total_amount ? Number(form.total_amount) : undefined,
        remark: form.remark.trim() || undefined,
      };
      const res = await salesOrderApi.update(id, payload);
      ensureSuccess(res);
      return res.data;
    },
    onSuccess: () => {
      invalidateAll();
      setFormModalOpen(false);
      setEditingOrder(null);
      pushToast('success', t('erp.erp_sales_order_redesign.toast.update_success'));
    },
    onError: (e: Error) => {
      pushToast('error', e.message || t('erp.erp_sales_order_redesign.toast.update_failed'));
    },
  });

  const deleteMutation = useMutation({
    mutationFn: async (id: string) => {
      const res = await salesOrderApi.delete(id);
      ensureSuccess(res);
      return id;
    },
    onSuccess: () => {
      invalidateAll();
      setDeleteTarget(null);
      pushToast('success', t('erp.erp_sales_order_redesign.toast.delete_success'));
    },
    onError: (e: Error) => {
      pushToast('error', e.message || t('erp.erp_sales_order_redesign.toast.delete_failed'));
    },
  });

  const statusMutation = useMutation({
    mutationFn: async ({ id, action }: { id: string; action: OrderAction }) => {
      const res = await {
        approve: () => salesOrderApi.approve(id),
        ship: () => salesOrderApi.ship(id),
        complete: () => salesOrderApi.complete(id),
        cancel: () => salesOrderApi.cancel(id),
      }[action]();
      ensureSuccess(res);
      return res.data;
    },
    onSuccess: () => {
      invalidateAll();
      setDetailDrawerOpen(false);
      setSelectedOrder(null);
      pushToast('success', t('erp.erp_sales_order_redesign.toast.action_success'));
    },
    onError: (e: Error) => {
      pushToast('error', e.message || t('erp.erp_sales_order_redesign.toast.action_failed'));
    },
  });

  const openCreateModal = useCallback(() => {
    setEditingOrder(null);
    setFormState(emptyForm());
    setFormModalOpen(true);
  }, []);

  const openEditModal = useCallback((order: SalesOrder) => {
    setEditingOrder(order);
    setFormState({
      order_no: order.order_no,
      customer_id: order.customer_id,
      order_date: toDateInput(order.order_date),
      delivery_date: toDateInput(order.delivery_date),
      total_amount: order.total_amount != null ? String(order.total_amount) : '',
      remark: order.remark ?? '',
    });
    setFormModalOpen(true);
  }, []);

  const submitForm = useCallback(() => {
    if (!formState.customer_id) {
      pushToast('error', t('erp.erp_sales_order_redesign.toast.validation_customer'));
      return;
    }
    if (!editingOrder && !formState.order_no.trim()) {
      pushToast('error', t('erp.erp_sales_order_redesign.toast.validation_order_no'));
      return;
    }
    if (editingOrder) {
      updateMutation.mutate({ id: editingOrder.id, form: formState });
    } else {
      createMutation.mutate(formState);
    }
  }, [createMutation, editingOrder, formState, pushToast, t, updateMutation]);

  /** 当前状态允许的动作：与后端 SalesOrderStatus::allowed_from 口径一致 */
  const availableActions = useCallback((status: SalesOrderStatus): OrderAction[] => {
    switch (status) {
      case 'draft':
      case 'pending':
        return ['approve', 'cancel'];
      case 'approved':
        return ['ship', 'cancel'];
      case 'shipped':
        return ['complete'];
      default:
        return [];
    }
  }, []);

  const actionLabel = useCallback(
    (action: OrderAction) => {
      switch (action) {
        case 'approve':
          return t('erp.erp_sales_order_redesign.action.approve');
        case 'ship':
          return t('erp.erp_sales_order_redesign.action.ship');
        case 'complete':
          return t('erp.erp_sales_order_redesign.action.complete');
        default:
          return t('erp.erp_sales_order_redesign.action.cancel');
      }
    },
    [t]
  );

  const tabsConfig = useMemo(
    () => [
      { id: 'all', label: t('erp.erp_sales_order_redesign.tab.all') },
      {
        id: 'pending',
        label: t('erp.erp_sales_order_redesign.tab.pending'),
        badge: countByStatus('pending'),
      },
      {
        id: 'approved',
        label: t('erp.erp_sales_order_redesign.tab.approved'),
        badge: countByStatus('approved'),
      },
      {
        id: 'shipped',
        label: t('erp.erp_sales_order_redesign.tab.shipped'),
        badge: countByStatus('shipped'),
      },
      {
        id: 'completed',
        label: t('erp.erp_sales_order_redesign.tab.completed'),
        badge: countByStatus('completed'),
      },
    ],
    [countByStatus, t]
  );

  const columns: DataTableColumn<SalesOrder>[] = useMemo(
    () => [
      {
        key: 'order_no',
        header: t('erp.erp_sales_order_redesign.column.order_no'),
        sortable: true,
        render: (row) => <span className={styles.il1}>{row.order_no}</span>,
      },
      {
        key: 'customer_name',
        header: t('erp.erp_sales_order_redesign.column.customer_name'),
        render: (row) => <div className={styles.il2}>{row.customer_name || '-'}</div>,
      },
      {
        key: 'total_amount',
        header: t('erp.erp_sales_order_redesign.column.total_amount'),
        align: 'right',
        sortable: true,
        render: (row) => <span className={styles.il4}>{formatAmount(row.total_amount)}</span>,
      },
      {
        key: 'order_date',
        header: t('erp.erp_sales_order_redesign.column.order_date'),
        sortable: true,
        render: (row) => <span>{toDateInput(row.order_date) || '-'}</span>,
      },
      {
        key: 'delivery_date',
        header: t('erp.erp_sales_order_redesign.column.delivery_date'),
        sortable: true,
        render: (row) => <span>{toDateInput(row.delivery_date) || '-'}</span>,
      },
      {
        key: 'status',
        header: t('erp.erp_sales_order_redesign.column.status'),
        align: 'center',
        render: (row) => {
          const config = statusConfig[row.status];
          return (
            <Badge variant={config?.variant ?? 'default'}>
              {config?.label ?? t('erp.erp_sales_order_redesign.status.unknown')}
            </Badge>
          );
        },
      },
      {
        key: 'actions',
        header: t('erp.erp_sales_order_redesign.column.actions'),
        align: 'right',
        render: (row) => (
          <div className={styles.il7}>
            <Button
              variant='ghost'
              size='sm'
              leftIcon={<Eye size={14} />}
              onClick={() => {
                setSelectedOrder(row);
                setDetailDrawerOpen(true);
              }}
            >
              {t('erp.erp_sales_order_redesign.action.detail')}
            </Button>
            <Button
              variant='ghost'
              size='sm'
              leftIcon={<Edit2 size={14} />}
              onClick={() => openEditModal(row)}
            >
              {t('erp.erp_sales_order_redesign.action.edit')}
            </Button>
            <Button
              variant='ghost'
              size='sm'
              leftIcon={<Trash2 size={14} />}
              onClick={() => setDeleteTarget(row)}
            >
              {t('erp.erp_sales_order_redesign.action.delete')}
            </Button>
          </div>
        ),
      },
    ],
    [formatAmount, openEditModal, statusConfig, t]
  );

  return (
    <>
      <ListPageTemplate<SalesOrder>
        header={{
          title: t('erp.erp_sales_order_redesign.title'),
          subtitle: t('erp.erp_sales_order_redesign.subtitle'),
          breadcrumbs: [
            { label: t('erp.erp_sales_order_redesign.breadcrumb.home'), href: '/dashboard' },
            { label: t('erp.erp_sales_order_redesign.breadcrumb.erp') },
            { label: t('erp.erp_sales_order_redesign.breadcrumb.sales_order') },
          ],
        }}
        toolbar={
          <>
            <div className={styles.il8}>
              <Input
                placeholder={t('erp.erp_sales_order_redesign.search_placeholder')}
                value={searchQuery}
                onChange={(e) => setSearchQuery(e.target.value)}
                leftIcon={<Search size={16} />}
                className={styles.il9}
              />
            </div>
            <div className={styles.il11}>
              <Button
                variant='ghost'
                leftIcon={<RefreshCw size={16} />}
                onClick={() => refetch()}
              >
                {t('erp.erp_sales_order_redesign.button.refresh')}
              </Button>
              <Button
                variant='primary'
                leftIcon={<Plus size={16} />}
                onClick={openCreateModal}
              >
                {t('erp.erp_sales_order_redesign.button.create_order')}
              </Button>
            </div>
          </>
        }
        columns={columns}
        data={orders}
        rowKey='id'
        loading={isLoading}
        error={error ? (error as Error).message : null}
        emptyTitle={t('erp.erp_sales_order_redesign.empty.title')}
        emptyDescription={t('erp.erp_sales_order_redesign.empty.description')}
        footer={
          <div
            style={{
              display: 'grid',
              gridTemplateColumns: 'repeat(4, 1fr)',
              gap: 'var(--space-3)',
            }}
          >
            <StatTile
              loading={isLoading}
              label={t('erp.erp_sales_order_redesign.stat.total')}
              value={statsData?.total ?? 0}
              icon={FileText}
              accent='cyan'
            />
            <StatTile
              loading={isLoading}
              label={t('erp.erp_sales_order_redesign.stat.pending')}
              value={countByStatus('pending')}
              icon={Clock}
              accent='warning'
            />
            <StatTile
              loading={isLoading}
              label={t('erp.erp_sales_order_redesign.stat.shipped')}
              value={countByStatus('shipped')}
              icon={Truck}
              accent='amber'
            />
            <StatTile
              loading={isLoading}
              label={t('erp.erp_sales_order_redesign.stat.completed_amount')}
              value={formatAmount(statsData?.completed_total_amount ?? 0)}
              icon={DollarSign}
              accent='success'
            />
          </div>
        }
      >
        <Tabs
          tabs={tabsConfig}
          activeTab={activeTab}
          onChange={(id) => setActiveTab(id as SalesOrderTab)}
        />
      </ListPageTemplate>

      {
        <div className={styles.il12}>
          <Pagination
            current={currentPage}
            total={totalPages}
            pageSize={pageSize}
            totalItems={totalItems}
            onChange={setCurrentPage}
            showSizeChanger
            pageSizeOptions={[10, 20, 50]}
            onPageSizeChange={(size) => {
              setPageSize(size);
              setCurrentPage(1);
            }}
          />
        </div>
      }

      {/* 订单详情抽屉 */}
      <Drawer
        open={detailDrawerOpen}
        onClose={() => {
          setDetailDrawerOpen(false);
          setSelectedOrder(null);
        }}
        title={t('erp.erp_sales_order_redesign.drawer.detail_title')}
        size='lg'
      >
        {selectedOrder && (
          <div style={colGap4}>
            <Card>
              <div className={styles.il13}>
                <div>
                  <div style={detailLabel}>{selectedOrder.order_no}</div>
                  <div className={styles.il14}>{selectedOrder.customer_name || '-'}</div>
                </div>
                <Badge variant={statusConfig[selectedOrder.status]?.variant ?? 'default'}>
                  {statusConfig[selectedOrder.status]?.label ??
                    t('erp.erp_sales_order_redesign.status.unknown')}
                </Badge>
              </div>
            </Card>

            <Card title={t('erp.erp_sales_order_redesign.card.total_amount')}>
              <div className={styles.il16}>{formatAmount(selectedOrder.total_amount)}</div>
            </Card>

            <Card title={t('erp.erp_sales_order_redesign.card.order_info')}>
              <div className={styles.il17}>
                <div>
                  <div style={detailLabel}>
                    {t('erp.erp_sales_order_redesign.field.customer_name')}
                  </div>
                  <div style={detailValue}>{selectedOrder.customer_name || '-'}</div>
                </div>
                <div>
                  <div style={detailLabel}>
                    {t('erp.erp_sales_order_redesign.field.payable_amount')}
                  </div>
                  <div style={detailValue}>{formatAmount(selectedOrder.payable_amount)}</div>
                </div>
                <div>
                  <div style={detailLabel}>
                    {t('erp.erp_sales_order_redesign.field.order_date')}
                  </div>
                  <div className={styles.il20}>{toDateInput(selectedOrder.order_date) || '-'}</div>
                </div>
                <div>
                  <div style={detailLabel}>
                    {t('erp.erp_sales_order_redesign.field.delivery_date')}
                  </div>
                  <div className={styles.il21}>
                    {toDateInput(selectedOrder.delivery_date) || '-'}
                  </div>
                </div>
                <div>
                  <div style={detailLabel}>{t('erp.erp_sales_order_redesign.field.remark')}</div>
                  <div style={detailValue}>{selectedOrder.remark || '-'}</div>
                </div>
              </div>
            </Card>

            {availableActions(selectedOrder.status).length > 0 && (
              <Card>
                <div className={styles.il7}>
                  {availableActions(selectedOrder.status).map((action) => (
                    <Button
                      key={action}
                      variant={action === 'cancel' ? 'danger' : 'primary'}
                      size='sm'
                      loading={statusMutation.isPending}
                      leftIcon={
                        action === 'cancel' ? <XCircle size={14} /> : <CheckCircle2 size={14} />
                      }
                      onClick={() => statusMutation.mutate({ id: selectedOrder.id, action })}
                    >
                      {actionLabel(action)}
                    </Button>
                  ))}
                </div>
              </Card>
            )}
          </div>
        )}
      </Drawer>

      {/* 新建/编辑订单弹窗 */}
      <Modal
        open={formModalOpen}
        onClose={() => {
          setFormModalOpen(false);
          setEditingOrder(null);
        }}
        title={
          editingOrder
            ? t('erp.erp_sales_order_redesign.modal.edit_title')
            : t('erp.erp_sales_order_redesign.modal.create_title')
        }
        size='lg'
        footer={
          <>
            <Button
              variant='ghost'
              onClick={() => {
                setFormModalOpen(false);
                setEditingOrder(null);
              }}
            >
              {t('erp.erp_sales_order_redesign.button.cancel')}
            </Button>
            <Button
              variant='primary'
              loading={createMutation.isPending || updateMutation.isPending}
              onClick={submitForm}
            >
              {editingOrder
                ? t('erp.erp_sales_order_redesign.modal.save_changes')
                : t('erp.erp_sales_order_redesign.modal.create')}
            </Button>
          </>
        }
      >
        <div style={colGap4}>
          <div className={styles.il22}>
            <div>
              <label
                htmlFor='so-order-no'
                style={sectionTitle}
              >
                {t('erp.erp_sales_order_redesign.form.order_no')} *
              </label>
              <Input
                id='so-order-no'
                value={formState.order_no}
                disabled={!!editingOrder}
                placeholder={t('erp.erp_sales_order_redesign.form.order_no_placeholder')}
                onChange={(e) => setFormState((s) => ({ ...s, order_no: e.target.value }))}
              />
            </div>
            <div>
              <label
                htmlFor='so-customer'
                style={sectionTitle}
              >
                {t('erp.erp_sales_order_redesign.form.customer_name')} *
              </label>
              <Select
                id='so-customer'
                value={formState.customer_id}
                options={[
                  {
                    value: '',
                    label: t('erp.erp_sales_order_redesign.form.customer_name_placeholder'),
                  },
                  ...(customerOptions ?? []),
                ]}
                onChange={(e) => setFormState((s) => ({ ...s, customer_id: e.target.value }))}
              />
            </div>
            <div>
              <label
                htmlFor='so-order-date'
                style={sectionTitle}
              >
                {t('erp.erp_sales_order_redesign.form.order_date')}
              </label>
              <Input
                id='so-order-date'
                type='date'
                value={formState.order_date}
                onChange={(e) => setFormState((s) => ({ ...s, order_date: e.target.value }))}
              />
            </div>
            <div>
              <label
                htmlFor='so-delivery-date'
                style={sectionTitle}
              >
                {t('erp.erp_sales_order_redesign.form.delivery_date')}
              </label>
              <Input
                id='so-delivery-date'
                type='date'
                value={formState.delivery_date}
                onChange={(e) => setFormState((s) => ({ ...s, delivery_date: e.target.value }))}
              />
            </div>
            <div>
              <label
                htmlFor='so-total-amount'
                style={sectionTitle}
              >
                {t('erp.erp_sales_order_redesign.form.total_amount')}
              </label>
              <Input
                id='so-total-amount'
                type='number'
                value={formState.total_amount}
                onChange={(e) => setFormState((s) => ({ ...s, total_amount: e.target.value }))}
              />
            </div>
            <div>
              <label
                htmlFor='so-remark'
                style={sectionTitle}
              >
                {t('erp.erp_sales_order_redesign.form.remark')}
              </label>
              <Input
                id='so-remark'
                value={formState.remark}
                onChange={(e) => setFormState((s) => ({ ...s, remark: e.target.value }))}
              />
            </div>
          </div>
        </div>
      </Modal>

      {/* 删除确认弹窗 */}
      <Modal
        open={!!deleteTarget}
        onClose={() => setDeleteTarget(null)}
        title={t('erp.erp_sales_order_redesign.delete.title')}
        size='sm'
        footer={
          <>
            <Button
              variant='ghost'
              onClick={() => setDeleteTarget(null)}
            >
              {t('erp.erp_sales_order_redesign.button.cancel')}
            </Button>
            <Button
              variant='danger'
              loading={deleteMutation.isPending}
              onClick={() => deleteTarget && deleteMutation.mutate(deleteTarget.id)}
            >
              {t('erp.erp_sales_order_redesign.delete.confirm')}
            </Button>
          </>
        }
      >
        <p className={styles.il23}>
          {t('erp.erp_sales_order_redesign.delete.confirm_message', {
            order_no: deleteTarget?.order_no,
          })}
        </p>
      </Modal>

      <ToastContainer
        toasts={toasts}
        onDismiss={(id) => setToasts((prev) => prev.filter((x) => x.id !== id))}
      />
    </>
  );
};

export default ErpSalesOrderRedesignPage;
