import React, { useEffect, useMemo, useRef, useState } from 'react';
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
  Play,
  XCircle,
  SlidersHorizontal,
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
import { formatDateTime } from '@/utils/format';
import { WMS_PATHS } from '@/module-configs/wms/config';
import { stockTakeApi } from '@/api/wms/stocktake';
import { warehouseApi } from '@/api/wms/warehouse';
import type { StockTake, StockTakeItem, CreateStockTakeRequest } from '@/api/wms/types';

import '@/theme/redesign-tokens.css';
import '@/theme/redesign-global.css';

const QUERY_KEY = ['wms', 'stocktake'];

type StockTakeStatus = 'planned' | 'in_progress' | 'completed' | 'cancelled';
type StatusTab = 'all' | StockTakeStatus;
type ActionKind = 'start' | 'complete' | 'cancel' | 'adjust' | 'delete';

interface FormState {
  stock_take_number: string;
  warehouse_id: string;
  remarks: string;
}

/** 后端以 200 + `success:false` 表达业务失败，必须显式判失败，否则界面会「假成功」。 */
const ensureSuccess = (res: { success?: boolean; message?: string } | undefined): void => {
  if (res && res.success === false) {
    throw new Error(res.message || 'request failed');
  }
};

/** 盘点单号建议值：ST-YYYYMMDD-HHmm（后端要求 stock_take_number 必填，允许人工改）。 */
const suggestStockTakeNumber = (): string => {
  const d = new Date();
  const p = (n: number) => String(n).padStart(2, '0');
  return `ST-${d.getFullYear()}${p(d.getMonth() + 1)}${p(d.getDate())}-${p(d.getHours())}${p(
    d.getMinutes()
  )}`;
};

const STATUS_BADGE: Record<StockTakeStatus, 'default' | 'info' | 'success' | 'warning'> = {
  planned: 'default',
  in_progress: 'info',
  completed: 'success',
  cancelled: 'warning',
};

const isStockTakeStatus = (value: string): value is StockTakeStatus =>
  value === 'planned' || value === 'in_progress' || value === 'completed' || value === 'cancelled';

