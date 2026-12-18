import React, { useState, useEffect, useMemo } from 'react';
import styles from './WmsStocktakePage.module.css';
import { useTranslation } from 'react-i18next';
import { useQuery, useMutation, useQueryClient } from '@tanstack/react-query';
import {
  Plus,
  Search,
  RefreshCw,
  Eye,
  Edit2,
  Trash2,
  ClipboardList,
  Clock,
  CheckCircle,
  AlertTriangle,
  Play,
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
  Tag,
  ToastContainer,
} from '@/components/ui';
import type { DataTableColumn, Toast } from '@/components/ui';
import { formatDateTime } from '@/utils/format';
import { WMS_PATHS } from '@/module-configs/wms/config';
import { stockTakeApi } from '@/api/wms/stocktake';
import type { PaginationParams } from '@/api/client';
import type { StockTake as ApiStockTake, CreateStockTakeRequest } from '@/api/wms/types';
import { warehouseApi } from '@/api/wms/warehouse';

import '@/theme/redesign-tokens.css';
import '@/theme/redesign-global.css';

const QUERY_KEY = ['wms', 'stocktake'];

// 详情/卡片重复样式（等价抽取，值不变）
const detailLabel: React.CSSProperties = {
  fontSize: 'var(--text-xs)',
  color: 'var(--text-secondary)',
};
const detailValue: React.CSSProperties = {
  fontSize: 'var(--text-sm)',
  fontWeight: 'var(--font-medium)',
};
const rowGap2: React.CSSProperties = { display: 'flex', gap: 'var(--space-2)' };
const colGap4: React.CSSProperties = {
  display: 'flex',
  flexDirection: 'column',
  gap: 'var(--space-4)',
};
const sectionTitle: React.CSSProperties = {
  display: 'block',
  marginBottom: 4,
  fontSize: 13,
  fontWeight: 500,
};

interface StocktakeOrder {
  id: string;
  order_no: string;
  title: string;
  warehouse: string;
  status: 'draft' | 'in_progress' | 'completed' | 'cancelled';
  type: 'full' | 'partial' | 'cycle';
  total_items: number;
  counted_items: number;
  discrepancy_items: number;
  creator: string;
  start_date: string;
  end_date?: string;
  created_at: string;
  remark?: string;
}

type StocktakeTab = 'all' | 'draft' | 'in_progress' | 'completed';

const STOCKTAKE_STATUSES: StocktakeOrder['status'][] = [
  'draft',
  'in_progress',
  'completed',
  'cancelled',
];
const STOCKTAKE_TYPES: StocktakeOrder['type'][] = ['full', 'partial', 'cycle'];

const asStatus = (raw?: string): StocktakeOrder['status'] =>
  (STOCKTAKE_STATUSES as string[]).includes(raw ?? '')
    ? (raw as StocktakeOrder['status'])
    : 'draft';

const asType = (raw?: string): StocktakeOrder['type'] =>
  (STOCKTAKE_TYPES as string[]).includes(raw ?? '') ? (raw as StocktakeOrder['type']) : 'full';

/**
 * `GET /wms/stock-takes` 的元素 → 页面行。
 *
 * 只取后端真实返回的字段：单号 = `stock_take_number`、类型 = `stock_take_type`、
 * 仓库 = `warehouse_name`、日期 = `planned_date` / `actual_date`。
 * 此前这里会按数组下标编一个 `ST2026xxxxx` 单号、用 `new Date()` 顶替 `created_at`，
 * 并在 `order_no` / `created_at` 缺失时静默造假，已删除。
 */
export const mapStockTake = (r: ApiStockTake): StocktakeOrder => ({
  id: r.id,
  order_no: r.stock_take_number || '-',
  title: r.warehouse_name || '-',
  warehouse: r.warehouse_name || '-',
  status: asStatus(r.status),
  type: asType(r.stock_take_type),
  total_items: r.total_items ?? 0,
  counted_items: r.counted_items ?? 0,
  discrepancy_items: r.discrepancy_items ?? 0,
  creator: r.location_name || '-',
  start_date: r.actual_date || r.planned_date || '-',
  end_date: r.actual_date || '-',
  created_at: r.created_at || '',
  remark: r.remarks || '',
});

