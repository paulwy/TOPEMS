import React, { useState, useEffect, useMemo } from 'react';
import styles from './PurchaseOrderPage.module.css';
import { useQuery, useMutation, useQueryClient } from '@tanstack/react-query';
import {
  Plus,
  Search,
  RefreshCw,
  Clock,
  CheckCircle,
  XCircle,
  Eye,
  Edit2,
  Trash2,
  DollarSign,
  FileText,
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
import type { PurchaseOrder as ApiPurchaseOrder } from '@/api/erp/core/types';
import { useTranslation } from 'react-i18next';

import '@/theme/redesign-tokens.css';
import '@/theme/redesign-global.css';
import { formatDateTime } from '@/utils/date';

const QUERY_KEY = ['erp', 'purchase-orders'];
const SUPPLIER_QUERY_KEY = ['erp', 'suppliers', 'brief'];

type OrderStatus = 'pending' | 'approved' | 'cancelled';

interface PurchaseOrderRow {
  id: string;
  order_no: string;
  supplier_id: string;
  supplier_name: string;
  order_date: string;
  delivery_date?: string;
  total_amount: number;
  payable_amount: number;
  status: OrderStatus;
  remark?: string;
  created_at: string;
}

interface CreateFormState {
  supplier_id: string;
  order_date: string;
  delivery_date: string;
  total_amount: string;
  tax_rate: string;
  discount_rate: string;
  remark: string;
}

interface EditFormState {
  supplier_id: string;
  delivery_date: string;
  remark: string;
}

const today = () => new Date().toISOString().slice(0, 10);

const emptyCreateForm = (): CreateFormState => ({
  supplier_id: '',
  order_date: today(),
  delivery_date: '',
  total_amount: '',
  tax_rate: '13',
  discount_rate: '0',
  remark: '',
});

// 头像/hero 重复样式（字号迁 token，px 精确等价；其余值不变）
const avatarCircle: React.CSSProperties = {
  width: 24,
  height: 24,
  borderRadius: '50%',
  backgroundColor: 'var(--accent-primary)',
  color: 'white',
  display: 'flex',
  alignItems: 'center',
  justifyContent: 'center',
  fontSize: 'var(--text-xs)',
  fontWeight: 600,
};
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

const toNumber = (value: string): number => {
  const parsed = Number(value);
  return Number.isFinite(parsed) ? parsed : 0;
};

const toIsoOrUndefined = (value: string): string | undefined => {
  if (!value) return undefined;
  const date = new Date(`${value}T00:00:00`);
  return Number.isNaN(date.getTime()) ? undefined : date.toISOString();
};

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
        variant: 'info' as const,
      },
      cancelled: {
        label: t('erp.purchase_order.status.cancelled'),
        variant: 'default' as const,
      },
    }),
    [t]
  );

  type PurchaseTab = 'all' | 'pending' | 'approved' | 'cancelled';
  const [activeTab, setActiveTab] = useState<PurchaseTab>('all');
  const [searchQuery, setSearchQuery] = useState('');
  const [debouncedSearch, setDebouncedSearch] = useState('');
  const [currentPage, setCurrentPage] = useState(1);
  const [pageSize, setPageSize] = useState(10);
  const [detailDrawerOpen, setDetailDrawerOpen] = useState(false);
  const [selectedOrder, setSelectedOrder] = useState<PurchaseOrderRow | null>(null);
  const [createModalOpen, setCreateModalOpen] = useState(false);
  const [createForm, setCreateForm] = useState<CreateFormState>(emptyCreateForm);
  const [editingOrder, setEditingOrder] = useState<PurchaseOrderRow | null>(null);
  const [editForm, setEditForm] = useState<EditFormState>({
    supplier_id: '',
    delivery_date: '',
    remark: '',
  });
  const [toasts, setToasts] = useState<Toast[]>([]);

  useEffect(() => {
    const timer = setTimeout(() => setDebouncedSearch(searchQuery.trim()), 300);
    return () => clearTimeout(timer);
  }, [searchQuery]);

  const pushToast = (type: Toast['variant'], message: string) => {
    const id = Date.now().toString();
    setToasts((prev) => [...prev, { id, variant: type, message }]);
    setTimeout(() => {
      setToasts((prev) => prev.filter((item) => item.id !== id));
    }, 4000);
  };

  const { data, isLoading, error, refetch } = useQuery({
    queryKey: [...QUERY_KEY, activeTab, debouncedSearch],
    queryFn: async () => {
      const response = await erpApi.purchaseOrders.list({ page: 1, pageSize: 100 });
      if (!response.success || !response.data) {
        throw new Error(response.message || t('erp.purchase_order.error.load'));
      }
      const apiOrders: ApiPurchaseOrder[] = response.data.orders || [];
      return apiOrders.map((o): PurchaseOrderRow => ({
        id: o.id,
        order_no: o.order_no,
        supplier_id: o.supplier_id,
        supplier_name: o.supplier_name,
        order_date: o.order_date,
        delivery_date: o.delivery_date,
        total_amount: o.total_amount,
        payable_amount: o.payable_amount,
        status: o.status,
        remark: o.remark,
        created_at: o.created_at,
      }));
    },
  });

  const { data: supplierOptions = [] } = useQuery({
    queryKey: SUPPLIER_QUERY_KEY,
    queryFn: async () => {
      const response = await erpApi.suppliers.listBrief({ page: 1, pageSize: 200 });
      const suppliers = response.data?.suppliers ?? [];
      return suppliers.map((s) => ({ value: s.id, label: `${s.name}（${s.code}）` }));
    },
    staleTime: 5 * 60 * 1000,
  });

  const invalidateOrders = () => queryClient.invalidateQueries({ queryKey: QUERY_KEY });

  const createMutation = useMutation({
    mutationFn: (form: CreateFormState) =>
      erpApi.purchaseOrders.create({
        supplier_id: form.supplier_id,
        order_date: toIsoOrUndefined(form.order_date) ?? new Date().toISOString(),
        delivery_date: toIsoOrUndefined(form.delivery_date),
        items: [],
        total_amount: toNumber(form.total_amount),
        tax_rate: toNumber(form.tax_rate) / 100,
        discount_rate: toNumber(form.discount_rate) / 100,
        remark: form.remark || undefined,
      }),
    onSuccess: (res) => {
      invalidateOrders();
      if (res.success) {
        setCreateModalOpen(false);
        setCreateForm(emptyCreateForm());
        pushToast('success', t('erp.purchase_order.toast.created'));
      } else {
        pushToast('error', res.message || t('erp.purchase_order.toast.create_failed'));
      }
    },
    onError: (err) => {
      invalidateOrders();
      pushToast(
        'error',
        t('erp.purchase_order.toast.create_failed') +
          (err instanceof Error && err.message ? `: ${err.message}` : '')
      );
    },
  });

  const updateMutation = useMutation({
    mutationFn: (payload: { id: string; form: EditFormState }) =>
      erpApi.purchaseOrders.update(payload.id, {
        supplier_id: payload.form.supplier_id || undefined,
        delivery_date: toIsoOrUndefined(payload.form.delivery_date),
        remark: payload.form.remark,
      }),
    onSuccess: (res) => {
      invalidateOrders();
      if (res.success && res.data) {
        pushToast('success', t('erp.purchase_order.toast.updated'));
        setEditingOrder(null);
        setSelectedOrder(null);
      } else {
        pushToast('error', res.message || t('erp.purchase_order.toast.update_failed'));
      }
    },
    onError: (err) => {
      invalidateOrders();
      pushToast(
        'error',
        t('erp.purchase_order.toast.update_failed') +
          (err instanceof Error && err.message ? `: ${err.message}` : '')
      );
    },
  });

  const approveMutation = useMutation({
    mutationFn: (id: string) => erpApi.purchaseOrders.approve(id),
    onSuccess: (res) => {
      invalidateOrders();
      if (res.success) {
        pushToast('success', t('erp.purchase_order.toast.approved'));
        setSelectedOrder(null);
      } else {
        pushToast('error', res.message || t('erp.purchase_order.toast.approve_failed'));
      }
    },
    onError: (err) => {
      invalidateOrders();
      pushToast(
        'error',
        t('erp.purchase_order.toast.approve_failed') +
          (err instanceof Error && err.message ? `: ${err.message}` : '')
      );
    },
  });

  const cancelMutation = useMutation({
    mutationFn: (id: string) => erpApi.purchaseOrders.cancel(id),
    onSuccess: (res) => {
      invalidateOrders();
      if (res.success) {
        pushToast('success', t('erp.purchase_order.toast.cancelled'));
        setSelectedOrder(null);
      } else {
        pushToast('error', res.message || t('erp.purchase_order.toast.cancel_failed'));
      }
    },
    onError: (err) => {
      invalidateOrders();
      pushToast(
        'error',
        t('erp.purchase_order.toast.cancel_failed') +
          (err instanceof Error && err.message ? `: ${err.message}` : '')
      );
    },
  });

  const deleteMutation = useMutation({
    mutationFn: (id: string) => erpApi.purchaseOrders.delete(id),
    onSuccess: () => {
      invalidateOrders();
      pushToast('success', t('erp.purchase_order.toast.deleted'));
    },
    onError: (err) => {
      invalidateOrders();
      pushToast(
        'error',
        t('erp.purchase_order.toast.delete_failed') +
          (err instanceof Error && err.message ? `: ${err.message}` : '')
      );
    },
  });

  const orders = data ?? [];

  // 筛选（状态页签 + 关键字）
  const filteredOrders = useMemo(() => {
    let result = orders;
    if (activeTab !== 'all') {
      result = result.filter((o) => o.status === activeTab);
    }
    if (debouncedSearch) {
      const query = debouncedSearch.toLowerCase();
      result = result.filter(
        (o) =>
          o.order_no.toLowerCase().includes(query) || o.supplier_name.toLowerCase().includes(query)
      );
    }
    return result;
  }, [orders, activeTab, debouncedSearch]);

  // 分页数据计算
  const totalPages = Math.max(1, Math.ceil(filteredOrders.length / pageSize));
  const pagedOrders = filteredOrders.slice((currentPage - 1) * pageSize, currentPage * pageSize);

  // 筛选变化时重置页码
  useEffect(() => {
    setCurrentPage(1);
  }, [activeTab, debouncedSearch]);

  // 统计
  const stats = useMemo(() => {
    const totalAmount = orders.reduce((sum, o) => sum + o.total_amount, 0);
    return {
      total: orders.length,
      pending: orders.filter((o) => o.status === 'pending').length,
      totalAmount,
      approved: orders.filter((o) => o.status === 'approved').length,
    };
  }, [orders]);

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

  const formatAmount = (amount: number) => `¥ ${amount.toLocaleString()}`;

  const openEditModal = (row: PurchaseOrderRow) => {
    setEditingOrder(row);
    setEditForm({
      supplier_id: row.supplier_id,
      delivery_date: row.delivery_date ? row.delivery_date.slice(0, 10) : '',
      remark: row.remark ?? '',
    });
  };

  const columns: DataTableColumn<PurchaseOrderRow>[] = [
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
      key: 'supplier_name',
      header: t('erp.purchase_order.column.supplier'),
      render: (row) => (
        <div className={styles.il6}>
          <div style={avatarCircle}>{row.supplier_name.charAt(0) || '?'}</div>
          <span className={styles.il7}>{row.supplier_name}</span>
        </div>
      ),
    },
    {
      key: 'status',
      header: t('erp.purchase_order.column.status'),
      render: (row) => (
        <Badge variant={statusConfig[row.status].variant}>{statusConfig[row.status].label}</Badge>
      ),
    },
    {
      key: 'total_amount',
      header: t('erp.purchase_order.column.amount'),
      render: (row) => <span className={styles.il8}>{formatAmount(row.total_amount)}</span>,
    },
    {
      key: 'payable_amount',
      header: t('erp.purchase_order.column.payable_amount'),
      render: (row) => <span className={styles.il8}>{formatAmount(row.payable_amount)}</span>,
    },
    {
      key: 'delivery_date',
      header: t('erp.purchase_order.column.expected_date'),
      sortable: true,
      render: (row) => (
        <span className={styles.il9}>
          {row.delivery_date ? formatDateTime(row.delivery_date) : '—'}
        </span>
      ),
    },
    {
      key: 'actions',
      header: t('erp.purchase_order.column.actions'),
      align: 'right',
      width: 220,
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
            onClick={() => openEditModal(row)}
          >
            {t('erp.purchase_order.action.edit')}
          </Button>
          <Button
            size='sm'
            variant='ghost'
            leftIcon={<Trash2 size={14} />}
            onClick={() => deleteMutation.mutate(row.id)}
            className={styles.il11}
          >
            {t('erp.purchase_order.action.delete')}
          </Button>
        </div>
      ),
    },
  ];

  const createFormValid =
    createForm.supplier_id !== '' &&
    createForm.total_amount !== '' &&
    toNumber(createForm.total_amount) > 0 &&
    toNumber(createForm.tax_rate) >= 0 &&
    toNumber(createForm.tax_rate) <= 100 &&
    toNumber(createForm.discount_rate) >= 0 &&
    toNumber(createForm.discount_rate) <= 100;

  return (
    <>
      <ListPageTemplate<PurchaseOrderRow>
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
                onClick={() => refetch()}
              >
                {t('erp.purchase_order.button.refresh')}
              </Button>
              <Button
                variant='primary'
                leftIcon={<Plus size={16} />}
                onClick={() => setCreateModalOpen(true)}
              >
                {t('erp.purchase_order.button.create')}
              </Button>
            </div>
          </>
        }
        columns={columns}
        data={pagedOrders}
        rowKey='id'
        loading={isLoading}
        error={error ? (error as Error).message : null}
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
              loading={isLoading}
              label={t('erp.purchase_order.stat.total')}
              value={stats.total}
              icon={FileText}
              accent='amber'
            />
            <StatTile
              loading={isLoading}
              label={t('erp.purchase_order.stat.pending_approval')}
              value={stats.pending}
              icon={Clock}
              accent='warning'
            />
            <StatTile
              loading={isLoading}
              label={t('erp.purchase_order.stat.total_amount')}
              value={formatAmount(stats.totalAmount)}
              icon={DollarSign}
              accent='cyan'
            />
            <StatTile
              loading={isLoading}
              label={t('erp.purchase_order.stat.approved')}
              value={stats.approved}
              icon={CheckCircle}
              accent='success'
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
            totalItems={filteredOrders.length}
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
            {/* 状态卡片 */}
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

            {/* 基本信息 */}
            <Card title={t('erp.purchase_order.drawer.basic_info')}>
              <div className={styles.il21}>
                <InfoItem
                  label={t('erp.purchase_order.drawer.supplier_name')}
                  value={selectedOrder.supplier_name}
                />
                <InfoItem
                  label={t('erp.purchase_order.drawer.order_date')}
                  value={formatDateTime(selectedOrder.order_date)}
                />
                <InfoItem
                  label={t('erp.purchase_order.drawer.delivery_date')}
                  value={
                    selectedOrder.delivery_date ? formatDateTime(selectedOrder.delivery_date) : '—'
                  }
                />
                <InfoItem
                  label={t('erp.purchase_order.drawer.amount')}
                  value={formatAmount(selectedOrder.total_amount)}
                />
                <InfoItem
                  label={t('erp.purchase_order.drawer.payable_amount')}
                  value={formatAmount(selectedOrder.payable_amount)}
                />
                <InfoItem
                  label={t('erp.purchase_order.drawer.created_at')}
                  value={formatDateTime(selectedOrder.created_at)}
                />
              </div>
            </Card>

            {/* 备注 */}
            {selectedOrder.remark && (
              <Card title={t('erp.purchase_order.drawer.remark')}>
                <p className={styles.il22}>{selectedOrder.remark}</p>
              </Card>
            )}

            {/* 操作按钮：后端状态机只有 pending / approved / cancelled */}
            {selectedOrder.status === 'pending' && (
              <div className={styles.il23}>
                <Button
                  variant='ghost'
                  leftIcon={<XCircle size={16} />}
                  onClick={() => cancelMutation.mutate(selectedOrder.id)}
                  disabled={cancelMutation.isPending}
                  className={styles.il24}
                >
                  {t('erp.purchase_order.action.cancel_order')}
                </Button>
                <Button
                  variant='primary'
                  leftIcon={<CheckCircle size={16} />}
                  onClick={() => approveMutation.mutate(selectedOrder.id)}
                  disabled={approveMutation.isPending}
                >
                  {t('erp.purchase_order.action.approve')}
                </Button>
              </div>
            )}
            {selectedOrder.status === 'approved' && (
              <div className={styles.il25}>
                <Button
                  variant='ghost'
                  leftIcon={<XCircle size={16} />}
                  onClick={() => cancelMutation.mutate(selectedOrder.id)}
                  disabled={cancelMutation.isPending}
                >
                  {t('erp.purchase_order.action.cancel_order')}
                </Button>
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
              onClick={() => createMutation.mutate(createForm)}
              disabled={!createFormValid || createMutation.isPending}
            >
              {createMutation.isPending
                ? t('erp.purchase_order.modal.creating')
                : t('erp.purchase_order.modal.create')}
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
                value={createForm.supplier_id}
                placeholder={
                  supplierOptions.length > 0
                    ? t('erp.purchase_order.form.supplier_placeholder')
                    : t('erp.purchase_order.form.supplier_empty')
                }
                options={supplierOptions}
                onChange={(e) => setCreateForm((f) => ({ ...f, supplier_id: e.target.value }))}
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
                value={createForm.order_date}
                onChange={(e) => setCreateForm((f) => ({ ...f, order_date: e.target.value }))}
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
                value={createForm.delivery_date}
                onChange={(e) => setCreateForm((f) => ({ ...f, delivery_date: e.target.value }))}
              />
            </div>
            <div>
              <label
                htmlFor='po-total-amount'
                className={styles.il33}
              >
                {t('erp.purchase_order.form.total_amount')} <span className={styles.il30}>*</span>
              </label>
              <Input
                id='po-total-amount'
                type='number'
                min={0}
                step='0.01'
                placeholder='0.00'
                value={createForm.total_amount}
                onChange={(e) => setCreateForm((f) => ({ ...f, total_amount: e.target.value }))}
              />
            </div>
            <div>
              <label
                htmlFor='po-tax-rate'
                className={styles.il34}
              >
                {t('erp.purchase_order.form.tax_rate')}
              </label>
              <Input
                id='po-tax-rate'
                type='number'
                min={0}
                max={100}
                step='0.01'
                value={createForm.tax_rate}
                onChange={(e) => setCreateForm((f) => ({ ...f, tax_rate: e.target.value }))}
              />
            </div>
            <div>
              <label
                htmlFor='po-discount-rate'
                className={styles.il35}
              >
                {t('erp.purchase_order.form.discount_rate')}
              </label>
              <Input
                id='po-discount-rate'
                type='number'
                min={0}
                max={100}
                step='0.01'
                value={createForm.discount_rate}
                onChange={(e) => setCreateForm((f) => ({ ...f, discount_rate: e.target.value }))}
              />
            </div>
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
              value={createForm.remark}
              onChange={(e) => setCreateForm((f) => ({ ...f, remark: e.target.value }))}
            />
          </div>
        </div>
      </Modal>

      {/* 编辑采购订单弹窗：仅供应商、到货日期、备注可改（后端契约） */}
      <Modal
        open={editingOrder !== null}
        onClose={() => setEditingOrder(null)}
        title={t('erp.purchase_order.modal.edit_title')}
        size='lg'
        footer={
          <>
            <Button
              variant='ghost'
              onClick={() => setEditingOrder(null)}
            >
              {t('erp.purchase_order.button.cancel')}
            </Button>
            <Button
              variant='primary'
              onClick={() =>
                editingOrder && updateMutation.mutate({ id: editingOrder.id, form: editForm })
              }
              disabled={updateMutation.isPending}
            >
              {updateMutation.isPending
                ? t('erp.purchase_order.modal.saving')
                : t('erp.purchase_order.modal.save')}
            </Button>
          </>
        }
      >
        <div className={styles.il27}>
          <div className={styles.il28}>
            <div>
              <label
                htmlFor='po-edit-supplier'
                className={styles.il29}
              >
                {t('erp.purchase_order.form.supplier')}
              </label>
              <Select
                id='po-edit-supplier'
                value={editForm.supplier_id}
                options={supplierOptions}
                onChange={(e) => setEditForm((f) => ({ ...f, supplier_id: e.target.value }))}
              />
            </div>
            <div>
              <label
                htmlFor='po-edit-delivery'
                className={styles.il31}
              >
                {t('erp.purchase_order.form.delivery_date')}
              </label>
              <Input
                id='po-edit-delivery'
                type='date'
                value={editForm.delivery_date}
                onChange={(e) => setEditForm((f) => ({ ...f, delivery_date: e.target.value }))}
              />
            </div>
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
      </Modal>

      <ToastContainer
        toasts={toasts}
        onDismiss={(id) => setToasts((prev) => prev.filter((item) => item.id !== id))}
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