const WmsStocktakePage: React.FC = () => {
  const { t } = useTranslation();
  const queryClient = useQueryClient();

  const [activeTab, setActiveTab] = useState<StatusTab>('all');
  const [searchQuery, setSearchQuery] = useState('');
  const [debouncedSearch, setDebouncedSearch] = useState('');
  const [warehouseFilter, setWarehouseFilter] = useState<string>('all');
  const [currentPage, setCurrentPage] = useState(1);
  const [pageSize, setPageSize] = useState(20);

  const [detailTarget, setDetailTarget] = useState<StockTake | null>(null);
  const detailEditable = detailTarget?.status === 'in_progress';
  const [formOpen, setFormOpen] = useState(false);
  const [editing, setEditing] = useState<StockTake | null>(null);
  const [form, setForm] = useState<FormState>({
    stock_take_number: '',
    warehouse_id: '',
    remarks: '',
  });
  const [formError, setFormError] = useState<string | null>(null);
  const [confirm, setConfirm] = useState<{ kind: ActionKind; row: StockTake } | null>(null);
  const [countDrafts, setCountDrafts] = useState<Record<string, string>>({});
  const [toasts, setToasts] = useState<Toast[]>([]);
  const toastSeq = useRef(0);

  const pushToast = (variant: Toast['variant'], message: string) => {
    toastSeq.current += 1;
    const id = `stocktake-toast-${toastSeq.current}`;
    setToasts((prev) => [...prev, { id, variant, message }]);
    setTimeout(() => setToasts((prev) => prev.filter((x) => x.id !== id)), 3000);
  };

  const failToast = (e: unknown, fallback: string) => {
    const detail = e instanceof Error && e.message ? `: ${e.message}` : '';
    pushToast('error', `${fallback}${detail}`);
  };

  useEffect(() => {
    const timer = setTimeout(() => setDebouncedSearch(searchQuery.trim()), 300);
    return () => clearTimeout(timer);
  }, [searchQuery]);

  useEffect(() => {
    setCurrentPage(1);
  }, [activeTab, warehouseFilter, debouncedSearch]);

  const warehousesQuery = useQuery({
    queryKey: [...QUERY_KEY, 'warehouses'],
    queryFn: async () => {
      const res = await warehouseApi.list({ page: 1, pageSize: 200, page_size: 200 });
      ensureSuccess(res);
      const payload = res.data as unknown as {
        items?: { id: string; name: string; code?: string }[];
        warehouses?: { id: string; name: string; code?: string }[];
      };
      return payload?.items ?? payload?.warehouses ?? [];
    },
    staleTime: 5 * 60 * 1000,
  });

  const listQuery = useQuery({
    queryKey: [
      ...QUERY_KEY,
      'list',
      currentPage,
      pageSize,
      debouncedSearch,
      activeTab,
      warehouseFilter,
    ],
    queryFn: async () => {
      const res = await stockTakeApi.list({
        page: currentPage,
        page_size: pageSize,
        search: debouncedSearch || undefined,
        status: activeTab === 'all' ? undefined : activeTab,
        warehouse_id: warehouseFilter === 'all' ? undefined : warehouseFilter,
      });
      ensureSuccess(res);
      return { rows: res.data?.stock_takes ?? [], total: res.data?.total ?? 0 };
    },
  });

  // 统计走服务端 COUNT（page_size=1 只取 total），不再用「当前页」冒充全量。
  const statsQuery = useQuery({
    queryKey: [...QUERY_KEY, 'stats'],
    queryFn: async () => {
      const countOf = async (status?: StockTakeStatus) => {
        const res = await stockTakeApi.list({ page: 1, page_size: 1, status });
        ensureSuccess(res);
        return res.data?.total ?? 0;
      };
      const [all, planned, inProgress, completed] = await Promise.all([
        countOf(),
        countOf('planned'),
        countOf('in_progress'),
        countOf('completed'),
      ]);
      return { all, planned, inProgress, completed };
    },
  });

  const rows = listQuery.data?.rows ?? [];
  const total = listQuery.data?.total ?? 0;
  const totalPages = Math.max(1, Math.ceil(total / pageSize));
  const stats = statsQuery.data ?? { all: 0, planned: 0, inProgress: 0, completed: 0 };

  const itemsQuery = useQuery({
    queryKey: [...QUERY_KEY, 'items', detailTarget?.id],
    queryFn: async () => {
      if (!detailTarget) throw new Error('stocktake not selected');
      const res = await stockTakeApi.listItems(detailTarget.id);
      ensureSuccess(res);
      return res.data;
    },
    enabled: !!detailTarget,
  });

  const detailItems = itemsQuery.data?.items;
  useEffect(() => {
    const next: Record<string, string> = {};
    for (const item of detailItems ?? []) {
      next[item.id] =
        item.counted_quantity === undefined || item.counted_quantity === null
          ? ''
          : String(item.counted_quantity);
    }
    setCountDrafts(next);
  }, [detailItems]);

  const invalidateAll = () => {
    queryClient.invalidateQueries({ queryKey: QUERY_KEY });
  };

  const refetchAll = () => {
    listQuery.refetch();
    statsQuery.refetch();
  };

  const saveMutation = useMutation({
    mutationFn: async (payload: { id?: string; form: FormState }) => {
      if (payload.id) {
        const res = await stockTakeApi.update(payload.id, {
          warehouse_id: payload.form.warehouse_id || undefined,
          remarks: payload.form.remarks || undefined,
        });
        ensureSuccess(res);
        return;
      }
      const body: CreateStockTakeRequest = {
        stock_take_number: payload.form.stock_take_number,
        warehouse_id: payload.form.warehouse_id,
        remarks: payload.form.remarks || undefined,
      };
      const res = await stockTakeApi.create(body);
      ensureSuccess(res);
    },
    onSuccess: (_d, vars) => {
      invalidateAll();
      setFormOpen(false);
      pushToast(
        'success',
        t(
          vars.id
            ? 'wms.stocktake_page.toast_update_success'
            : 'wms.stocktake_page.toast_create_success'
        )
      );
    },
    onError: (e) => failToast(e, t('wms.stocktake_page.toast_action_error')),
  });

  const countMutation = useMutation({
    mutationFn: async (target: StockTake) => {
      const changed = (detailItems ?? [])
        .map((item) => {
          const raw = countDrafts[item.id];
          if (raw === undefined || raw === '') return null;
          const value = Number(raw);
          if (!Number.isFinite(value) || value < 0) {
            throw new Error(t('wms.stocktake_page.count_invalid'));
          }
          const previous = item.counted_quantity ?? null;
          if (previous !== null && Math.abs(previous - value) < 1e-9) return null;
          return { item_id: item.id, counted_quantity: value };
        })
        .filter((row): row is { item_id: string; counted_quantity: number } => row !== null);
      if (changed.length === 0) return { saved: 0 };
      ensureSuccess(await stockTakeApi.count(target.id, changed));
      return { saved: changed.length };
    },
    onSuccess: (result) => {
      invalidateAll();
      itemsQuery.refetch();
      pushToast(
        result.saved > 0 ? 'success' : 'info',
        t(result.saved > 0 ? 'wms.stocktake_page.count_saved' : 'wms.stocktake_page.count_none')
      );
    },
    onError: (e) => failToast(e, t('wms.stocktake_page.toast_action_error')),
  });

  const actionMutation = useMutation({
    mutationFn: async ({
      kind,
      row,
    }: {
      kind: ActionKind;
      row: StockTake;
    }): Promise<ActionKind> => {
      switch (kind) {
        case 'start':
          ensureSuccess(await stockTakeApi.start(row.id));
          return kind;
        case 'complete':
          ensureSuccess(await stockTakeApi.complete(row.id));
          return kind;
        case 'cancel':
          ensureSuccess(await stockTakeApi.cancel(row.id));
          return kind;
        case 'adjust':
          ensureSuccess(await stockTakeApi.adjust(row.id));
          return kind;
        case 'delete':
          ensureSuccess(await stockTakeApi.delete(row.id));
          return kind;
      }
      throw new Error(`unknown action: ${String(kind)}`);
    },
    onSuccess: (kind) => {
      invalidateAll();
      setConfirm(null);
      if (kind === 'delete') {
        // 删掉末页最后一条时回退一页，避免停在空页
        if (rows.length === 1 && currentPage > 1) setCurrentPage((p) => p - 1);
        pushToast('success', t('wms.stocktake_page.toast_delete_success'));
        return;
      }
      const toastKey: Record<Exclude<ActionKind, 'delete'>, string> = {
        start: 'wms.stocktake_page.toast_start_success',
        complete: 'wms.stocktake_page.toast_complete_success',
        cancel: 'wms.stocktake_page.toast_cancel_success',
        adjust: 'wms.stocktake_page.toast_adjust_success',
      };
      pushToast('success', t(toastKey[kind]));
    },
    onError: (e) => failToast(e, t('wms.stocktake_page.toast_action_error')),
  });

  const openCreate = () => {
    setEditing(null);
    setForm({ stock_take_number: suggestStockTakeNumber(), warehouse_id: '', remarks: '' });
    setFormError(null);
    setFormOpen(true);
  };

  const openEdit = (row: StockTake) => {
    setEditing(row);
    setForm({
      stock_take_number: row.stock_take_number,
      warehouse_id: row.warehouse_id ?? '',
      remarks: row.remarks ?? '',
    });
    setFormError(null);
    setFormOpen(true);
  };

  const submitForm = () => {
    if (!form.warehouse_id) {
      setFormError(t('wms.stocktake_page.validation_warehouse_required'));
      return;
    }
    if (!editing && !form.stock_take_number.trim()) {
      setFormError(t('wms.stocktake_page.form_stock_take_number'));
      return;
    }
    setFormError(null);
    saveMutation.mutate({
      id: editing?.id,
      form: { ...form, stock_take_number: form.stock_take_number.trim() },
    });
  };

  const warehouseOptions = useMemo(
    () => [
      { value: 'all', label: t('wms.stocktake_page.filter_all_warehouse') },
      ...(warehousesQuery.data ?? []).map((w) => ({
        value: w.id,
        label: w.code ? `${w.code} · ${w.name}` : w.name,
      })),
    ],
    [warehousesQuery.data, t]
  );

  const formWarehouseOptions = useMemo(
    () =>
      (warehousesQuery.data ?? []).map((w) => ({
        value: w.id,
        label: w.code ? `${w.code} · ${w.name}` : w.name,
      })),
    [warehousesQuery.data]
  );

  const tabsConfig = useMemo(
    () => [
      { id: 'all', label: t('wms.stocktake_page.tab_all'), badge: stats.all },
      { id: 'planned', label: t('wms.stocktake_page.status_planned'), badge: stats.planned },
      {
        id: 'in_progress',
        label: t('wms.stocktake_page.status_in_progress'),
        badge: stats.inProgress,
      },
      { id: 'completed', label: t('wms.stocktake_page.status_completed'), badge: stats.completed },
    ],
    [stats, t]
  );

  const statusLabel = (status: string) => {
    if (!isStockTakeStatus(status)) return t('wms.stocktake_page.status_unknown');
    const labels: Record<StockTakeStatus, string> = {
      planned: t('wms.stocktake_page.status_planned'),
      in_progress: t('wms.stocktake_page.status_in_progress'),
      completed: t('wms.stocktake_page.status_completed'),
      cancelled: t('wms.stocktake_page.status_cancelled'),
    };
    return labels[status];
  };

  const columns: DataTableColumn<StockTake>[] = useMemo(
    () => [
      {
        key: 'stock_take_number',
        header: t('wms.stocktake_page.col_order_no'),
        sortable: true,
        render: (row) => (
          <div>
            <div className={styles.il1}>{row.stock_take_number}</div>
            {row.remarks ? <div className={styles.il3}>{row.remarks}</div> : null}
          </div>
        ),
      },
      {
        key: 'warehouse_name',
        header: t('wms.stocktake_page.col_warehouse'),
        render: (row) => row.warehouse_name || '-',
      },
      {
        key: 'location_code',
        header: t('wms.stocktake_page.col_location'),
        render: (row) => row.location_code || row.location_name || '-',
      },
      {
        key: 'total_items',
        header: t('wms.stocktake_page.col_total_items'),
        align: 'right',
        render: (row) => row.total_items ?? 0,
      },
      {
        key: 'progress',
        header: t('wms.stocktake_page.col_progress'),
        render: (row) => {
          const counted = row.counted_items ?? 0;
          const totalItems = row.total_items ?? 0;
          const progress = totalItems > 0 ? Math.round((counted / totalItems) * 100) : 0;
          return (
            <div className={styles.il4}>
              <div className={styles.il5}>
                <span>
                  {counted}/{totalItems}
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
          (row.discrepancy_items ?? 0) > 0 ? (
            <Badge variant='warning'>{row.discrepancy_items}</Badge>
          ) : (
            <span className={styles.il7}>0</span>
          ),
      },
      {
        key: 'planned_date',
        header: t('wms.stocktake_page.col_planned_date'),
        render: (row) => (row.planned_date ? formatDateTime(row.planned_date) : '-'),
      },
      {
        key: 'actual_date',
        header: t('wms.stocktake_page.col_actual_date'),
        render: (row) => (row.actual_date ? formatDateTime(row.actual_date) : '-'),
      },
      {
        key: 'status',
        header: t('wms.stocktake_page.col_status'),
        align: 'center',
        render: (row) => (
          <Badge variant={isStockTakeStatus(row.status) ? STATUS_BADGE[row.status] : 'default'}>
            {statusLabel(row.status)}
          </Badge>
        ),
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
              onClick={() => setDetailTarget(row)}
            >
              {t('wms.stocktake_page.action_detail')}
            </Button>
            {row.status === 'planned' && (
              <Button
                variant='ghost'
                size='sm'
                leftIcon={<Play size={14} />}
                onClick={() => setConfirm({ kind: 'start', row })}
              >
                {t('wms.stocktake_page.action_start')}
              </Button>
            )}
            {row.status === 'in_progress' && (
              <Button
                variant='ghost'
                size='sm'
                leftIcon={<CheckCircle size={14} />}
                onClick={() => setConfirm({ kind: 'complete', row })}
              >
                {t('wms.stocktake_page.action_complete')}
              </Button>
            )}
            {(row.status === 'planned' || row.status === 'in_progress') && (
              <Button
                variant='ghost'
                size='sm'
                leftIcon={<XCircle size={14} />}
                onClick={() => setConfirm({ kind: 'cancel', row })}
              >
                {t('wms.stocktake_page.action_cancel')}
              </Button>
            )}
            {row.status === 'completed' && (
              <Button
                variant='ghost'
                size='sm'
                leftIcon={<SlidersHorizontal size={14} />}
                onClick={() => setConfirm({ kind: 'adjust', row })}
              >
                {t('wms.stocktake_page.action_adjust')}
              </Button>
            )}
            {row.status === 'planned' && (
              <Button
                variant='ghost'
                size='sm'
                leftIcon={<Edit2 size={14} />}
                onClick={() => openEdit(row)}
              >
                {t('wms.stocktake_page.action_edit')}
              </Button>
            )}
            {(row.status === 'planned' || row.status === 'cancelled') && (
              <Button
                variant='ghost'
                size='sm'
                leftIcon={<Trash2 size={14} />}
                onClick={() => setConfirm({ kind: 'delete', row })}
              >
                {t('wms.stocktake_page.action_delete')}
              </Button>
            )}
          </div>
        ),
      },
    ],

    [t]
  );

  const confirmCopy = useMemo(() => {
    if (!confirm) return { title: '', body: '' };
    const no = confirm.row.stock_take_number;
    switch (confirm.kind) {
      case 'start':
        return {
          title: t('wms.stocktake_page.confirm_start_title'),
          body: t('wms.stocktake_page.confirm_start_body', { no }),
        };
      case 'cancel':
        return {
          title: t('wms.stocktake_page.confirm_cancel_title'),
          body: t('wms.stocktake_page.confirm_cancel_body', { no }),
        };
      case 'complete':
        return {
          title: t('wms.stocktake_page.confirm_complete_title'),
          body: t('wms.stocktake_page.confirm_complete_body', { no }),
        };
      case 'adjust':
        return {
          title: t('wms.stocktake_page.confirm_adjust_title'),
          body: t('wms.stocktake_page.confirm_adjust_body'),
        };
      case 'delete':
        return {
          title: t('wms.stocktake_page.delete_modal_title'),
          body: t('wms.stocktake_page.delete_confirm_message', { order_no: no }),
        };
      default:
        return { title: '', body: '' };
    }
  }, [confirm, t]);

  return (
    <>
      <ListPageTemplate<StockTake>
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
                aria-label={t('wms.stocktake_page.col_warehouse')}
                value={warehouseFilter}
                onChange={(e) => setWarehouseFilter(e.target.value)}
                options={warehouseOptions}
                className={styles.il11}
              />
            </div>
            <div style={{ display: 'flex', gap: 'var(--space-2)' }}>
              <Button
                variant='ghost'
                leftIcon={<RefreshCw size={16} />}
                onClick={() => refetchAll()}
              >
                {t('wms.stocktake_page.action_refresh')}
              </Button>
              <Button
                variant='primary'
                leftIcon={<Plus size={16} />}
                onClick={openCreate}
              >
                {t('wms.stocktake_page.action_new')}
              </Button>
            </div>
          </>
        }
        columns={columns}
        data={rows}
        rowKey='id'
        loading={listQuery.isLoading}
        error={listQuery.error ? (listQuery.error as Error).message : null}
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
              loading={statsQuery.isLoading}
              label={t('wms.stocktake_page.stat_total')}
              value={stats.all}
              icon={ClipboardList}
              accent='cyan'
            />
            <StatTile
              loading={statsQuery.isLoading}
              label={t('wms.stocktake_page.stat_planned')}
              value={stats.planned}
              icon={ClipboardList}
              accent='amber'
            />
            <StatTile
              loading={statsQuery.isLoading}
              label={t('wms.stocktake_page.status_in_progress')}
              value={stats.inProgress}
              icon={Clock}
              accent='warning'
            />
            <StatTile
              loading={statsQuery.isLoading}
              label={t('wms.stocktake_page.status_completed')}
              value={stats.completed}
              icon={CheckCircle}
              accent='success'
            />
          </div>
        }
      >
        <Tabs
          tabs={tabsConfig}
          activeTab={activeTab}
          onChange={(id) => setActiveTab(id as StatusTab)}
        />
      </ListPageTemplate>

      <div className={styles.il12}>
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

      {/* 盘点单详情：基础信息 + 真实明细 */}
      <Drawer
        open={!!detailTarget}
        onClose={() => setDetailTarget(null)}
        title={t('wms.stocktake_page.drawer_title')}
        size='lg'
      >
        {detailTarget && (
          <div style={{ display: 'flex', flexDirection: 'column', gap: 'var(--space-4)' }}>
            <Card>
              <div className={styles.il13}>
                <div>
                  <div style={{ fontSize: 'var(--text-xs)', color: 'var(--text-secondary)' }}>
                    {detailTarget.stock_take_number}
                  </div>
                  <div className={styles.il14}>{detailTarget.warehouse_name || '-'}</div>
                </div>
                <Badge
                  variant={
                    isStockTakeStatus(detailTarget.status)
                      ? STATUS_BADGE[detailTarget.status]
                      : 'default'
                  }
                >
                  {statusLabel(detailTarget.status)}
                </Badge>
              </div>
            </Card>

            <Card title={t('wms.stocktake_page.section_basic_info')}>
              <div className={styles.il19}>
                {[
                  [
                    t('wms.stocktake_page.col_location'),
                    detailTarget.location_code || detailTarget.location_name || '-',
                  ],
                  [
                    t('wms.stocktake_page.col_planned_date'),
                    detailTarget.planned_date ? formatDateTime(detailTarget.planned_date) : '-',
                  ],
                  [
                    t('wms.stocktake_page.col_actual_date'),
                    detailTarget.actual_date ? formatDateTime(detailTarget.actual_date) : '-',
                  ],
                  [t('wms.stocktake_page.col_total_items'), String(detailTarget.total_items ?? 0)],
                  [
                    t('wms.stocktake_page.label_discrepancy_count'),
                    String(detailTarget.discrepancy_items ?? 0),
                  ],
                  [
                    t('wms.stocktake_page.label_created_at'),
                    formatDateTime(detailTarget.created_at),
                  ],
                ].map(([label, value]) => (
                  <div key={label}>
                    <div style={{ fontSize: 'var(--text-xs)', color: 'var(--text-secondary)' }}>
                      {label}
                    </div>
                    <div style={{ fontSize: 'var(--text-sm)', fontWeight: 'var(--font-medium)' }}>
                      {value}
                    </div>
                  </div>
                ))}
              </div>
            </Card>

            <Card title={t('wms.stocktake_page.drawer_items_title')}>
              {itemsQuery.isLoading ? (
                <div className={styles.il25}>{t('wms.stocktake_page.error_load')}</div>
              ) : (itemsQuery.data?.items?.length ?? 0) === 0 ? (
                <div className={styles.il25}>{t('wms.stocktake_page.empty_title')}</div>
              ) : (
                <div style={{ overflowX: 'auto' }}>
                  <table
                    style={{
                      width: '100%',
                      borderCollapse: 'collapse',
                      fontSize: 'var(--text-sm)',
                    }}
                  >
                    <thead>
                      <tr style={{ textAlign: 'left', color: 'var(--text-secondary)' }}>
                        <th style={{ padding: 'var(--space-2)' }}>
                          {t('wms.stocktake_page.item_material')}
                        </th>
                        <th style={{ padding: 'var(--space-2)' }}>
                          {t('wms.stocktake_page.col_location')}
                        </th>
                        <th style={{ padding: 'var(--space-2)', textAlign: 'right' }}>
                          {t('wms.stocktake_page.item_expected')}
                        </th>
                        <th style={{ padding: 'var(--space-2)', textAlign: 'right' }}>
                          {t('wms.stocktake_page.item_actual')}
                        </th>
                        <th style={{ padding: 'var(--space-2)', textAlign: 'right' }}>
                          {t('wms.stocktake_page.item_variance')}
                        </th>
                        <th style={{ padding: 'var(--space-2)' }}>
                          {t('wms.stocktake_page.item_unit')}
                        </th>
                        <th style={{ padding: 'var(--space-2)' }}>
                          {t('wms.stocktake_page.item_status')}
                        </th>
                      </tr>
                    </thead>
                    <tbody>
                      {(itemsQuery.data?.items ?? []).map((item: StockTakeItem) => {
                        const draft = countDrafts[item.id] ?? '';
                        const draftValue = draft.trim() === '' ? null : Number(draft);
                        const variance =
                          draftValue !== null && Number.isFinite(draftValue)
                            ? draftValue - item.system_quantity
                            : (item.discrepancy_quantity ?? null);
                        return (
                          <tr
                            key={item.id}
                            style={{ borderTop: '1px solid var(--border-subtle)' }}
                          >
                            <td style={{ padding: 'var(--space-2)' }}>
                              <div className={styles.il1}>{item.material_code}</div>
                              <div className={styles.il3}>{item.material_name}</div>
                            </td>
                            <td style={{ padding: 'var(--space-2)' }}>
                              {item.location_code || item.location_name || '-'}
                            </td>
                            <td style={{ padding: 'var(--space-2)', textAlign: 'right' }}>
                              {item.system_quantity}
                            </td>
                            <td
                              style={{
                                padding: 'var(--space-2)',
                                textAlign: 'right',
                                minWidth: 120,
                              }}
                            >
                              {detailEditable ? (
                                <Input
                                  id={`count-${item.id}`}
                                  type='number'
                                  min={0}
                                  value={draft}
                                  placeholder='-'
                                  onChange={(e) =>
                                    setCountDrafts((prev) => ({
                                      ...prev,
                                      [item.id]: e.target.value,
                                    }))
                                  }
                                />
                              ) : (
                                (item.counted_quantity ?? '-')
                              )}
                            </td>
                            <td
                              style={{
                                padding: 'var(--space-2)',
                                textAlign: 'right',
                                color:
                                  variance === null || variance === 0
                                    ? 'var(--text-secondary)'
                                    : variance > 0
                                      ? 'var(--status-warning)'
                                      : 'var(--status-error)',
                              }}
                            >
                              {variance === null ? '-' : variance > 0 ? `+${variance}` : variance}
                            </td>
                            <td style={{ padding: 'var(--space-2)' }}>{item.unit || '-'}</td>
                            <td style={{ padding: 'var(--space-2)' }}>
                              {item.status === 'completed'
                                ? t('wms.stocktake_page.status_completed')
                                : t('wms.stocktake_page.status_planned')}
                            </td>
                          </tr>
                        );
                      })}
                    </tbody>
                  </table>
                </div>
              )}
              {detailTarget.status === 'in_progress' ? (
                <div
                  style={{
                    display: 'flex',
                    justifyContent: 'flex-end',
                    marginTop: 'var(--space-3)',
                  }}
                >
                  <Button
                    variant='primary'
                    loading={countMutation.isPending}
                    onClick={() => countMutation.mutate(detailTarget)}
                  >
                    {t('wms.stocktake_page.count_save')}
                  </Button>
                </div>
              ) : (
                <div
                  style={{
                    marginTop: 'var(--space-2)',
                    fontSize: 'var(--text-xs)',
                    color: 'var(--text-secondary)',
                  }}
                >
                  {detailTarget.status === 'planned'
                    ? t('wms.stocktake_page.count_hint_planned')
                    : t('wms.stocktake_page.count_hint_readonly')}
                </div>
              )}
            </Card>
          </div>
        )}
      </Drawer>

      {/* 新建 / 编辑 */}
      <Modal
        open={formOpen}
        onClose={() => setFormOpen(false)}
        title={
          editing ? t('wms.stocktake_page.modal_edit_title') : t('wms.stocktake_page.action_new')
        }
        size='lg'
        footer={
          <>
            <Button
              variant='ghost'
              onClick={() => setFormOpen(false)}
            >
              {t('wms.stocktake_page.button_cancel')}
            </Button>
            <Button
              variant='primary'
              loading={saveMutation.isPending}
              onClick={submitForm}
            >
              {editing
                ? t('wms.stocktake_page.button_save')
                : t('wms.stocktake_page.button_create')}
            </Button>
          </>
        }
      >
        <div style={{ display: 'flex', flexDirection: 'column', gap: 'var(--space-4)' }}>
          {!editing && (
            <div>
              <label
                htmlFor='stocktake-number'
                style={{ display: 'block', marginBottom: 4, fontSize: 13, fontWeight: 500 }}
              >
                {t('wms.stocktake_page.form_stock_take_number')}
              </label>
              <Input
                id='stocktake-number'
                value={form.stock_take_number}
                onChange={(e) => setForm((f) => ({ ...f, stock_take_number: e.target.value }))}
              />
            </div>
          )}
          <div>
            <label
              htmlFor='stocktake-warehouse'
              style={{ display: 'block', marginBottom: 4, fontSize: 13, fontWeight: 500 }}
            >
              {t('wms.stocktake_page.field_warehouse')}
            </label>
            <Select
              id='stocktake-warehouse'
              value={form.warehouse_id}
              onChange={(e) => setForm((f) => ({ ...f, warehouse_id: e.target.value }))}
              options={formWarehouseOptions}
              placeholder={t('wms.stocktake_page.form_warehouse_placeholder')}
            />
          </div>
          <div>
            <label
              htmlFor='stocktake-remarks'
              style={{ display: 'block', marginBottom: 4, fontSize: 13, fontWeight: 500 }}
            >
              {t('wms.stocktake_page.form_remarks')}
            </label>
            <Input
              id='stocktake-remarks'
              value={form.remarks}
              onChange={(e) => setForm((f) => ({ ...f, remarks: e.target.value }))}
            />
          </div>
          {formError && (
            <div style={{ color: 'var(--status-error)', fontSize: 'var(--text-sm)' }}>
              {formError}
            </div>
          )}
        </div>
      </Modal>

      {/* 动作 / 删除确认 */}
      <Modal
        open={!!confirm}
        onClose={() => setConfirm(null)}
        title={confirmCopy.title}
        size='sm'
        footer={
          <>
            <Button
              variant='ghost'
              onClick={() => setConfirm(null)}
            >
              {t('wms.stocktake_page.button_cancel')}
            </Button>
            <Button
              variant={confirm?.kind === 'delete' ? 'danger' : 'primary'}
              loading={actionMutation.isPending}
              onClick={() =>
                confirm && actionMutation.mutate({ kind: confirm.kind, row: confirm.row })
              }
            >
              {confirm?.kind === 'delete'
                ? t('wms.stocktake_page.button_confirm_delete')
                : t('wms.stocktake_page.confirm')}
            </Button>
          </>
        }
      >
        <p className={styles.il25}>{confirmCopy.body}</p>
      </Modal>

      <ToastContainer
        toasts={toasts}
        onDismiss={(id) => setToasts((prev) => prev.filter((x) => x.id !== id))}
      />
    </>
  );
};

export default WmsStocktakePage;
