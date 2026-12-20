import React, { useState, useEffect, useMemo, useCallback } from 'react';
import styles from './PurchaseOrderPage.module.css';
import { useQuery, useMutation, useQueryClient } from '@tanstack/react-query';
import {
  Plus,
  Search,
  RefreshCw,
  Clock,
  CheckCircle,
  Ban,
  Eye,
  Edit2,
  Trash2,
  FileText,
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
import { erpApi } from '@/api/erp';
import type {
  CreatePurchaseOrderRequest,
  PurchaseOrder,
  PurchaseOrderStatus,
  UpdatePurchaseOrderRequest,
} from '@/api/erp/core/types';
import { useTranslation } from 'react-i18next';

import '@/theme/redesign-tokens.css';
import '@/theme/redesign-global.css';
import { formatDate, formatDateTime } from '@/utils/date';

const QUERY_KEY = ['erp', 'purchase-orders'];

// 头像/hero 重复样式（字号迁 token，px 精确等价；其余值不变）
const heroOrder: React.CSSProperties = {
  fontSize: 'var(--text-xl)',
  fontWeight: 600,
  color: 'var(--accent-primary-text)',
  marginBottom: 4,
};
const heroAmount: React.CSSProperties = {
  marginTop: 'var(--space-4)',
  fontSize: 'var(--text-2xl)',
  fontWeight: 700,
  color: 'var(--text-primary)',
};

type PurchaseTab = 'all' | PurchaseOrderStatus;

/** 明细行草稿：数量/单价以字符串保存，提交时再解析，避免受控输入丢字符 */
interface LineDraft {
  key: string;
  material_id: string;
  quantity: string;
  unit_price: string;
}

interface OrderFormState {
  supplier_id: string;
  order_date: string;
  delivery_date: string;
  remark: string;
}

const todayISO = () => new Date().toISOString().slice(0, 10);

/** 后端契约 success:false 也是 HTTP 200，必须显式判定后再交给调用方 */
function ensureSuccess(res: { success: boolean; message?: string }): void {
  if (!res.success) {
    throw new Error(res.message || 'request failed');
  }
}

const PurchaseOrderPage: React.FC = () => {
  const { t } = useTranslation();
  const queryClient = useQueryClient();

  const statusConfig = useMemo(
    () => ({
      pending: {
        label: t('erp.purchase_order.status.pending'),
        variant: 'warning' as const,
      },
      approved: {
        label: t('erp.purchase_order.status.approved'),
        variant: 'success' as const,
      },
      cancelled: {
        label: t('erp.purchase_order.status.cancelled'),
        variant: 'default' as const,
      },
    }),
    [t]
  );

  const [activeTab, setActiveTab] = useState<PurchaseTab>('all');
  const [searchQuery, setSearchQuery] = useState('');
  const [debouncedSearch, setDebouncedSearch] = useState('');
  const [currentPage, setCurrentPage] = useState(1);
  const [pageSize, setPageSize] = useState(10);
  const [detailDrawerOpen, setDetailDrawerOpen] = useState(false);
  const [selectedOrder, setSelectedOrder] = useState<PurchaseOrder | null>(null);
  const [createModalOpen, setCreateModalOpen] = useState(false);
  const [editTarget, setEditTarget] = useState<PurchaseOrder | null>(null);
  const [deleteTarget, setDeleteTarget] = useState<PurchaseOrder | null>(null);
  const [toasts, setToasts] = useState<Toast[]>([]);

  // 新建表单（受控）
  const [form, setForm] = useState<OrderFormState>({
    supplier_id: '',
    order_date: todayISO(),
    delivery_date: '',
    remark: '',
  });
  const [lines, setLines] = useState<LineDraft[]>([]);

  // 编辑表单（后端只接受 supplier_name / delivery_date / remark）
  const [editForm, setEditForm] = useState<{ delivery_date: string; remark: string }>({
    delivery_date: '',
    remark: '',
  });

  const pushToast = useCallback((type: Toast['variant'], message: string) => {
    const id = `${Date.now()}-${Math.random().toString(36).slice(2, 8)}`;
    setToasts((prev) => [...prev, { id, variant: type, message }]);
    setTimeout(() => {
      setToasts((prev) => prev.filter((x) => x.id !== id));
    }, 4000);
  }, []);

  useEffect(() => {
    const timer = setTimeout(() => setDebouncedSearch(searchQuery.trim()), 300);
    return () => clearTimeout(timer);
  }, [searchQuery]);

  // 筛选条件变化时回到第一页
  useEffect(() => {
    setCurrentPage(1);
  }, [activeTab, debouncedSearch]);

  // 列表：服务端分页 + 检索 + 状态过滤
  const listQuery = useQuery({
    queryKey: [...QUERY_KEY, 'list', activeTab, debouncedSearch, currentPage, pageSize],
    queryFn: async () => {
      const res = await erpApi.purchaseOrders.list({
        page: currentPage,
        pageSize,
        search: debouncedSearch || undefined,
        status: activeTab === 'all' ? undefined : activeTab,
      });
      if (!res.success || !res.data) {
        throw new Error(res.message || t('erp.purchase_order.error.load'));
      }
      return res.data;
    },
  });

  const orders = listQuery.data?.orders ?? [];
  const total = listQuery.data?.total ?? 0;
  const totalPages = Math.max(1, Math.ceil(total / pageSize));

  // 统计：4 次 page_size=1 的 COUNT 并发，口径与后端一致（不受当前页影响）
  const statsQuery = useQuery({
    queryKey: [...QUERY_KEY, 'stats'],
    queryFn: async () => {
      const one = { page: 1, pageSize: 1 };
      const [all, pending, approved, cancelled] = await Promise.all([
        erpApi.purchaseOrders.list(one),
        erpApi.purchaseOrders.list({ ...one, status: 'pending' }),
        erpApi.purchaseOrders.list({ ...one, status: 'approved' }),
        erpApi.purchaseOrders.list({ ...one, status: 'cancelled' }),
      ]);
      return {
        total: all.data?.total ?? 0,
        pending: pending.data?.total ?? 0,
        approved: approved.data?.total ?? 0,
        cancelled: cancelled.data?.total ?? 0,
      };
    },
  });
  const stats = statsQuery.data ?? { total: 0, pending: 0, approved: 0, cancelled: 0 };

  // 供应商下拉：真实 /erp/suppliers（后端原生列名 code/name）
  const suppliersQuery = useQuery({
    queryKey: ['erp', 'suppliers', 'options'],
    queryFn: async () => {
      const res = await erpApi.suppliers.list({ page: 1, pageSize: 200 });
      if (!res.success) throw new Error(res.message || t('erp.purchase_order.error.load'));
      return res.data?.suppliers ?? [];
    },
  });

  const supplierOptions = useMemo(
    () =>
      (suppliersQuery.data ?? []).map((s) => ({
        value: s.id,
        label: [s.code ?? s.supplier_code, s.name ?? s.supplier_name].filter(Boolean).join(' - '),
      })),
    [suppliersQuery.data]
  );

  // 物料下拉：明细行选择用
  const materialsQuery = useQuery({
    queryKey: ['erp', 'materials', 'options'],
    queryFn: async () => {
      const res = await erpApi.materials.list({ page: 1, pageSize: 200 });
      if (!res.success) throw new Error(res.message || t('erp.purchase_order.error.load'));
      return res.data?.items ?? [];
    },
  });

  const materialMap = useMemo(
    () => new Map((materialsQuery.data ?? []).map((m) => [m.id, m])),
    [materialsQuery.data]
  );

  const materialOptions = useMemo(
    () =>
      (materialsQuery.data ?? []).map((m) => ({
        value: m.id,
        label: [m.code ?? m.material_code, m.name ?? m.material_name].filter(Boolean).join(' - '),
      })),
    [materialsQuery.data]
  );

  const invalidate = () => {
    queryClient.invalidateQueries({ queryKey: QUERY_KEY });
  };

  // 新建
  const createMutation = useMutation({
    mutationFn: async (payload: CreatePurchaseOrderRequest) => {
      const res = await erpApi.purchaseOrders.create(payload);
      ensureSuccess(res);
    },
    onSuccess: () => {
      setCreateModalOpen(false);
      setForm({ supplier_id: '', order_date: todayISO(), delivery_date: '', remark: '' });
      setLines([]);
      invalidate();
      pushToast('success', t('erp.purchase_order.toast.created'));
    },
    onError: (err) =>
      pushToast(
        'error',
        t('erp.purchase_order.toast.failed') +
          (err instanceof Error && err.message ? `: ${err.message}` : '')
      ),
  });

  // 编辑（交期 / 备注）
  const updateMutation = useMutation({
    mutationFn: async ({ id, payload }: { id: string; payload: UpdatePurchaseOrderRequest }) => {
      const res = await erpApi.purchaseOrders.update(id, payload);
      ensureSuccess(res);
    },
    onSuccess: () => {
      setEditTarget(null);
      invalidate();
      pushToast('success', t('erp.purchase_order.toast.updated'));
    },
    onError: (err) =>
      pushToast(
        'error',
        t('erp.purchase_order.toast.failed') +
          (err instanceof Error && err.message ? `: ${err.message}` : '')
      ),
  });

  // 删除（软删）
  const deleteMutation = useMutation({
    mutationFn: async (id: string) => {
      const res = await erpApi.purchaseOrders.delete(id);
      ensureSuccess(res);
    },
    onSuccess: () => {
      // 删掉当前页最后一条时回退一页，避免停在空页
      if (orders.length <= 1 && currentPage > 1) {
        setCurrentPage((p) => p - 1);
      }
      setDeleteTarget(null);
      invalidate();
      pushToast('success', t('erp.purchase_order.toast.deleted'));
    },
    onError: (err) => {
      setDeleteTarget(null);
      pushToast(
        'error',
        t('erp.purchase_order.toast.delete_failed') +
          (err instanceof Error && err.message ? `: ${err.message}` : '')
      );
    },
  });

  // 状态动作：审批 / 取消（专用端点，不走 update）
  const statusMutation = useMutation({
    mutationFn: async ({ id, action }: { id: string; action: 'approve' | 'cancel' }) => {
      const res =
        action === 'approve'
          ? await erpApi.purchaseOrders.approve(id)
          : await erpApi.purchaseOrders.cancel(id);
      ensureSuccess(res);
    },
    onSuccess: (_data, vars) => {
      setDetailDrawerOpen(false);
      setSelectedOrder(null);
      invalidate();
      pushToast(
        'success',
        vars.action === 'approve'
          ? t('erp.purchase_order.toast.approved')
          : t('erp.purchase_order.toast.cancelled')
      );
    },
    onError: (err) =>
      pushToast(
        'error',
        t('erp.purchase_order.toast.failed') +
          (err instanceof Error && err.message ? `: ${err.message}` : '')
      ),
  });

  const formatAmount = (amount: number | null | undefined) => `¥ ${(amount ?? 0).toLocaleString()}`;

  // 打开新建弹窗
  const openCreate = () => {
    setForm({ supplier_id: '', order_date: todayISO(), delivery_date: '', remark: '' });
    setLines([]);
    setCreateModalOpen(true);
  };

  // 打开编辑弹窗
  const openEdit = (order: PurchaseOrder) => {
    setEditTarget(order);
    setEditForm({
      delivery_date: order.delivery_date ? order.delivery_date.slice(0, 10) : '',
      remark: order.remark ?? '',
    });
  };

  const addLine = () => {
    setLines((prev) => [
      ...prev,
      {
        key: `${Date.now()}-${Math.random().toString(36).slice(2, 8)}`,
        material_id: '',
        quantity: '1',
        unit_price: '',
      },
    ]);
  };

  const removeLine = (key: string) => {
    setLines((prev) => prev.filter((l) => l.key !== key));
  };

  const patchLine = (key: string, patch: Partial<LineDraft>) => {
    setLines((prev) => prev.map((l) => (l.key === key ? { ...l, ...patch } : l)));
  };

  const submitCreate = () => {
    if (!form.supplier_id) {
      pushToast('error', t('erp.purchase_order.validation.supplier_required'));
      return;
    }
    const items = lines
      .filter((l) => l.material_id && Number(l.quantity) > 0)
      .map((l) => {
        const material = materialMap.get(l.material_id);
        const quantity = Number(l.quantity);
        const unitPrice = Number(l.unit_price) || 0;
        return {
          material_id: l.material_id,
          material_name: material?.name ?? material?.material_name ?? '',
          quantity,
          unit_price: unitPrice,
          amount: Number((quantity * unitPrice).toFixed(2)),
        };
      });

    if (items.length === 0) {
      pushToast('error', t('erp.purchase_order.validation.items_required'));
      return;
    }

    createMutation.mutate({
      supplier_id: form.supplier_id,
      order_date: form.order_date,
      delivery_date: form.delivery_date || undefined,
      remark: form.remark || undefined,
      items,
    });
  };

  const submitEdit = () => {
    if (!editTarget) return;
    updateMutation.mutate({
      id: editTarget.id,
      payload: {
        delivery_date: editForm.delivery_date || undefined,
        remark: editForm.remark || undefined,
      },
    });
  };

  const tabsConfig = [
    { id: 'all', label: t('erp.purchase_order.tab.all') },
    {
      id: 'pending',
      label: t('erp.purchase_order.tab.pending'),
      badge: stats.pending,
    },
    { id: 'approved', label: t('erp.purchase_order.tab.approved') },
    { id: 'cancelled', label: t('erp.purchase_order.tab.cancelled') },
  ];

  const columns: DataTableColumn<PurchaseOrder>[] = [
    {
      key: 'order_no',
      header: t('erp.purchase_order.column.order_no'),
      sortable: true,
      render: (row) => (
        <div>
          <div className={styles.il1}>{row.order_no}</div>
          <div className={styles.il2}>{formatDateTime(row.created_at)}</div>
        </div>
      ),
    },
    {
      key: 'supplier',
      header: t('erp.purchase_order.column.supplier'),
      render: (row) => <div className={styles.il3}>{row.supplier_name}</div>,
    },
    {
      key: 'payable_amount',
      header: t('erp.purchase_order.column.amount'),
      align: 'right',
      sortable: true,
      render: (row) => <span className={styles.il5}>{formatAmount(row.payable_amount)}</span>,
    },
    {
      key: 'status',
      header: t('erp.purchase_order.column.status'),
      render: (row) => {
        const config = statusConfig[row.status];
        return <Badge variant={config.variant}>{config.label}</Badge>;
      },
    },
    {
      key: 'order_date',
      header: t('erp.purchase_order.column.order_date'),
      render: (row) => <span className={styles.il9}>{formatDate(row.order_date)}</span>,
    },
    {
      key: 'delivery_date',
      header: t('erp.purchase_order.column.delivery_date'),
      render: (row) => (
        <span className={styles.il9}>
          {row.delivery_date ? formatDate(row.delivery_date) : '—'}
        </span>
      ),
    },
    {
      key: 'actions',
      header: t('erp.purchase_order.column.actions'),
      align: 'right',
      width: 190,
      render: (row) => (
        <div className={styles.il10}>
          <Button
            size='sm'
            variant='ghost'
            leftIcon={<Eye size={14} />}
            onClick={() => {
              setSelectedOrder(row);
              setDetailDrawerOpen(true);
            }}
          >
            {t('erp.purchase_order.action.detail')}
          </Button>
          <Button
            size='sm'
            variant='ghost'
            leftIcon={<Edit2 size={14} />}
            onClick={() => openEdit(row)}
          >
            {t('erp.purchase_order.action.edit')}
          </Button>
          <Button
            size='sm'
            variant='ghost'
            leftIcon={<Trash2 size={14} />}
            onClick={() => setDeleteTarget(row)}
            className={styles.il11}
          >
            {t('erp.purchase_order.action.delete')}
          </Button>
        </div>
      ),
    },
  ];

  const availableActions = (status: PurchaseOrderStatus): Array<'approve' | 'cancel'> =>
    status === 'pending' ? ['approve', 'cancel'] : status === 'approved' ? ['cancel'] : [];

  return (
    <>
      <ListPageTemplate<PurchaseOrder>
        header={{
          title: t('erp.purchase_order.title'),
          subtitle: t('erp.purchase_order.subtitle'),
        }}
        toolbar={
          <>
            <div className={styles.il12}>
              <Input
                placeholder={t('erp.purchase_order.search_placeholder')}
                value={searchQuery}
                onChange={(e) => setSearchQuery(e.target.value)}
                leftIcon={<Search size={16} />}
                className={styles.il13}
              />
            </div>
            <div className={styles.il15}>
              <Button
                variant='ghost'
                leftIcon={<RefreshCw size={16} />}
                onClick={() => {
                  void listQuery.refetch();
                  void statsQuery.refetch();
                }}
              >
                {t('erp.purchase_order.button.refresh')}
              </Button>
              <Button
                variant='primary'
                leftIcon={<Plus size={16} />}
                onClick={openCreate}
              >
                {t('erp.purchase_order.button.create')}
              </Button>
            </div>
          </>
        }
        columns={columns}
        data={orders}
        rowKey='id'
        loading={listQuery.isLoading}
        error={listQuery.error ? (listQuery.error as Error).message : null}
        emptyTitle={t('erp.purchase_order.empty.title')}
        emptyDescription={t('erp.purchase_order.empty.description')}
        tableProps={{
          onRowClick: (row) => {
            setSelectedOrder(row);
            setDetailDrawerOpen(true);
          },
        }}
        footer={
          <div
            style={{
              display: 'grid',
              gridTemplateColumns: 'repeat(4, 1fr)',
              gap: 'var(--space-3)',
            }}
          >
            <StatTile
              loading={listQuery.isLoading || statsQuery.isLoading}
              label={t('erp.purchase_order.stat.total')}
              value={stats.total}
              icon={FileText}
              accent='amber'
            />
            <StatTile
              loading={listQuery.isLoading || statsQuery.isLoading}
              label={t('erp.purchase_order.stat.pending')}
              value={stats.pending}
              icon={Clock}
              accent='warning'
            />
            <StatTile
              loading={listQuery.isLoading || statsQuery.isLoading}
              label={t('erp.purchase_order.stat.approved')}
              value={stats.approved}
              icon={CheckCircle}
              accent='success'
            />
            <StatTile
              loading={listQuery.isLoading || statsQuery.isLoading}
              label={t('erp.purchase_order.stat.cancelled')}
              value={stats.cancelled}
              icon={Ban}
              accent='cyan'
            />
          </div>
        }
      >
        <Tabs
          tabs={tabsConfig}
          activeTab={activeTab}
          onChange={(id) => setActiveTab(id as PurchaseTab)}
        />
      </ListPageTemplate>

      {
        <div className={styles.il16}>
          <Pagination
            current={currentPage}
            total={totalPages}
            pageSize={pageSize}
            totalItems={total}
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

      {/* 采购订单详情抽屉 */}
      <Drawer
        open={detailDrawerOpen}
        onClose={() => {
          setDetailDrawerOpen(false);
          setSelectedOrder(null);
        }}
        title={t('erp.purchase_order.drawer.detail_title')}
        size='lg'
      >
        {selectedOrder && (
          <div className={styles.il17}>
            <Card>
              <div className={styles.il18}>
                <div>
                  <div style={heroOrder}>{selectedOrder.order_no}</div>
                  <div className={styles.il19}>{selectedOrder.supplier_name}</div>
                </div>
                <div className={styles.il20}>
                  <Badge variant={statusConfig[selectedOrder.status].variant}>
                    {statusConfig[selectedOrder.status].label}
                  </Badge>
                </div>
              </div>
              <div style={heroAmount}>{formatAmount(selectedOrder.payable_amount)}</div>
            </Card>

            <Card title={t('erp.purchase_order.drawer.basic_info')}>
              <div className={styles.il21}>
                <InfoItem
                  label={t('erp.purchase_order.drawer.supplier_name')}
                  value={selectedOrder.supplier_name}
                />
                <InfoItem
                  label={t('erp.purchase_order.drawer.order_date')}
                  value={formatDate(selectedOrder.order_date)}
                />
                <InfoItem
                  label={t('erp.purchase_order.drawer.delivery_date')}
                  value={
                    selectedOrder.delivery_date ? formatDate(selectedOrder.delivery_date) : '—'
                  }
                />
                <InfoItem
                  label={t('erp.purchase_order.drawer.created_at')}
                  value={formatDateTime(selectedOrder.created_at)}
                />
                <InfoItem
                  label={t('erp.purchase_order.drawer.total_amount')}
                  value={formatAmount(selectedOrder.total_amount)}
                />
                <InfoItem
                  label={t('erp.purchase_order.drawer.tax_amount')}
                  value={formatAmount(selectedOrder.tax_amount)}
                />
                <InfoItem
                  label={t('erp.purchase_order.drawer.discount_amount')}
                  value={formatAmount(selectedOrder.discount_amount)}
                />
                <InfoItem
                  label={t('erp.purchase_order.drawer.payable_amount')}
                  value={formatAmount(selectedOrder.payable_amount)}
                />
              </div>
            </Card>

            {selectedOrder.remark && (
              <Card title={t('erp.purchase_order.drawer.remark')}>
                <p className={styles.il22}>{selectedOrder.remark}</p>
              </Card>
            )}

            {availableActions(selectedOrder.status).length > 0 && (
              <div className={styles.il23}>
                {availableActions(selectedOrder.status).includes('cancel') && (
                  <Button
                    variant='ghost'
                    leftIcon={<XCircle size={16} />}
                    onClick={() =>
                      statusMutation.mutate({ id: selectedOrder.id, action: 'cancel' })
                    }
                    loading={statusMutation.isPending}
                    className={styles.il24}
                  >
                    {t('erp.purchase_order.action.cancel')}
                  </Button>
                )}
                {availableActions(selectedOrder.status).includes('approve') && (
                  <Button
                    variant='primary'
                    leftIcon={<CheckCircle size={16} />}
                    onClick={() =>
                      statusMutation.mutate({ id: selectedOrder.id, action: 'approve' })
                    }
                    loading={statusMutation.isPending}
                  >
                    {t('erp.purchase_order.action.approve')}
                  </Button>
                )}
              </div>
            )}
          </div>
        )}
      </Drawer>

      {/* 新建采购订单弹窗 */}
      <Modal
        open={createModalOpen}
        onClose={() => setCreateModalOpen(false)}
        title={t('erp.purchase_order.modal.title')}
        size='lg'
        footer={
          <>
            <Button
              variant='ghost'
              onClick={() => setCreateModalOpen(false)}
            >
              {t('erp.purchase_order.button.cancel')}
            </Button>
            <Button
              variant='primary'
              onClick={submitCreate}
              loading={createMutation.isPending}
            >
              {t('erp.purchase_order.modal.create')}
            </Button>
          </>
        }
      >
        <div className={styles.il27}>
          <div className={styles.il28}>
            <div>
              <label
                htmlFor='po-supplier'
                className={styles.il29}
              >
                {t('erp.purchase_order.form.supplier')} <span className={styles.il30}>*</span>
              </label>
              <Select
                id='po-supplier'
                placeholder={t('erp.purchase_order.form.supplier_placeholder')}
                value={form.supplier_id}
                onChange={(e) => setForm((f) => ({ ...f, supplier_id: e.target.value }))}
                options={supplierOptions}
              />
            </div>
            <div>
              <label
                htmlFor='po-order-date'
                className={styles.il31}
              >
                {t('erp.purchase_order.form.order_date')} <span className={styles.il30}>*</span>
              </label>
              <Input
                id='po-order-date'
                type='date'
                value={form.order_date}
                onChange={(e) => setForm((f) => ({ ...f, order_date: e.target.value }))}
              />
            </div>
            <div>
              <label
                htmlFor='po-delivery-date'
                className={styles.il32}
              >
                {t('erp.purchase_order.form.delivery_date')}
              </label>
              <Input
                id='po-delivery-date'
                type='date'
                value={form.delivery_date}
                onChange={(e) => setForm((f) => ({ ...f, delivery_date: e.target.value }))}
              />
            </div>
          </div>

          <div>
            <div className={styles.il36}>{t('erp.purchase_order.form.items_title')}</div>
            {lines.length === 0 && (
              <p className={styles.il39}>{t('erp.purchase_order.form.items_empty')}</p>
            )}
            {lines.map((line, index) => (
              <div
                key={line.key}
                className={styles.line}
              >
                <Select
                  aria-label={t('erp.purchase_order.form.item_material')}
                  placeholder={t('erp.purchase_order.form.item_material_placeholder')}
                  value={line.material_id}
                  onChange={(e) => patchLine(line.key, { material_id: e.target.value })}
                  options={materialOptions}
                />
                <Input
                  aria-label={t('erp.purchase_order.form.item_quantity')}
                  type='number'
                  min={0}
                  step='0.01'
                  placeholder={t('erp.purchase_order.form.item_quantity')}
                  value={line.quantity}
                  onChange={(e) => patchLine(line.key, { quantity: e.target.value })}
                />
                <Input
                  aria-label={t('erp.purchase_order.form.item_unit_price')}
                  type='number'
                  min={0}
                  step='0.01'
                  placeholder={t('erp.purchase_order.form.item_unit_price')}
                  value={line.unit_price}
                  onChange={(e) => patchLine(line.key, { unit_price: e.target.value })}
                />
                <span className={styles.lineAmount}>
                  {formatAmount((Number(line.quantity) || 0) * (Number(line.unit_price) || 0))}
                </span>
                <Button
                  size='sm'
                  variant='ghost'
                  aria-label={`${t('erp.purchase_order.form.remove_line')} ${index + 1}`}
                  onClick={() => removeLine(line.key)}
                  className={styles.il11}
                >
                  <Trash2 size={14} />
                </Button>
              </div>
            ))}
            <Button
              size='sm'
              variant='ghost'
              leftIcon={<Plus size={14} />}
              onClick={addLine}
            >
              {t('erp.purchase_order.form.add_line')}
            </Button>
          </div>

          <div>
            <label
              htmlFor='po-remark'
              className={styles.il36}
            >
              {t('erp.purchase_order.form.remark')}
            </label>
            <textarea
              id='po-remark'
              rows={3}
              placeholder={t('erp.purchase_order.form.remark_placeholder')}
              className={styles.il37}
              value={form.remark}
              onChange={(e) => setForm((f) => ({ ...f, remark: e.target.value }))}
            />
          </div>
        </div>
      </Modal>

      {/* 编辑采购订单弹窗（后端只接受 交期 / 备注） */}
      <Modal
        open={editTarget !== null}
        onClose={() => setEditTarget(null)}
        title={t('erp.purchase_order.modal.edit_title')}
        footer={
          <>
            <Button
              variant='ghost'
              onClick={() => setEditTarget(null)}
            >
              {t('erp.purchase_order.button.cancel')}
            </Button>
            <Button
              variant='primary'
              onClick={submitEdit}
              loading={updateMutation.isPending}
            >
              {t('erp.purchase_order.modal.save')}
            </Button>
          </>
        }
      >
        {editTarget && (
          <div className={styles.il27}>
            <div className={styles.il28}>
              <div>
                <div className={styles.il29}>{t('erp.purchase_order.drawer.supplier_name')}</div>
                <div className={styles.il40}>{editTarget.supplier_name}</div>
              </div>
              <div>
                <div className={styles.il31}>{t('erp.purchase_order.column.order_no')}</div>
                <div className={styles.il40}>{editTarget.order_no}</div>
              </div>
            </div>
            <div>
              <label
                htmlFor='po-edit-delivery-date'
                className={styles.il32}
              >
                {t('erp.purchase_order.form.delivery_date')}
              </label>
              <Input
                id='po-edit-delivery-date'
                type='date'
                value={editForm.delivery_date}
                onChange={(e) => setEditForm((f) => ({ ...f, delivery_date: e.target.value }))}
              />
            </div>
            <div>
              <label
                htmlFor='po-edit-remark'
                className={styles.il36}
              >
                {t('erp.purchase_order.form.remark')}
              </label>
              <textarea
                id='po-edit-remark'
                rows={3}
                placeholder={t('erp.purchase_order.form.remark_placeholder')}
                className={styles.il37}
                value={editForm.remark}
                onChange={(e) => setEditForm((f) => ({ ...f, remark: e.target.value }))}
              />
            </div>
          </div>
        )}
      </Modal>

      {/* 删除确认 */}
      <Modal
        open={deleteTarget !== null}
        onClose={() => setDeleteTarget(null)}
        title={t('erp.purchase_order.delete.title')}
        footer={
          <>
            <Button
              variant='ghost'
              onClick={() => setDeleteTarget(null)}
            >
              {t('erp.purchase_order.button.cancel')}
            </Button>
            <Button
              variant='primary'
              onClick={() => deleteTarget && deleteMutation.mutate(deleteTarget.id)}
              loading={deleteMutation.isPending}
            >
              {t('erp.purchase_order.delete.confirm')}
            </Button>
          </>
        }
      >
        <p className={styles.il22}>
          {t('erp.purchase_order.delete.body', { order_no: deleteTarget?.order_no ?? '' })}
        </p>
      </Modal>

      <ToastContainer
        toasts={toasts}
        onDismiss={(id) => setToasts((prev) => prev.filter((x) => x.id !== id))}
      />
    </>
  );
};

// 信息项组件
const InfoItem: React.FC<{ label: string; value: React.ReactNode }> = ({ label, value }) => (
  <div>
    <div className={styles.il39}>{label}</div>
    <div className={styles.il40}>{value}</div>
  </div>
);

export default PurchaseOrderPage;
