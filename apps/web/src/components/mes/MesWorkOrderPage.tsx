import { designTokens } from '@topems/tokens';
import React, { useState, useEffect, useMemo, useRef } from 'react';
import css from './MesWorkOrderPage.module.css';
import { useQuery, useMutation, useQueryClient } from '@tanstack/react-query';
import {
  Factory,
  Plus,
  Search,
  RefreshCw,
  Clock,
  CheckCircle,
  XCircle,
  Play,
  Pause,
  Eye,
  Edit2,
  Trash2,
  Package,
} from 'lucide-react';

import {
  Badge,
  Button,
  Card,
  DateRangePicker,
  Drawer,
  FileUpload,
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
import type { DataTableColumn, Toast, UploadFile, DateRange } from '@/components/ui';
import { useOptionalPermission } from '@/hooks/useOptionalPermission';
import { mesApi } from '@/api/mes';
import type { WorkOrder as ApiWorkOrder, CreateWorkOrderRequest } from '@/api/mes/types';
import { uploadAndResolveUrl } from '@/api/file';
import { getErrorMessage } from '@/utils/errors';
import {
  FIELD_LABEL_KEY,
  buildCreateWorkOrderPayload,
  emptyWorkOrderCreateForm,
  suggestWorkOrderNo,
  type WorkOrderCreateForm,
} from './workOrderForm';
import { useTranslation } from 'react-i18next';

import '@/theme/redesign-tokens.css';
import '@/theme/redesign-global.css';

const QUERY_KEY = ['mes', 'work-orders'];

/** 工单状态流转动作（后端 /work-orders/{id}/{action}） */
type WorkOrderTransition = 'start' | 'pause' | 'complete' | 'resume';

const TRANSITION_TOAST_KEY: Record<WorkOrderTransition, string> = {
  start: 'mes.work_order_page.toast_started',
  pause: 'mes.work_order_page.toast_paused',
  complete: 'mes.work_order_page.toast_completed',
  resume: 'mes.work_order_page.toast_resumed',
};

// L14 B类：文件内同构重复布局等价抽常量，值逐字不变，视觉零差异
const styles: Record<string, React.CSSProperties> = {
  fieldLabel: {
    display: 'block',
    marginBottom: 4,
    fontSize: designTokens.typography.fontSize.scale['0.8125rem'],
    fontWeight: 500,
  },
  footerRow: { display: 'flex', gap: 'var(--space-2)', justifyContent: 'flex-end' },
  gridTwoCol: { display: 'grid', gridTemplateColumns: '1fr 1fr', gap: 'var(--space-4)' },
  columnStack: { display: 'flex', flexDirection: 'column', gap: 'var(--space-4)' },
  inlineRow: { display: 'flex', alignItems: 'center', gap: 'var(--space-2)' },
};

interface WorkOrder {
  id: string;
  order_no: string;
  product_name: string;
  product_code: string;
  quantity: number;
  completed_quantity: number;
  status: 'pending' | 'in_progress' | 'paused' | 'completed' | 'cancelled';
  priority: 'high' | 'medium' | 'low';
  workshop: string;
  production_line: string;
  operator: string;
  planned_start: string;
  planned_end: string;
  actual_start?: string;
  actual_end?: string;
  remark?: string;
}

const statusConfig = {
  pending: {
    labelKey: 'mes.work_order.k25',
    variant: 'default' as const,
    icon: Clock,
    color: 'var(--text-secondary)',
  },
  in_progress: {
    labelKey: 'mes.work_order.k26',
    variant: 'info' as const,
    icon: Play,
    color: 'var(--accent-primary-text)',
  },
  paused: {
    labelKey: 'mes.work_order.k27',
    variant: 'warning' as const,
    icon: Pause,
    color: 'var(--warning-text)',
  },
  completed: {
    labelKey: 'mes.work_order.k28',
    variant: 'success' as const,
    icon: CheckCircle,
    color: 'var(--success-text)',
  },
  cancelled: {
    labelKey: 'mes.work_order.k29',
    variant: 'error' as const,
    icon: XCircle,
    color: 'var(--error-text)',
  },
};

const priorityConfig = {
  high: { labelKey: 'mes.work_order_page.priority_high', variant: 'error' as const },
  medium: { labelKey: 'mes.work_order_page.priority_medium', variant: 'warning' as const },
  low: { labelKey: 'mes.work_order_page.priority_low', variant: 'default' as const },
};

type PriorityKey = keyof typeof priorityConfig;
type StatusKey = keyof typeof statusConfig;

// 后端 priority 列为整数（0=常规/未设置，1=高，2=低），也可能是 high/medium/low 字符串；
// 统一归一，避免 priorityConfig[未知值] 取到 undefined 后读 .variant 抛异常导致整页渲染失败。
const normalizePriority = (raw: unknown): PriorityKey => {
  if (typeof raw === 'number') raw = String(raw);
  if (typeof raw === 'string') {
    const key = raw.trim().toLowerCase();
    if (key === 'high' || key === 'medium' || key === 'low') return key;
    if (key === '1') return 'high';
    if (key === '2') return 'low';
    if (key === '0' || key === '' || key === 'normal') return 'medium';
  }
  return 'medium';
};

// 状态值同样可能超出前端枚举（如后端新增状态），未知值降级为待开始，而不是崩溃。
const normalizeStatus = (raw: unknown): StatusKey =>
  typeof raw === 'string' && Object.prototype.hasOwnProperty.call(statusConfig, raw)
    ? (raw as StatusKey)
    : 'pending';

const MesWorkOrderPage: React.FC = () => {
  const { t } = useTranslation();
  const queryClient = useQueryClient();

  const [activeTab, setActiveTab] = useState<'all' | 'pending' | 'in_progress' | 'completed'>(
    'all'
  );
  const [searchQuery, setSearchQuery] = useState('');
  const [debouncedSearch, setDebouncedSearch] = useState('');
  const [workshopFilter, setWorkshopFilter] = useState<string>('all');
  const [dateRange, setDateRange] = useState<DateRange | undefined>(undefined);
  const [currentPage, setCurrentPage] = useState(1);
  const [pageSize, setPageSize] = useState(10);
  // keyset 游标栈：cursorStack[i] 表示第 i+2 页的起点（cursorStack[0] 恒为 null）
  // 已走过的页用游标续页（不随页深变慢）；跳转到未走过的页仍回落 offset，保证页码可用
  const [cursorStack, setCursorStack] = useState<Array<string | null>>([null]);
  // 续页默认不重算 total（后端返回 null），这里保留首页/上次已知的总数，避免页码塌成 1 页
  const lastTotalRef = useRef(0);
  const [detailDrawerOpen, setDetailDrawerOpen] = useState(false);
  const [selectedOrder, setSelectedOrder] = useState<WorkOrder | null>(null);
  const [createModalOpen, setCreateModalOpen] = useState(false);
  const [createForm, setCreateForm] = useState<WorkOrderCreateForm>(emptyWorkOrderCreateForm);
  const [createError, setCreateError] = useState<string | null>(null);
  const [toasts, setToasts] = useState<Toast[]>([]);
  const [attachments, setAttachments] = useState<UploadFile[]>([]);
  // 批 12：写操作权限（操作列 + 开工/完工按钮）
  // 批 14：改为无 Provider 依赖判定（无权限信息时放行），避免页面测试需挂 Provider
  const checkPermission = useOptionalPermission();

  useEffect(() => {
    const timer = setTimeout(() => setDebouncedSearch(searchQuery.trim()), 300);
    return () => clearTimeout(timer);
  }, [searchQuery]);

  const pushToast = (type: Toast['variant'], message: string) => {
    const id = Date.now().toString();
    setToasts((prev) => [...prev, { id, variant: type, message }]);
    setTimeout(() => {
      setToasts((prev) => prev.filter((t) => t.id !== id));
    }, 4000);
  };

  // B4 修复：分页、搜索、状态全部下推后端；queryKey 含页码/每页条数，变化即重发。
  // 工位下拉值域与列表展示同源（pp.work_station_name），避免 i18n 文案与真实值域错配
  const { data: stationData } = useQuery({
    queryKey: ['mes', 'work-orders', 'work-stations'],
    queryFn: async () => {
      const response = await mesApi.workOrders.workStations();
      return response.data?.work_stations ?? [];
    },
    staleTime: 5 * 60 * 1000,
  });
  const stationOptions = stationData ?? [];

  // 新建工单的「工位」下拉要的是 uuid（POST 的 work_station_id），
  // 与上面筛选用的「工位名称」值域不是同一份数据，所以单独取工作站列表。
  const { data: workStationData } = useQuery({
    queryKey: ['mes', 'workstations', 'options'],
    queryFn: async () => {
      const response = await mesApi.workstations.list({
        page: 1,
        page_size: 200,
        status: 'active',
      });
      if (!response.success) {
        throw new Error(response.message || t('mes.work_order_page.error_load_stations'));
      }
      return response.data?.workstations ?? [];
    },
    enabled: createModalOpen,
    staleTime: 5 * 60 * 1000,
  });
  const workStationList = workStationData ?? [];

  const pageCursor = cursorStack[currentPage - 1] ?? null;

  const { data, isLoading, error, refetch } = useQuery({
    queryKey: [
      ...QUERY_KEY,
      activeTab,
      debouncedSearch,
      workshopFilter,
      dateRange?.start ?? '',
      dateRange?.end ?? '',
      currentPage,
      pageSize,
      pageCursor,
    ],
    queryFn: async () => {
      const response = await mesApi.workOrders.list({
        // 已走过的页走 keyset（后端忽略 page，从游标续扫）；未走过/首页回落 offset
        page: pageCursor ? undefined : currentPage,
        cursor: pageCursor ?? undefined,
        page_size: pageSize,
        status: activeTab === 'all' ? undefined : activeTab,
        search: debouncedSearch || undefined,
        work_station: workshopFilter === 'all' ? undefined : workshopFilter,
        planned_from: dateRange?.start || undefined,
        planned_to: dateRange?.end || undefined,
      });
      if (!response.success || !response.data) {
        throw new Error(response.message || t('mes.work_order_page.error_load'));
      }
      const apiOrders: ApiWorkOrder[] = response.data.work_orders || [];
      return {
        orders: apiOrders.map((o): WorkOrder => ({
          id: o.id,
          order_no: o.work_order_no,
          product_name: o.product_name || o.process_name || '—',
          product_code: o.product_code || '—',
          quantity: o.quantity ?? 0,
          completed_quantity: o.completed_quantity || 0,
          status: normalizeStatus(o.status) as WorkOrder['status'],
          priority: normalizePriority(o.priority),
          workshop: o.work_station_name || '—',
          production_line: o.process_name || '—',
          operator: o.operator || o.team_name || '—',
          planned_start: o.planned_start_time || '',
          planned_end: o.planned_end_time || '',
          actual_start: o.actual_start_time,
          actual_end: o.actual_end_time,
          remark: o.remark,
        })),
        total:
          typeof response.data.total === 'number'
            ? (lastTotalRef.current = response.data.total)
            : lastTotalRef.current,
        nextCursor: response.data.next_cursor ?? null,
      };
    },
    // 翻页/改每页条数时保留上一屏数据，避免闪成空白
    placeholderData: (prev) => prev,
  });

  const deleteMutation = useMutation({
    mutationFn: (id: string) => mesApi.workOrders.delete(id),
    onSuccess: () => {
      queryClient.invalidateQueries({ queryKey: QUERY_KEY });
      pushToast('success', t('mes.work_order_page.toast_deleted'));
    },
    onError: (err) => {
      queryClient.invalidateQueries({ queryKey: QUERY_KEY });
      pushToast(
        'error',
        t('mes.work_order_page.toast_delete_failed') +
          (err instanceof Error && err.message ? `: ${err.message}` : '')
      );
    },
  });

  // 状态流转（开工 / 暂停 / 完成 / 恢复）：后端 /work-orders/{id}/{action} 齐全，
  // 2026-12-08 前这四个按钮只 pushToast 不调接口 —— 看着成功，库里什么都没变。
  const transitionMutation = useMutation({
    mutationFn: async ({ id, action }: { id: string; action: WorkOrderTransition }) => {
      switch (action) {
        case 'start':
          return mesApi.workOrders.start(id);
        case 'pause':
          return mesApi.workOrders.pause(id);
        case 'complete':
          return mesApi.workOrders.complete(id);
        case 'resume':
        default:
          return mesApi.workOrders.resume(id);
      }
    },
    onSuccess: (_res, vars) => {
      queryClient.invalidateQueries({ queryKey: QUERY_KEY });
      pushToast('success', t(TRANSITION_TOAST_KEY[vars.action]));
    },
    onError: (err) => {
      queryClient.invalidateQueries({ queryKey: QUERY_KEY });
      pushToast(
        'error',
        t('mes.work_order_page.toast_action_failed') +
          (err instanceof Error && err.message ? `: ${err.message}` : '')
      );
    },
  });

  // 新建工单：2026-12-18 前「创建工单」只 pushToast 不发请求、表单无状态，
  // 现在真调 POST /api/mes/work-orders，附件在建单成功后按 mes_work_order 挂到新 id。
  const createMutation = useMutation({
    mutationFn: async (payload: CreateWorkOrderRequest) => {
      const response = await mesApi.workOrders.create(payload);
      if (!response.success || !response.data) {
        throw new Error(response.message || t('mes.work_order_page.toast_create_failed'));
      }
      return response.data;
    },
  });

  const openCreateModal = () => {
    setCreateForm({ ...emptyWorkOrderCreateForm(), workOrderNo: suggestWorkOrderNo() });
    setAttachments([]);
    setCreateError(null);
    setCreateModalOpen(true);
  };

  const closeCreateModal = () => {
    if (createMutation.isPending) return;
    setCreateModalOpen(false);
    setCreateError(null);
  };

  const handleCreateWorkOrder = async () => {
    const built = buildCreateWorkOrderPayload(createForm);
    if (!built.ok) {
      setCreateError(
        t('mes.work_order_page.validation_required', {
          fields: built.missing.map((field) => t(FIELD_LABEL_KEY[field])).join('、'),
        })
      );
      return;
    }
    setCreateError(null);
    try {
      const created = await createMutation.mutateAsync(built.payload);
      let failed = 0;
      if (attachments.length > 0) {
        const results = await Promise.allSettled(
          attachments.map((item) =>
            uploadAndResolveUrl(item.file, {
              entity_type: 'mes_work_order',
              entity_id: created.id,
            })
          )
        );
        failed = results.filter((r) => r.status === 'rejected').length;
      }
      queryClient.invalidateQueries({ queryKey: QUERY_KEY });
      if (failed > 0) {
        pushToast(
          'warning',
          t('mes.work_order_page.toast_attachment_partial', {
            failed,
            total: attachments.length,
          })
        );
      } else {
        pushToast('success', t('mes.work_order_page.toast_created'));
      }
      setCreateModalOpen(false);
      setCreateForm(emptyWorkOrderCreateForm());
      setAttachments([]);
    } catch (err) {
      setCreateError(getErrorMessage(err));
    }
  };

  // 记录每页起点游标：满页且后端给了 next_cursor，才把下一页起点写入栈；末页截断后续缓存
  //
  // 无变化时必须原样返回 prev：本 effect 依赖 `data` 的对象身份，若每次都对
  // setCursorStack 写入新数组，就会「渲染 → 新数组 → 重渲染 → 新 data 身份 → 再写入」
  // 转成无限循环（测试里 mock 的 useQuery 每次返回新对象时直接 OOM）。
  useEffect(() => {
    if (!data) return;
    setCursorStack((prev) => {
      const next = [...prev];
      while (next.length < currentPage) next.push(null);
      next[currentPage - 1] = pageCursor;
      if (data.nextCursor) {
        next[currentPage] = data.nextCursor;
      } else {
        next.length = currentPage;
      }
      const unchanged = next.length === prev.length && next.every((v, i) => v === prev[i]);
      return unchanged ? prev : next;
    });
  }, [data, currentPage, pageCursor]);

  const orders = data?.orders ?? [];
  const total = data?.total ?? 0;

  // 状态/搜索/工位/计划日期全部下推后端，前端零过滤零切片；分页器用后端 total 计页
  const totalPages = Math.max(1, Math.ceil(total / pageSize));
  const pagedOrders = orders;

  // 筛选变化时重置页码
  useEffect(() => {
    setCurrentPage(1);
    setCursorStack([null]);
  }, [activeTab, workshopFilter, dateRange, debouncedSearch]);

  // 统计
  const stats = useMemo(() => {
    return {
      total,
      inProgress: orders.filter((o) => o.status === 'in_progress').length,
      completed: orders.filter((o) => o.status === 'completed').length,
      pending: orders.filter((o) => o.status === 'pending').length,
    };
  }, [orders, total]);

  const tabsConfig = [
    { id: 'all', label: t('mes.work_order_page.tab_all') },
    { id: 'pending', label: t('mes.work_order.k25'), badge: stats.pending },
    { id: 'in_progress', label: t('mes.work_order.k26'), badge: stats.inProgress },
    { id: 'completed', label: t('mes.work_order.k28') },
  ];

  // 后端时间为 RFC3339（如 2026-11-27T09:00:00+00:00），统一格式化为本地“YYYY-MM-DD HH:mm”
  const formatDateTime = (value?: string | null) => {
    if (!value) return '-';
    const date = new Date(value);
    if (Number.isNaN(date.getTime())) return value;
    const pad = (n: number) => String(n).padStart(2, '0');
    return `${date.getFullYear()}-${pad(date.getMonth() + 1)}-${pad(date.getDate())} ${pad(
      date.getHours()
    )}:${pad(date.getMinutes())}`;
  };

  const getProgress = (order: WorkOrder) => {
    if (order.quantity === 0) return 0;
    return Math.round((order.completed_quantity / order.quantity) * 100);
  };

  const columns: DataTableColumn<WorkOrder>[] = [
    {
      key: 'order_no',
      header: t('mes.work_order.k2'),
      sortable: true,
      render: (row) => (
        <div>
          <div className={css.il1}>{row.order_no}</div>
          <div className={css.il2}>{row.product_name}</div>
        </div>
      ),
    },
    {
      key: 'product',
      header: t('mes.work_order_page.col_product'),
      render: (row) => (
        <div style={styles.inlineRow}>
          <div
            style={{
              width: 32,
              height: 32,
              borderRadius: 'var(--radius-sm)',
              backgroundColor: 'color-mix(in srgb, var(--accent-primary) 12%, transparent)',
              color: 'var(--accent-primary-text)',
              display: 'flex',
              alignItems: 'center',
              justifyContent: 'center',
            }}
          >
            <Package size={16} />
          </div>
          <div>
            <div className={css.il3}>{row.product_name}</div>
            <div className={css.il4}>{row.product_code}</div>
          </div>
        </div>
      ),
    },
    {
      key: 'quantity',
      header: t('mes.work_order_page.col_qty_progress'),
      align: 'center',
      render: (row) => (
        <div className={css.il5}>
          <div className={css.il6}>
            {row.completed_quantity} / {row.quantity}
          </div>
          <div className={css.il7}>
            <div
              style={{
                height: '100%',
                width: `${getProgress(row)}%`,
                backgroundColor:
                  row.status === 'completed'
                    ? 'var(--success-500)'
                    : row.status === 'in_progress'
                      ? 'var(--accent-primary)'
                      : 'var(--text-secondary)',
                borderRadius: 'var(--radius-lg, 12px)',
                transition: 'width var(--duration-slow)',
              }}
            />
          </div>
          <div className={css.il8}>{getProgress(row)}%</div>
        </div>
      ),
    },
    {
      key: 'status',
      header: t('mes.work_order.k24'),
      render: (row) => {
        const config = statusConfig[normalizeStatus(row.status)];
        const StatusIcon = config.icon;
        return (
          <div className={css.il9}>
            <StatusIcon
              size={14}
              style={{ color: config.color }}
            />
            <Badge variant={config.variant}>{t(config.labelKey)}</Badge>
          </div>
        );
      },
    },
    {
      key: 'priority',
      header: t('mes.work_order.k15'),
      render: (row) => {
        const config = priorityConfig[normalizePriority(row.priority)];
        return <Tag variant={config.variant}>{t(config.labelKey)}</Tag>;
      },
    },
    {
      key: 'workshop',
      header: t('mes.work_order_page.col_workshop_line'),
      render: (row) => (
        <div>
          <div className={css.il10}>{row.workshop}</div>
          <div className={css.il11}>{row.production_line}</div>
        </div>
      ),
    },
    {
      key: 'operator',
      header: t('mes.work_order_page.operator'),
      render: (row) => (
        <div style={styles.inlineRow}>
          <div className={css.il12}>{(row.operator || '—').charAt(0)}</div>
          <span className={css.il13}>{row.operator}</span>
        </div>
      ),
    },
    {
      key: 'planned_end',
      header: t('mes.work_order_page.planned_end'),
      sortable: true,
      render: (row) => <span className={css.il14}>{formatDateTime(row.planned_end)}</span>,
    },
    {
      key: 'actions',
      header: t('mes.work_order_page.actions'),
      align: 'right',
      width: 150,
      // 批 12：写操作列由 ListPageTemplate 按 writePermission 整列隐藏
      writeOnly: true,
      render: (row) => (
        <div className={css.il15}>
          <Button
            size='sm'
            variant='ghost'
            leftIcon={<Eye size={14} />}
            onClick={() => {
              setSelectedOrder(row);
              setDetailDrawerOpen(true);
            }}
          >
            {t('mes.work_order_page.action_detail')}
          </Button>
          <Button
            size='sm'
            variant='ghost'
            leftIcon={<Edit2 size={14} />}
            onClick={() => pushToast('info', t('mes.work_order_page.toast_editing_soon'))}
          >
            {t('mes.work_order_page.action_edit')}
          </Button>
          <Button
            size='sm'
            variant='ghost'
            leftIcon={<Trash2 size={14} />}
            onClick={() => deleteMutation.mutate(row.id)}
            className={css.il16}
          >
            {t('mes.work_order_page.action_delete')}
          </Button>
        </div>
      ),
    },
  ];

  return (
    <>
      <ListPageTemplate<WorkOrder>
        header={{
          title: t('mes.work_order_page.k10'),
          subtitle: t('mes.work_order_page.subtitle'),
        }}
        // 后端 create/update/start/complete 一律要求 mes:write（ModulePermission::ProductionOrder*Write
        // 均映射到 PermissionAction::Write），用细码会导致按钮可见而保存 403。
        writePermission='mes:write'
        toolbar={
          <>
            {/* B4 fix: Tabs used to be passed as children to ListPageTemplate, which does not
                render children, so the status filter entry was missing from the page entirely.
                Moved into the first toolbar row. */}
            <div style={{ marginBottom: 'var(--space-3)' }}>
              <Tabs
                tabs={tabsConfig}
                activeTab={activeTab}
                onChange={(id) =>
                  setActiveTab(id as 'all' | 'pending' | 'in_progress' | 'completed')
                }
              />
            </div>
            <div className={css.il17}>
              <Input
                placeholder={t('mes.work_order_page.search_placeholder')}
                value={searchQuery}
                onChange={(e) => setSearchQuery(e.target.value)}
                leftIcon={<Search size={16} />}
                className={css.il18}
              />
              <Select
                value={workshopFilter}
                onChange={(e) => setWorkshopFilter(e.target.value)}
                options={[
                  { value: 'all', label: t('mes.work_order_page.workshop_all') },
                  ...stationOptions.map((name) => ({ value: name, label: name })),
                ]}
                className={css.il19}
              />
              <div className={css.il20}>
                <DateRangePicker
                  value={dateRange}
                  onChange={setDateRange}
                  startPlaceholder={t('mes.work_order_page.date_start_placeholder')}
                  endPlaceholder={t('mes.work_order_page.date_end_placeholder')}
                />
              </div>
            </div>
            <div className={css.il21}>
              <Button
                variant='ghost'
                leftIcon={<RefreshCw size={16} />}
                onClick={() => refetch()}
              >
                {t('mes.work_order_page.btn_refresh')}
              </Button>
              <Button
                variant='primary'
                leftIcon={<Plus size={16} />}
                onClick={openCreateModal}
              >
                {t('mes.work_order_page.btn_new')}
              </Button>
            </div>
          </>
        }
        columns={columns}
        data={pagedOrders}
        rowKey='id'
        loading={isLoading}
        error={error ? (error as Error).message : null}
        emptyTitle={t('mes.work_order_page.empty_title')}
        emptyDescription={t('mes.work_order_page.empty_description')}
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
              label={t('mes.work_order_page.stat_total')}
              value={stats.total}
              icon={Factory}
              accent='amber'
            />
            <StatTile
              loading={isLoading}
              label={t('mes.work_order.k26')}
              value={stats.inProgress}
              icon={Play}
              accent='cyan'
            />
            <StatTile
              loading={isLoading}
              label={t('mes.work_order.k25')}
              value={stats.pending}
              icon={Clock}
              accent='warning'
            />
            <StatTile
              loading={isLoading}
              label={t('mes.work_order.k28')}
              value={stats.completed}
              icon={CheckCircle}
              accent='success'
            />
          </div>
        }
      />

      {total > 0 && (
        <div className={css.il22}>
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
              setCursorStack([null]);
            }}
          />
        </div>
      )}

      {/* 工单详情抽屉 */}
      <Drawer
        open={detailDrawerOpen}
        onClose={() => {
          setDetailDrawerOpen(false);
          setSelectedOrder(null);
        }}
        title={t('mes.work_order.k55')}
        size='lg'
      >
        {selectedOrder && (
          <div style={styles.columnStack}>
            {/* 状态卡片 */}
            <Card>
              <div className={css.il23}>
                <div>
                  <div className={css.il24}>{selectedOrder.order_no}</div>
                  <div className={css.il25}>
                    {selectedOrder.product_name} ({selectedOrder.product_code})
                  </div>
                </div>
                <div className={css.il26}>
                  <Badge variant={statusConfig[normalizeStatus(selectedOrder.status)].variant}>
                    {t(statusConfig[normalizeStatus(selectedOrder.status)].labelKey)}
                  </Badge>
                  <Tag variant={priorityConfig[normalizePriority(selectedOrder.priority)].variant}>
                    {t(priorityConfig[normalizePriority(selectedOrder.priority)].labelKey)}
                  </Tag>
                </div>
              </div>

              {/* 进度条 */}
              <div className={css.il27}>
                <div className={css.il28}>
                  <span className={css.il29}>{t('mes.work_order_page.progress_label')}</span>
                  <span className={css.il30}>
                    {selectedOrder.completed_quantity} / {selectedOrder.quantity} (
                    {getProgress(selectedOrder)}%)
                  </span>
                </div>
                <div className={css.il31}>
                  <div
                    style={{
                      height: '100%',
                      width: `${getProgress(selectedOrder)}%`,
                      backgroundColor:
                        selectedOrder.status === 'completed'
                          ? 'var(--success-500)'
                          : selectedOrder.status === 'in_progress'
                            ? 'var(--accent-primary)'
                            : 'var(--text-secondary)',
                      borderRadius: 'var(--radius-full, 9999px)',
                      transition: 'width var(--duration-slow)',
                    }}
                  />
                </div>
              </div>
            </Card>

            {/* 基本信息 */}
            <Card title={t('mes.work_order.k49')}>
              <div style={styles.gridTwoCol}>
                <InfoItem
                  label={t('mes.work_order_page.product_name')}
                  value={selectedOrder.product_name}
                />
                <InfoItem
                  label={t('mes.work_order_page.product_code')}
                  value={selectedOrder.product_code}
                />
                <InfoItem
                  label={t('mes.work_order.k7')}
                  value={`${selectedOrder.quantity} ${t('mes.work_order_page.unit_piece')}`}
                />
                <InfoItem
                  label={t('mes.work_order.k8')}
                  value={`${selectedOrder.completed_quantity} ${t('mes.work_order_page.unit_piece')}`}
                />
                <InfoItem
                  label={t('mes.work_order_page.workshop')}
                  value={selectedOrder.workshop}
                />
                <InfoItem
                  label={t('mes.work_order_page.line')}
                  value={selectedOrder.production_line}
                />
                <InfoItem
                  label={t('mes.work_order_page.operator')}
                  value={selectedOrder.operator}
                />
                <InfoItem
                  label={t('mes.work_order.k15')}
                  value={t(priorityConfig[normalizePriority(selectedOrder.priority)].labelKey)}
                />
              </div>
            </Card>

            {/* 时间信息 */}
            <Card title={t('mes.work_order_page.card_time_info')}>
              <div style={styles.gridTwoCol}>
                <InfoItem
                  label={t('mes.work_order.k11')}
                  value={formatDateTime(selectedOrder.planned_start)}
                />
                <InfoItem
                  label={t('mes.work_order_page.planned_end')}
                  value={formatDateTime(selectedOrder.planned_end)}
                />
                <InfoItem
                  label={t('mes.work_order.k13')}
                  value={formatDateTime(selectedOrder.actual_start || '-')}
                />
                <InfoItem
                  label={t('mes.work_order_page.actual_end')}
                  value={formatDateTime(selectedOrder.actual_end || '-')}
                />
              </div>
            </Card>

            {/* 备注 */}
            {selectedOrder.remark && (
              <Card title={t('mes.work_order.k30')}>
                <p className={css.il32}>{selectedOrder.remark}</p>
              </Card>
            )}

            {/* 操作按钮 */}
            {selectedOrder.status === 'pending' && checkPermission('mes:write') && (
              <div style={styles.footerRow}>
                <Button
                  variant='primary'
                  leftIcon={<Play size={16} />}
                  onClick={() =>
                    transitionMutation.mutate({ id: selectedOrder.id, action: 'start' })
                  }
                  disabled={transitionMutation.isPending}
                >
                  {t('mes.work_order_page.btn_start_prod')}
                </Button>
              </div>
            )}
            {selectedOrder.status === 'in_progress' && (
              <div style={styles.footerRow}>
                <Button
                  variant='ghost'
                  leftIcon={<Pause size={16} />}
                  onClick={() =>
                    transitionMutation.mutate({ id: selectedOrder.id, action: 'pause' })
                  }
                  disabled={transitionMutation.isPending}
                >
                  {t('mes.work_order_page.k6')}
                </Button>
                {checkPermission('mes:write') && (
                  <Button
                    variant='primary'
                    leftIcon={<CheckCircle size={16} />}
                    onClick={() =>
                      transitionMutation.mutate({ id: selectedOrder.id, action: 'complete' })
                    }
                    disabled={transitionMutation.isPending}
                  >
                    {t('mes.work_order_page.btn_complete')}
                  </Button>
                )}
              </div>
            )}
            {selectedOrder.status === 'paused' && (
              <div style={styles.footerRow}>
                <Button
                  variant='primary'
                  leftIcon={<Play size={16} />}
                  onClick={() =>
                    transitionMutation.mutate({ id: selectedOrder.id, action: 'resume' })
                  }
                  disabled={transitionMutation.isPending}
                >
                  {t('mes.work_order_page.btn_resume_prod')}
                </Button>
              </div>
            )}
          </div>
        )}
      </Drawer>

      {/* 新建工单弹窗 */}
      <Modal
        open={createModalOpen}
        onClose={closeCreateModal}
        title={t('mes.work_order_page.btn_new')}
        size='lg'
        footer={
          <>
            <Button
              variant='ghost'
              onClick={closeCreateModal}
              disabled={createMutation.isPending}
            >
              {t('mes.work_order_page.btn_cancel')}
            </Button>
            <Button
              variant='primary'
              onClick={handleCreateWorkOrder}
              disabled={createMutation.isPending}
            >
              {createMutation.isPending
                ? t('mes.work_order_page.btn_creating')
                : t('mes.work_order_page.btn_create_order')}
            </Button>
          </>
        }
      >
        <div style={styles.columnStack}>
          <div className={css.il33}>
            <div>
              <label
                htmlFor='wo-order-no'
                style={styles.fieldLabel}
              >
                {t('mes.work_order_page.work_order_no')} *
              </label>
              <Input
                id='wo-order-no'
                value={createForm.workOrderNo}
                onChange={(e) =>
                  setCreateForm((prev) => ({ ...prev, workOrderNo: e.target.value }))
                }
                placeholder={t('mes.work_order_page.ph_work_order_no')}
              />
            </div>
            <div>
              <label
                htmlFor='wo-product-name'
                style={styles.fieldLabel}
              >
                {t('mes.work_order_page.product_name')} *
              </label>
              <Input
                id='wo-product-name'
                value={createForm.productName}
                onChange={(e) =>
                  setCreateForm((prev) => ({ ...prev, productName: e.target.value }))
                }
                placeholder={t('mes.work_order_page.ph_product_name')}
              />
            </div>
            <div>
              <label
                htmlFor='wo-product-code'
                style={styles.fieldLabel}
              >
                {t('mes.work_order_page.product_code')} *
              </label>
              <Input
                id='wo-product-code'
                value={createForm.productCode}
                onChange={(e) =>
                  setCreateForm((prev) => ({ ...prev, productCode: e.target.value }))
                }
                placeholder={t('mes.work_order_page.ph_product_code')}
              />
            </div>
            <div>
              <label
                htmlFor='wo-quantity'
                style={styles.fieldLabel}
              >
                {t('mes.work_order.k7')} *
              </label>
              <Input
                id='wo-quantity'
                type='number'
                min='0'
                value={createForm.plannedQuantity}
                onChange={(e) =>
                  setCreateForm((prev) => ({ ...prev, plannedQuantity: e.target.value }))
                }
                placeholder={t('mes.work_order_page.ph_quantity')}
              />
            </div>
            <div>
              <label
                htmlFor='wo-priority'
                style={styles.fieldLabel}
              >
                {t('mes.work_order.k15')}
              </label>
              <Select
                id='wo-priority'
                value={createForm.priority}
                onChange={(e) =>
                  setCreateForm((prev) => ({
                    ...prev,
                    priority: e.target.value as WorkOrderCreateForm['priority'],
                  }))
                }
                options={[
                  { value: 'high', label: t('mes.work_order_page.priority_high') },
                  { value: 'medium', label: t('mes.work_order_page.priority_medium') },
                  { value: 'low', label: t('mes.work_order_page.priority_low') },
                ]}
              />
            </div>
            <div>
              <label
                htmlFor='wo-work-station'
                style={styles.fieldLabel}
              >
                {t('mes.work_order_page.work_station')}
              </label>
              <Select
                id='wo-work-station'
                value={createForm.workStationId}
                onChange={(e) =>
                  setCreateForm((prev) => ({ ...prev, workStationId: e.target.value }))
                }
                options={[
                  { value: '', label: t('mes.work_order_page.work_station_none') },
                  ...workStationList.map((station) => ({
                    value: station.id,
                    label:
                      station.station_no || station.code
                        ? `${station.name} (${station.station_no || station.code})`
                        : station.name,
                  })),
                ]}
              />
            </div>
          </div>
          <div>
            <label
              htmlFor='wo-remark'
              style={styles.fieldLabel}
            >
              {t('mes.work_order.k30')}
            </label>
            <textarea
              id='wo-remark'
              rows={3}
              value={createForm.remark}
              onChange={(e) => setCreateForm((prev) => ({ ...prev, remark: e.target.value }))}
              placeholder={t('mes.work_order_page.ph_remark')}
              className={css.il34}
            />
          </div>
          <div>
            <label
              htmlFor='field-1'
              style={styles.fieldLabel}
            >
              {t('mes.work_order_page.attachments')}
            </label>
            <FileUpload
              id='field-1'
              value={attachments}
              onChange={setAttachments}
              multiple
              maxSize={20}
              accept='.pdf,.doc,.docx,.xls,.xlsx,.jpg,.jpeg,.png,.dwg,.zip'
              hint={t('mes.work_order_page.attachment_hint')}
              deferredUpload
            />
          </div>
          {createError && (
            <div
              role='alert'
              style={{
                color: 'var(--error-text)',
                fontSize: designTokens.typography.fontSize.scale['0.8125rem'],
              }}
            >
              {createError}
            </div>
          )}
        </div>
      </Modal>

      <ToastContainer
        toasts={toasts}
        onDismiss={(id) => setToasts((prev) => prev.filter((t) => t.id !== id))}
      />
    </>
  );
};

// 信息项组件
const InfoItem: React.FC<{ label: string; value: React.ReactNode }> = ({ label, value }) => (
  <div>
    <div className={css.il35}>{label}</div>
    <div className={css.il36}>{value}</div>
  </div>
);

export default MesWorkOrderPage;