const buildStatusConfig = (t: (k: string) => string) => ({
  draft: {
    label: t('wms.stocktake_page.status_draft'),
    variant: 'default' as const,
    icon: ClipboardList,
  },
  in_progress: {
    label: t('wms.stocktake_page.status_in_progress'),
    variant: 'info' as const,
    icon: Clock,
  },
  completed: {
    label: t('wms.stocktake_page.status_completed'),
    variant: 'success' as const,
    icon: CheckCircle,
  },
  cancelled: {
    label: t('wms.stocktake_page.status_cancelled'),
    variant: 'default' as const,
    icon: AlertTriangle,
  },
});

const buildTypeConfig = (t: (k: string) => string) => ({
  full: { label: t('wms.stocktake_page.type_full'), variant: 'cyan' as const },
  partial: { label: t('wms.stocktake_page.type_partial'), variant: 'info' as const },
  cycle: { label: t('wms.stocktake_page.type_cycle'), variant: 'default' as const },
});

const WmsStocktakePage: React.FC = () => {
  const { t } = useTranslation();
  const queryClient = useQueryClient();
  const statusConfig = useMemo(() => buildStatusConfig(t), [t]);
  const typeConfig = useMemo(() => buildTypeConfig(t), [t]);

  const [activeTab, setActiveTab] = useState<StocktakeTab>('all');
  const [searchQuery, setSearchQuery] = useState('');
  const [debouncedSearch, setDebouncedSearch] = useState('');
  const [warehouseFilter, setWarehouseFilter] = useState<string>('all');
  const [currentPage, setCurrentPage] = useState(1);
  const [pageSize, setPageSize] = useState(10);

  const [detailDrawerOpen, setDetailDrawerOpen] = useState(false);
  const [selectedOrder, setSelectedOrder] = useState<StocktakeOrder | null>(null);
  const [createModalOpen, setCreateModalOpen] = useState(false);
  const [deleteTarget, setDeleteTarget] = useState<StocktakeOrder | null>(null);
  const [toasts, setToasts] = useState<Toast[]>([]);

  // 新建/编辑表单（受控）：单号、仓库、类型、备注
  const [formNumber, setFormNumber] = useState('');
  const [formWarehouseId, setFormWarehouseId] = useState('');
  const [formType, setFormType] = useState<'full' | 'partial' | 'cycle'>('full');
  const [formRemarks, setFormRemarks] = useState('');

  const openCreateModal = (order: StocktakeOrder | null) => {
    setSelectedOrder(order);
    if (order) {
      setFormNumber(order.order_no === '-' ? '' : order.order_no);
      setFormWarehouseId('');
      setFormType(order.type);
      setFormRemarks(order.remark ?? '');
    } else {
      const now = new Date();
      const stamp = `${now.getFullYear()}${String(now.getMonth() + 1).padStart(2, '0')}${String(
        now.getDate()
      ).padStart(2, '0')}`;
      setFormNumber(
        `PD${stamp}${String(now.getHours()).padStart(2, '0')}${String(now.getMinutes()).padStart(
          2,
          '0'
        )}`
      );
      setFormWarehouseId('');
      setFormType('full');
      setFormRemarks('');
    }
    setCreateModalOpen(true);
  };

  const submitForm = () => {
    if (selectedOrder) {
      updateMutation.mutate({ id: selectedOrder.id, remarks: formRemarks });
      return;
    }
    const number = formNumber.trim();
    if (!number) {
      pushToast('error', t('wms.stocktake_page.validation_number_required'));
      return;
    }
    if (!formWarehouseId) {
      pushToast('error', t('wms.stocktake_page.validation_warehouse_required'));
      return;
    }
    const payload: CreateStockTakeRequest = {
      stock_take_number: number,
      stock_take_type: formType,
      warehouse_id: formWarehouseId,
    };
    if (formRemarks.trim()) {
      payload.remarks = formRemarks.trim();
    }
    createMutation.mutate(payload);
  };

  useEffect(() => {
    const timer = setTimeout(() => setDebouncedSearch(searchQuery.trim()), 300);
    return () => clearTimeout(timer);
  }, [searchQuery]);

  const { data, isLoading, error, refetch } = useQuery({
    queryKey: [...QUERY_KEY, currentPage, pageSize, debouncedSearch, warehouseFilter, activeTab],
    queryFn: async () => {
      // 后端契约：page / page_size / search / warehouse_id，返回 { stock_takes, total, page, page_size }
      const params: PaginationParams & { warehouse_id?: string; status?: string } = {
        page: currentPage,
        page_size: pageSize,
      };
      if (activeTab !== 'all') {
        params.status = activeTab;
      }
      if (debouncedSearch) {
        params.search = debouncedSearch;
      }
      if (warehouseFilter !== 'all') {
        params.warehouse_id = warehouseFilter;
      }
      try {
        const res = await stockTakeApi.list(params);
        const payload = res.data as { stock_takes?: ApiStockTake[]; total?: number } | undefined;
        return {
          orders: (payload?.stock_takes ?? []).map(mapStockTake),
          total: payload?.total ?? 0,
        };
      } catch (e) {
        const detail = e instanceof Error && e.message ? `: ${e.message}` : '';
        throw new Error(t('wms.stocktake_page.error_load') + detail);
      }
    },
  });

  const orders = data?.orders || [];

  const pushToast = (type: Toast['variant'], message: string) => {
    const id = Date.now().toString();
    setToasts((prev) => [...prev, { id, variant: type, message }]);
    setTimeout(() => setToasts((prev) => prev.filter((t) => t.id !== id)), 3000);
  };

  const deleteMutation = useMutation({
    mutationFn: async (id: string) => {
      await stockTakeApi.delete(id);
      return id;
    },
    onSuccess: () => {
      queryClient.invalidateQueries({ queryKey: QUERY_KEY });
      setDeleteTarget(null);
      pushToast('success', t('wms.stocktake_page.toast_delete_success'));
    },
    onError: () => {
      pushToast('error', t('wms.stocktake_page.toast_delete_error'));
    },
  });

  const warehousesQuery = useQuery({
    queryKey: [...QUERY_KEY, 'warehouses'],
    queryFn: async () => {
      const res = await warehouseApi.list({ page: 1, page_size: 200 });
      return (res.data?.items ?? []).map((w) => ({ id: w.id, name: w.name }));
    },
  });
  const warehouses = warehousesQuery.data ?? [];

  const createMutation = useMutation({
    mutationFn: async (payload: CreateStockTakeRequest) => {
      await stockTakeApi.create(payload);
    },
    onSuccess: () => {
      queryClient.invalidateQueries({ queryKey: QUERY_KEY });
      setCreateModalOpen(false);
      pushToast('success', t('wms.stocktake_page.toast_create_success'));
    },
    onError: () => {
      pushToast('error', t('wms.stocktake_page.toast_create_error'));
    },
  });

  const updateMutation = useMutation({
    mutationFn: async ({ id, remarks }: { id: string; remarks: string }) => {
      // 状态流转走 /start、/complete 等专用接口；PUT 只更新仓库/位置/备注
      await stockTakeApi.update(id, { remarks });
      return { id, remarks };
    },
    onSuccess: () => {
      queryClient.invalidateQueries({ queryKey: QUERY_KEY });
      setCreateModalOpen(false);
      pushToast('success', t('wms.stocktake_page.toast_update_success'));
    },
    onError: () => {
      pushToast('error', t('wms.stocktake_page.toast_update_error'));
    },
  });

  // 服务端分页：直接使用 API 返回的数据，不再本地筛选和分页
  const filteredOrders = orders;
  const totalItems = data?.total || 0;
  const totalPages = Math.max(1, Math.ceil(totalItems / pageSize));
  const pagedOrders = filteredOrders;

  useEffect(() => {
    setCurrentPage(1);
  }, [activeTab, warehouseFilter, debouncedSearch]);

  const stats = useMemo(() => {
    return {
      total: orders.length,
      inProgress: orders.filter((o) => o.status === 'in_progress').length,
      completed: orders.filter((o) => o.status === 'completed').length,
      discrepancy: orders.reduce((sum, o) => sum + o.discrepancy_items, 0),
    };
  }, [orders]);

  const tabsConfig = useMemo(
    () => [
      { id: 'all', label: t('wms.stocktake_page.tab_all') },
      {
        id: 'draft',
        label: t('wms.stocktake_page.status_draft'),
        badge: orders.filter((o) => o.status === 'draft').length,
      },
      {
        id: 'in_progress',
        label: t('wms.stocktake_page.status_in_progress'),
        badge: stats.inProgress,
      },
      { id: 'completed', label: t('wms.stocktake_page.status_completed'), badge: stats.completed },
    ],
    [stats, orders, t]
  );

  const columns: DataTableColumn<StocktakeOrder>[] = useMemo(
    () => [
      {
        key: 'order_no',
        header: t('wms.stocktake_page.col_order_no'),
        sortable: true,
        render: (row) => <span className={styles.il1}>{row.order_no}</span>,
      },
      {
        key: 'title',
        header: t('wms.stocktake_page.col_title'),
        render: (row) => (
          <div>
            <div className={styles.il2}>{row.title}</div>
            <div className={styles.il3}>{row.creator}</div>
          </div>
        ),
      },
      {
        key: 'warehouse',
        header: t('wms.stocktake_page.col_warehouse'),
        render: (row) => <Tag variant='default'>{row.warehouse}</Tag>,
      },
      {
        key: 'type',
        header: t('wms.stocktake_page.col_type'),
        align: 'center',
        render: (row) => {
          const config = typeConfig[row.type] || typeConfig.partial;
          return <Badge variant={config.variant}>{config.label}</Badge>;
        },
      },
      {
        key: 'progress',
        header: t('wms.stocktake_page.col_progress'),
        render: (row) => {
          const progress =
            row.total_items > 0 ? Math.round((row.counted_items / row.total_items) * 100) : 0;
          return (
            <div className={styles.il4}>
              <div className={styles.il5}>
                <span>
                  {row.counted_items}/{row.total_items}
                </span>
                <span>{progress}%</span>
              </div>
              <div className={styles.il6}>
                <div
                  style={{
                    width: `${progress}%`,
                    height: '100%',
                    backgroundColor: 'var(--accent-primary)',
                  }}
                />
              </div>
            </div>
          );
        },
      },
      {
        key: 'discrepancy_items',
        header: t('wms.stocktake_page.col_discrepancy'),
        align: 'center',
        render: (row) =>
          row.discrepancy_items > 0 ? (
            <Badge variant='warning'>
              {t('wms.stocktake_page.items_unit', { count: row.discrepancy_items })}
            </Badge>
          ) : (
            <span className={styles.il7}>0</span>
          ),
      },
      {
        key: 'start_date',
        header: t('wms.stocktake_page.col_start_date'),
        sortable: true,
      },
      {
        key: 'status',
        header: t('wms.stocktake_page.col_status'),
        align: 'center',
        render: (row) => {
          const config = statusConfig[row.status] || statusConfig.draft;
          return <Badge variant={config.variant}>{config.label}</Badge>;
        },
      },
      {
        key: 'actions',
        header: t('wms.stocktake_page.col_actions'),
        align: 'right',
        render: (row) => (
          <div className={styles.il8}>
            <Button
              variant='ghost'
              size='sm'
              leftIcon={<Eye size={14} />}
              onClick={() => {
                setSelectedOrder(row);
                setDetailDrawerOpen(true);
              }}
            >
              {t('wms.stocktake_page.action_detail')}
            </Button>
            {row.status === 'draft' && (
              <Button
                variant='ghost'
                size='sm'
                leftIcon={<Play size={14} />}
                onClick={() => pushToast('info', t('wms.stocktake_page.toast_start_dev'))}
              >
                {t('wms.stocktake_page.action_start')}
              </Button>
            )}
            <Button
              variant='ghost'
              size='sm'
              leftIcon={<Edit2 size={14} />}
              onClick={() => openCreateModal(row)}
            >
              {t('wms.stocktake_page.action_edit')}
            </Button>
            <Button
              variant='ghost'
              size='sm'
              leftIcon={<Trash2 size={14} />}
              onClick={() => setDeleteTarget(row)}
            >
              {t('wms.stocktake_page.action_delete')}
            </Button>
          </div>
        ),
      },
    ],
    [setSelectedOrder, setDetailDrawerOpen, setCreateModalOpen, setDeleteTarget, t]
  );

  return (
    <>
      <ListPageTemplate<StocktakeOrder>
        header={{
          title: t('wms.stocktake_page.title'),
          subtitle: t('wms.stocktake_page.subtitle'),
          breadcrumbs: [
            { label: t('wms.stocktake_page.breadcrumb_home'), href: '/dashboard' },
            { label: t('wms.stocktake_page.breadcrumb_warehouse'), href: WMS_PATHS.root },
            { label: t('wms.stocktake_page.title') },
          ],
        }}
        toolbar={
          <>
            <div className={styles.il9}>
              <Input
                placeholder={t('wms.stocktake_page.search_placeholder')}
                value={searchQuery}
                onChange={(e) => setSearchQuery(e.target.value)}
                leftIcon={<Search size={16} />}
                className={styles.il10}
              />
              <Select
                value={warehouseFilter}
                onChange={(e) => setWarehouseFilter(e.target.value)}
                options={[
                  { value: 'all', label: t('wms.stocktake_page.filter_all_warehouse') },
                  ...warehouses.map((w) => ({ value: w.id, label: w.name })),
                ]}
                className={styles.il11}
              />
            </div>
            <div style={rowGap2}>
              <Button
                variant='ghost'
                leftIcon={<RefreshCw size={16} />}
                onClick={() => refetch()}
              >
                {t('wms.stocktake_page.action_refresh')}
              </Button>
              <Button
                variant='primary'
                leftIcon={<Plus size={16} />}
                onClick={() => openCreateModal(null)}
              >
                {t('wms.stocktake_page.action_new')}
              </Button>
            </div>
          </>
        }
        columns={columns}
        data={pagedOrders}
        rowKey='id'
        loading={isLoading}
        error={error ? (error as Error).message : null}
        emptyTitle={t('wms.stocktake_page.empty_title')}
        emptyDescription={t('wms.stocktake_page.empty_description')}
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
              label={t('wms.stocktake_page.stat_total')}
              value={stats.total}
              icon={ClipboardList}
              accent='cyan'
            />
            <StatTile
              loading={isLoading}
              label={t('wms.stocktake_page.status_in_progress')}
              value={stats.inProgress}
              icon={Clock}
              accent='warning'
            />
            <StatTile
              loading={isLoading}
              label={t('wms.stocktake_page.status_completed')}
              value={stats.completed}
              icon={CheckCircle}
              accent='success'
            />
            <StatTile
              loading={isLoading}
              label={t('wms.stocktake_page.stat_discrepancy')}
              value={stats.discrepancy}
              icon={AlertTriangle}
              accent='amber'
            />
          </div>
        }
      >
        <Tabs
          tabs={tabsConfig}
          activeTab={activeTab}
          onChange={(id) => setActiveTab(id as StocktakeTab)}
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

      {/* 盘点单详情抽屉 */}
      <Drawer
        open={detailDrawerOpen}
        onClose={() => {
          setDetailDrawerOpen(false);
          setSelectedOrder(null);
        }}
        title={t('wms.stocktake_page.drawer_title')}
        size='lg'
      >
        {selectedOrder && (
          <div style={colGap4}>
            <Card>
              <div className={styles.il13}>
                <div>
                  <div style={detailLabel}>{selectedOrder.order_no}</div>
                  <div className={styles.il14}>{selectedOrder.title}</div>
                </div>
                <div style={rowGap2}>
                  <Badge variant={typeConfig[selectedOrder.type]?.variant || 'default'}>
                    {typeConfig[selectedOrder.type]?.label ||
                      t('wms.stocktake_page.status_unknown')}
                  </Badge>
                  <Badge variant={statusConfig[selectedOrder.status]?.variant || 'default'}>
                    {statusConfig[selectedOrder.status]?.label ||
                      t('wms.stocktake_page.status_unknown')}
                  </Badge>
                </div>
              </div>
            </Card>

            <Card title={t('wms.stocktake_page.section_progress')}>
              <div className={styles.il15}>
                <div className={styles.il16}>
                  <span>
                    {t('wms.stocktake_page.progress_counted', {
                      counted: selectedOrder.counted_items,
                      total: selectedOrder.total_items,
                    })}
                  </span>
                  <span className={styles.il17}>
                    {selectedOrder.total_items > 0
                      ? Math.round((selectedOrder.counted_items / selectedOrder.total_items) * 100)
                      : 0}
                    %
                  </span>
                </div>
                <div className={styles.il18}>
                  <div
                    style={{
                      width: `${
                        selectedOrder.total_items > 0
                          ? (selectedOrder.counted_items / selectedOrder.total_items) * 100
                          : 0
                      }%`,
                      height: '100%',
                      backgroundColor: 'var(--accent-primary)',
                    }}
                  />
                </div>
              </div>
            </Card>

            <Card title={t('wms.stocktake_page.section_basic_info')}>
              <div className={styles.il19}>
                <div>
                  <div style={detailLabel}>{t('wms.stocktake_page.col_warehouse')}</div>
                  <div style={detailValue}>{selectedOrder.warehouse}</div>
                </div>
                <div>
                  <div style={detailLabel}>{t('wms.stocktake_page.label_creator')}</div>
                  <div style={detailValue}>{selectedOrder.creator}</div>
                </div>
                <div>
                  <div style={detailLabel}>{t('wms.stocktake_page.col_start_date')}</div>
                  <div className={styles.il20}>{selectedOrder.start_date}</div>
                </div>
                <div>
                  <div style={detailLabel}>{t('wms.stocktake_page.label_finish_date')}</div>
                  <div className={styles.il21}>{selectedOrder.end_date || '-'}</div>
                </div>
                <div>
                  <div style={detailLabel}>{t('wms.stocktake_page.label_discrepancy_count')}</div>
                  <div className={styles.il22}>
                    {t('wms.stocktake_page.items_unit', { count: selectedOrder.discrepancy_items })}
                  </div>
                </div>
                <div>
                  <div style={detailLabel}>{t('wms.stocktake_page.label_created_at')}</div>
                  <div className={styles.il23}>{formatDateTime(selectedOrder.created_at)}</div>
                </div>
              </div>
            </Card>
          </div>
        )}
      </Drawer>

      {/* 新建/编辑盘点单弹窗 */}
      <Modal
        open={createModalOpen}
        onClose={() => setCreateModalOpen(false)}
        title={
          selectedOrder
            ? t('wms.stocktake_page.modal_edit_title')
            : t('wms.stocktake_page.action_new')
        }
        size='lg'
        footer={
          <>
            <Button
              variant='ghost'
              onClick={() => setCreateModalOpen(false)}
            >
              {t('wms.stocktake_page.button_cancel')}
            </Button>
            <Button
              variant='primary'
              loading={createMutation.isPending || updateMutation.isPending}
              onClick={submitForm}
            >
              {selectedOrder
                ? t('wms.stocktake_page.button_save')
                : t('wms.stocktake_page.button_create')}
            </Button>
          </>
        }
      >
        <div style={colGap4}>
          <div>
            <label
              htmlFor='field-1'
              style={sectionTitle}
            >
              {t('wms.stocktake_page.field_number')}
            </label>
            <Input
              id='field-1'
              placeholder={t('wms.stocktake_page.placeholder_number')}
              value={formNumber}
              onChange={(e) => setFormNumber(e.target.value)}
              disabled={Boolean(selectedOrder)}
            />
          </div>
          <div className={styles.il24}>
            <div>
              <label
                htmlFor='field-2'
                style={sectionTitle}
              >
                {t('wms.stocktake_page.field_warehouse')}
              </label>
              <Select
                id='field-2'
                value={formWarehouseId || ''}
                onChange={(e) => setFormWarehouseId(e.target.value)}
                disabled={Boolean(selectedOrder)}
                placeholder={t('wms.stocktake_page.placeholder_warehouse')}
                options={warehouses.map((w) => ({ value: w.id, label: w.name }))}
              />
            </div>
            <div>
              <label
                htmlFor='field-3'
                style={sectionTitle}
              >
                {t('wms.stocktake_page.field_type')}
              </label>
              <Select
                id='field-3'
                value={formType}
                onChange={(e) => setFormType(e.target.value as 'full' | 'partial' | 'cycle')}
                disabled={Boolean(selectedOrder)}
                options={[
                  { value: 'full', label: t('wms.stocktake_page.type_full') },
                  { value: 'partial', label: t('wms.stocktake_page.type_partial') },
                  { value: 'cycle', label: t('wms.stocktake_page.type_cycle') },
                ]}
              />
            </div>
          </div>
          <div>
            <label
              htmlFor='field-5'
              style={sectionTitle}
            >
              {t('wms.stocktake_page.field_remarks')}
            </label>
            <textarea
              id='field-5'
              style={{
                width: '100%',
                minHeight: 72,
                padding: 'var(--space-2)',
                borderRadius: 'var(--radius-md)',
                border: '1px solid var(--border-default)',
                background: 'var(--bg-surface, transparent)',
                color: 'inherit',
                fontFamily: 'inherit',
                fontSize: 'var(--text-sm)',
              }}
              rows={3}
              value={formRemarks}
              onChange={(e) => setFormRemarks(e.target.value)}
              placeholder={t('wms.stocktake_page.placeholder_remarks')}
            />
          </div>
        </div>
      </Modal>

      {/* 删除确认弹窗 */}
      <Modal
        open={!!deleteTarget}
        onClose={() => setDeleteTarget(null)}
        title={t('wms.stocktake_page.delete_modal_title')}
        size='sm'
        footer={
          <>
            <Button
              variant='ghost'
              onClick={() => setDeleteTarget(null)}
            >
              {t('wms.stocktake_page.button_cancel')}
            </Button>
            <Button
              variant='danger'
              loading={deleteMutation.isPending}
              onClick={() => deleteTarget && deleteMutation.mutate(deleteTarget.id)}
            >
              {t('wms.stocktake_page.button_confirm_delete')}
            </Button>
          </>
        }
      >
        <p className={styles.il25}>
          {t('wms.stocktake_page.delete_confirm_message', { order_no: deleteTarget?.order_no })}
        </p>
      </Modal>

      <ToastContainer
        toasts={toasts}
        onDismiss={(id) => setToasts((prev) => prev.filter((t) => t.id !== id))}
      />
    </>
  );
};

export default WmsStocktakePage;
