import { designTokens } from '@topems/tokens';
import React, { useState, useEffect, useMemo } from 'react';
import styles from './QmsNonconformanceRedesignPage.module.css';
import { useTranslation } from 'react-i18next';
import { useQuery, useMutation, useQueryClient } from '@tanstack/react-query';
import {
  Plus,
  Search,
  RefreshCw,
  Eye,
  Edit2,
  Trash2,
  AlertTriangle,
  Clock,
  CheckCircle,
  XCircle,
  Package,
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
import { issueApi } from '@/api/qms/issue';
import type { QualityIssue as ApiQualityIssue, CreateQualityIssueRequest } from '@/api/qms/types';

import '@/theme/redesign-tokens.css';
import '@/theme/redesign-global.css';

const QUERY_KEY = ['qms', 'nonconformance'];

// 详情/卡片重复样式（等价抽取，值不变）
const detailLabel: React.CSSProperties = {
  fontSize: 'var(--type-xs)',
  color: 'var(--text-secondary)',
};
const detailValue: React.CSSProperties = {
  fontSize: 'var(--type-sm)',
  fontWeight: 'var(--font-weight-medium)',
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
  fontSize: designTokens.typography.fontSize.scale['0.8125rem'],
  fontWeight: 500,
};

interface Nonconformance {
  id: string;
  nc_no: string;
  title: string;
  nc_type: 'product' | 'process' | 'material' | 'service';
  severity: 'minor' | 'major' | 'critical';
  status: 'open' | 'investigating' | 'contained' | 'resolved' | 'closed';
  product_name: string;
  batch_no: string;
  quantity: number;
  discovered_by: string;
  discovered_date: string;
  description: string;
  created_at: string;
}

// Mock 数据
// 将 API 返回的 QualityIssue 类型映射为页面使用的 Nonconformance 类型。
// 部分历史接口使用驼峰别名，收窄为可选字段（ApiQualityIssueCompat），避免 `as any`。
type NonconformanceTab = 'all' | 'open' | 'investigating' | 'contained' | 'resolved';
type ApiQualityIssueCompat = ApiQualityIssue & {
  nc_no?: string;
  issue_no?: string;
  nc_type?: string;
  name?: string;
  product_name?: string;
  batch_no?: string;
  quantity?: number;
  title?: string;
  description?: string;
  created_at?: string;
  discovered_by?: string;
  discovered_date?: string;
  productName?: string;
  batchNo?: string;
  reporter?: string;
  reporterName?: string;
  discoveredBy?: string;
  discoveredDate?: string;
  reported_date?: string;
};

const mapApiNonconformances = (apiIssues: ApiQualityIssueCompat[]): Nonconformance[] => {
  return apiIssues.map((issue, index) => ({
    id: issue.id,
    nc_no: issue.nc_no || issue.issue_no || `NC2026${String(index + 1).padStart(5, '0')}`,
    title: issue.title || issue.name || '-',
    nc_type: (issue.nc_type as Nonconformance['nc_type']) || 'product',
    severity: (issue.severity as Nonconformance['severity']) || 'major',
    status: (issue.status as Nonconformance['status']) || 'open',
    product_name: issue.product_name || issue.productName || '-',
    batch_no: issue.batch_no || issue.batchNo || '-',
    quantity: issue.quantity || 0,
    discovered_by: issue.discovered_by || issue.reporter || issue.discoveredBy || '-',
    discovered_date: issue.discovered_date || issue.discoveredDate || issue.reported_date || '-',
    description: issue.description || '',
    created_at: issue.created_at || new Date().toISOString(),
  }));
};

const QmsNonconformancePage: React.FC = () => {
  const { t } = useTranslation();
  const queryClient = useQueryClient();

  const statusConfig = useMemo(
    () => ({
      open: {
        label: t('qms.nonconformance_redesign.status_open'),
        variant: 'warning' as const,
        icon: AlertTriangle,
      },
      investigating: {
        label: t('qms.nonconformance_redesign.status_investigating'),
        variant: 'info' as const,
        icon: Clock,
      },
      contained: {
        label: t('qms.nonconformance_redesign.status_contained'),
        variant: 'amber' as const,
        icon: Package,
      },
      resolved: {
        label: t('qms.nonconformance_redesign.status_resolved'),
        variant: 'success' as const,
        icon: CheckCircle,
      },
      closed: {
        label: t('qms.nonconformance_redesign.status_closed'),
        variant: 'default' as const,
        icon: XCircle,
      },
    }),
    [t]
  );

  const typeConfig = useMemo(
    () => ({
      product: { label: t('qms.nonconformance_redesign.type_product'), variant: 'cyan' as const },
      process: { label: t('qms.nonconformance_redesign.type_process'), variant: 'info' as const },
      material: {
        label: t('qms.nonconformance_redesign.type_material'),
        variant: 'amber' as const,
      },
      service: {
        label: t('qms.nonconformance_redesign.type_service'),
        variant: 'default' as const,
      },
    }),
    [t]
  );

  const severityConfig = useMemo(
    () => ({
      minor: {
        label: t('qms.nonconformance_redesign.severity_minor'),
        variant: 'default' as const,
      },
      major: {
        label: t('qms.nonconformance_redesign.severity_major'),
        variant: 'warning' as const,
      },
      critical: {
        label: t('qms.nonconformance_redesign.severity_critical'),
        variant: 'error' as const,
      },
    }),
    [t]
  );

  const [activeTab, setActiveTab] = useState<NonconformanceTab>('all');
  const [searchQuery, setSearchQuery] = useState('');
  const [debouncedSearch, setDebouncedSearch] = useState('');
  const [severityFilter, setSeverityFilter] = useState<string>('all');
  const [currentPage, setCurrentPage] = useState(1);
  const [pageSize, setPageSize] = useState(10);

  const [detailDrawerOpen, setDetailDrawerOpen] = useState(false);
  const [selectedNc, setSelectedNc] = useState<Nonconformance | null>(null);
  const [createModalOpen, setCreateModalOpen] = useState(false);
  const [deleteTarget, setDeleteTarget] = useState<Nonconformance | null>(null);
  const [toasts, setToasts] = useState<Toast[]>([]);
  // API 失败时本地新建的记录（不入 react-query 缓存，保证列表可见）

  useEffect(() => {
    const timer = setTimeout(() => setDebouncedSearch(searchQuery.trim()), 300);
    return () => clearTimeout(timer);
  }, [searchQuery]);

  const { data, isLoading, error, refetch } = useQuery({
    queryKey: [...QUERY_KEY, currentPage, pageSize, debouncedSearch, severityFilter],
    queryFn: async () => {
      try {
        // 尝试调用真实 API（服务端分页）
        const params: { page: number; pageSize: number; search?: string; severity?: string } = {
          page: currentPage,
          pageSize,
        };
        if (debouncedSearch) {
          params.search = debouncedSearch;
        }
        if (severityFilter !== 'all') {
          params.severity = severityFilter;
        }
        const res = await issueApi.listIssues();
        const resData = res as unknown as
          | {
              data?: ApiQualityIssue[];
              list?: ApiQualityIssue[];
              items?: ApiQualityIssue[];
              total?: number;
            }
          | ApiQualityIssue[];
        let apiIssues: ApiQualityIssue[] = [];
        let total = 0;
        if (Array.isArray(resData)) {
          apiIssues = resData;
          total = resData.length;
        } else if (resData.data) {
          const dataObj = resData as {
            list?: ApiQualityIssue[];
            items?: ApiQualityIssue[];
            total?: number;
          };
          apiIssues = Array.isArray(resData.data)
            ? resData.data
            : dataObj.list || dataObj.items || [];
          total = dataObj.total || apiIssues.length;
        }
        if (Array.isArray(apiIssues)) {
          return { items: mapApiNonconformances(apiIssues), total };
        }
        throw new Error(
          t('qms.nonconformance_redesign.list_unexpected_shape', '不合格列表返回格式异常')
        );
      } catch (e) {
        console.error('[QMS Nonconformance] List API failed:', e);
        throw e instanceof Error
          ? e
          : new Error(t('qms.nonconformance_redesign.toast_list_fail', '不合格记录加载失败'));
      }
    },
  });

  const items = data?.items ?? [];

  const pushToast = (type: Toast['variant'], message: string) => {
    const id = Date.now().toString();
    setToasts((prev) => [...prev, { id, variant: type, message }]);
    setTimeout(() => setToasts((prev) => prev.filter((t) => t.id !== id)), 3000);
  };

  const deleteMutation = useMutation({
    mutationFn: async (id: string) => {
      await issueApi.deleteIssue(id);
      return id;
    },
    onSuccess: () => {
      queryClient.invalidateQueries({ queryKey: QUERY_KEY });
      setDeleteTarget(null);
      pushToast('success', t('qms.nonconformance_redesign.toast_delete_success'));
    },
    onError: () => {
      pushToast('error', t('qms.nonconformance_redesign.toast_delete_fail'));
    },
  });

  const createMutation = useMutation({
    mutationFn: async (data: Partial<Nonconformance>) => {
      await issueApi.createIssue({
        issue_no: data.nc_no,
        title: data.title,
        description: data.description,
        severity: data.severity,
        category: data.nc_type,
        status: data.status,
        assignee: data.discovered_by,
      } as unknown as CreateQualityIssueRequest);
      return data;
    },
    onSuccess: () => {
      queryClient.invalidateQueries({ queryKey: QUERY_KEY });
      setCurrentPage(1);
      setSearchQuery('');
      setDebouncedSearch('');
      setSeverityFilter('all');
      setCreateModalOpen(false);
      pushToast('success', t('qms.nonconformance_redesign.toast_create_success'));
    },
    onError: () => {
      pushToast('error', t('qms.nonconformance_redesign.toast_create_fail'));
    },
  });

  const updateMutation = useMutation({
    mutationFn: async ({ id, data }: { id: string; data: Partial<Nonconformance> }) => {
      await issueApi.updateIssue(id, {
        title: data.title,
        description: data.description,
        severity: data.severity,
        status: data.status,
        assignee: data.discovered_by,
      } as unknown as CreateQualityIssueRequest);
      return { id, data };
    },
    onSuccess: ({ id, data }) => {
      queryClient.setQueriesData(
        { queryKey: QUERY_KEY },
        (old: { items?: Nonconformance[] } | undefined) => {
          if (!old?.items) return old;
          return {
            ...old,
            items: old.items.map((i) => (i.id === id ? { ...i, ...data } : i)),
          };
        }
      );
      queryClient.invalidateQueries({ queryKey: QUERY_KEY });
      setCreateModalOpen(false);
      pushToast('success', t('qms.nonconformance_redesign.toast_update_success'));
    },
    onError: () => {
      pushToast('error', t('qms.nonconformance_redesign.toast_update_fail'));
    },
  });

  // 服务端分页：直接使用 API 返回的数据，不再本地筛选和分页
  const filteredItems = items;
  const totalItems = data?.total ?? 0;
  const totalPages = Math.max(1, Math.ceil(totalItems / pageSize));
  const pagedItems = filteredItems;

  useEffect(() => {
    setCurrentPage(1);
  }, [activeTab, severityFilter, debouncedSearch]);

  const stats = useMemo(() => {
    return {
      total: items.length,
      open: items.filter((i) => i.status === 'open' || i.status === 'investigating').length,
      critical: items.filter((i) => i.severity === 'critical').length,
      resolved: items.filter((i) => i.status === 'resolved' || i.status === 'closed').length,
    };
  }, [items]);

  const tabsConfig = useMemo(
    () => [
      { id: 'all', label: t('qms.nonconformance_redesign.tab_all') },
      {
        id: 'open',
        label: t('qms.nonconformance_redesign.tab_open'),
        badge: items.filter((i) => i.status === 'open').length,
      },
      {
        id: 'investigating',
        label: t('qms.nonconformance_redesign.tab_investigating'),
        badge: items.filter((i) => i.status === 'investigating').length,
      },
      {
        id: 'contained',
        label: t('qms.nonconformance_redesign.tab_contained'),
        badge: items.filter((i) => i.status === 'contained').length,
      },
      {
        id: 'resolved',
        label: t('qms.nonconformance_redesign.tab_resolved'),
        badge: items.filter((i) => i.status === 'resolved').length,
      },
    ],
    [items, t]
  );

  const columns: DataTableColumn<Nonconformance>[] = useMemo(
    () => [
      {
        key: 'nc_no',
        header: t('qms.nonconformance_redesign.col_nc_no'),
        sortable: true,
        render: (row) => <span className={styles.il1}>{row.nc_no}</span>,
      },
      {
        key: 'title',
        header: t('qms.nonconformance_redesign.col_title'),
        render: (row) => (
          <div>
            <div className={styles.il2}>{row.title}</div>
            <div className={styles.il3}>
              {row.product_name} / {row.batch_no}
            </div>
          </div>
        ),
      },
      {
        key: 'nc_type',
        header: t('qms.nonconformance_redesign.col_type'),
        align: 'center',
        render: (row) => {
          const config = typeConfig[row.nc_type] || typeConfig.product;
          return <Badge variant={config.variant}>{config.label}</Badge>;
        },
      },
      {
        key: 'severity',
        header: t('qms.nonconformance_redesign.col_severity'),
        align: 'center',
        render: (row) => {
          const config = severityConfig[row.severity] || severityConfig.minor;
          return <Badge variant={config.variant}>{config.label}</Badge>;
        },
      },
      {
        key: 'quantity',
        header: t('qms.nonconformance_redesign.col_quantity'),
        align: 'right',
        render: (row) => <span>{row.quantity.toLocaleString()}</span>,
      },
      {
        key: 'discovered_by',
        header: t('qms.nonconformance_redesign.col_discovered_by'),
      },
      {
        key: 'discovered_date',
        header: t('qms.nonconformance_redesign.col_discovered_date'),
        sortable: true,
      },
      {
        key: 'status',
        header: t('qms.nonconformance_redesign.col_status'),
        align: 'center',
        render: (row) => {
          const config = statusConfig[row.status] || statusConfig.open;
          return <Badge variant={config.variant}>{config.label}</Badge>;
        },
      },
      {
        key: 'actions',
        header: t('qms.nonconformance_redesign.col_actions'),
        align: 'right',
        render: (row) => (
          <div className={styles.il4}>
            <Button
              variant='ghost'
              size='sm'
              leftIcon={<Eye size={14} />}
              onClick={() => {
                setSelectedNc(row);
                setDetailDrawerOpen(true);
              }}
            >
              {t('qms.nonconformance_redesign.action_detail')}
            </Button>
            <Button
              variant='ghost'
              size='sm'
              leftIcon={<Edit2 size={14} />}
              onClick={() => {
                setSelectedNc(row);
                setCreateModalOpen(true);
              }}
            >
              {t('qms.nonconformance_redesign.action_edit')}
            </Button>
            <Button
              variant='ghost'
              size='sm'
              leftIcon={<Trash2 size={14} />}
              onClick={() => setDeleteTarget(row)}
            >
              {t('qms.nonconformance_redesign.action_delete')}
            </Button>
          </div>
        ),
      },
    ],
    [setSelectedNc, setDetailDrawerOpen, setCreateModalOpen, setDeleteTarget, t]
  );

  return (
    <>
      <ListPageTemplate<Nonconformance>
        header={{
          title: t('qms.nonconformance_redesign.header_title'),
          subtitle: t('qms.nonconformance_redesign.header_subtitle'),
          breadcrumbs: [
            { label: t('qms.nonconformance_redesign.breadcrumb_home'), href: '/dashboard' },
            { label: t('qms.nonconformance_redesign.breadcrumb_qms') },
            { label: t('qms.nonconformance_redesign.breadcrumb_nc') },
          ],
        }}
        toolbar={
          <>
            <div className={styles.il5}>
              <Input
                placeholder={t('qms.nonconformance_redesign.search_placeholder')}
                value={searchQuery}
                onChange={(e) => setSearchQuery(e.target.value)}
                leftIcon={<Search size={16} />}
                className={styles.il6}
              />
              <Select
                value={severityFilter}
                onChange={(e) => setSeverityFilter(e.target.value)}
                options={[
                  { value: 'all', label: t('qms.nonconformance_redesign.severity_filter_all') },
                  { value: 'minor', label: t('qms.nonconformance_redesign.severity_minor') },
                  { value: 'major', label: t('qms.nonconformance_redesign.severity_major') },
                  { value: 'critical', label: t('qms.nonconformance_redesign.severity_critical') },
                ]}
                className={styles.il7}
              />
            </div>
            <div style={rowGap2}>
              <Button
                variant='ghost'
                leftIcon={<RefreshCw size={16} />}
                onClick={() => refetch()}
              >
                {t('qms.nonconformance_redesign.refresh')}
              </Button>
              <Button
                variant='primary'
                leftIcon={<Plus size={16} />}
                onClick={() => {
                  setSelectedNc(null);
                  setCreateModalOpen(true);
                }}
              >
                {t('qms.nonconformance_redesign.create')}
              </Button>
            </div>
          </>
        }
        columns={columns}
        data={pagedItems}
        rowKey='id'
        loading={isLoading}
        error={error ? (error as Error).message : null}
        emptyTitle={t('qms.nonconformance_redesign.empty_title')}
        emptyDescription={t('qms.nonconformance_redesign.empty_description')}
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
              label={t('qms.nonconformance_redesign.stat_total')}
              value={stats.total}
              icon={AlertTriangle}
              accent='cyan'
            />
            <StatTile
              loading={isLoading}
              label={t('qms.nonconformance_redesign.stat_open')}
              value={stats.open}
              icon={Clock}
              accent='warning'
            />
            <StatTile
              loading={isLoading}
              label={t('qms.nonconformance_redesign.stat_critical')}
              value={stats.critical}
              icon={XCircle}
              accent='error'
            />
            <StatTile
              loading={isLoading}
              label={t('qms.nonconformance_redesign.stat_resolved')}
              value={stats.resolved}
              icon={CheckCircle}
              accent='success'
            />
          </div>
        }
      >
        <Tabs
          tabs={tabsConfig}
          activeTab={activeTab}
          onChange={(id) => setActiveTab(id as NonconformanceTab)}
        />
      </ListPageTemplate>

      {
        <div className={styles.il8}>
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

      {/* 不合格单详情抽屉 */}
      <Drawer
        open={detailDrawerOpen}
        onClose={() => {
          setDetailDrawerOpen(false);
          setSelectedNc(null);
        }}
        title={t('qms.nonconformance_redesign.drawer_title')}
        size='lg'
      >
        {selectedNc && (
          <div style={colGap4}>
            <Card>
              <div className={styles.il9}>
                <div>
                  <div style={detailLabel}>{selectedNc.nc_no}</div>
                  <div className={styles.il10}>{selectedNc.title}</div>
                </div>
                <div style={rowGap2}>
                  <Badge variant={severityConfig[selectedNc.severity]?.variant || 'default'}>
                    {severityConfig[selectedNc.severity]?.label ||
                      t('qms.nonconformance_redesign.unknown')}
                  </Badge>
                  <Badge variant={statusConfig[selectedNc.status]?.variant || 'default'}>
                    {statusConfig[selectedNc.status]?.label ||
                      t('qms.nonconformance_redesign.unknown')}
                  </Badge>
                </div>
              </div>
            </Card>

            <Card title={t('qms.nonconformance_redesign.card_problem_desc')}>
              <p className={styles.il11}>{selectedNc.description}</p>
            </Card>

            <Card title={t('qms.nonconformance_redesign.card_basic_info')}>
              <div className={styles.il12}>
                <div>
                  <div style={detailLabel}>
                    {t('qms.nonconformance_redesign.drawer_product_name')}
                  </div>
                  <div style={detailValue}>{selectedNc.product_name}</div>
                </div>
                <div>
                  <div style={detailLabel}>{t('qms.nonconformance_redesign.drawer_batch_no')}</div>
                  <div className={styles.il13}>{selectedNc.batch_no}</div>
                </div>
                <div>
                  <div style={detailLabel}>{t('qms.nonconformance_redesign.col_quantity')}</div>
                  <div style={detailValue}>{selectedNc.quantity.toLocaleString()}</div>
                </div>
                <div>
                  <div style={detailLabel}>
                    {t('qms.nonconformance_redesign.col_discovered_by')}
                  </div>
                  <div style={detailValue}>{selectedNc.discovered_by}</div>
                </div>
                <div>
                  <div style={detailLabel}>
                    {t('qms.nonconformance_redesign.col_discovered_date')}
                  </div>
                  <div className={styles.il14}>{selectedNc.discovered_date}</div>
                </div>
                <div>
                  <div style={detailLabel}>
                    {t('qms.nonconformance_redesign.drawer_created_at')}
                  </div>
                  <div className={styles.il15}>{formatDateTime(selectedNc.created_at)}</div>
                </div>
              </div>
            </Card>

            <Card title={t('qms.nonconformance_redesign.card_category')}>
              <div className={styles.il16}>
                <Tag variant='default'>
                  {typeConfig[selectedNc.nc_type]?.label ||
                    t('qms.nonconformance_redesign.unknown')}
                </Tag>
                <Tag variant='default'>
                  {severityConfig[selectedNc.severity]?.label ||
                    t('qms.nonconformance_redesign.unknown')}{' '}
                  {t('qms.nonconformance_redesign.severity_suffix')}
                </Tag>
              </div>
            </Card>
          </div>
        )}
      </Drawer>

      {/* 新建/编辑不合格单弹窗 */}
      <Modal
        open={createModalOpen}
        onClose={() => setCreateModalOpen(false)}
        title={
          selectedNc
            ? t('qms.nonconformance_redesign.modal_edit_title')
            : t('qms.nonconformance_redesign.create')
        }
        size='lg'
        footer={
          <>
            <Button
              variant='ghost'
              onClick={() => setCreateModalOpen(false)}
            >
              {t('qms.nonconformance_redesign.cancel')}
            </Button>
            <Button
              variant='primary'
              onClick={() => {
                const formData: Partial<Nonconformance> = {
                  nc_no: `NC2026${Date.now().toString().slice(-5)}`,
                  title: (document.getElementById('field-1') as HTMLInputElement)?.value || '',
                  nc_type:
                    ((document.getElementById('field-2') as HTMLSelectElement)
                      ?.value as Nonconformance['nc_type']) || 'product',
                  severity:
                    ((document.getElementById('field-3') as HTMLSelectElement)
                      ?.value as Nonconformance['severity']) || 'minor',
                  status: selectedNc?.status || 'open',
                  product_name:
                    (document.getElementById('field-4') as HTMLInputElement)?.value || '',
                  batch_no: '',
                  quantity: Number(
                    (document.getElementById('field-5') as HTMLInputElement)?.value || 0
                  ),
                  discovered_by: 'apitest',
                  discovered_date: new Date().toISOString().slice(0, 10),
                  description:
                    (document.getElementById('field-6') as HTMLTextAreaElement)?.value || '',
                };
                if (selectedNc) {
                  updateMutation.mutate({ id: selectedNc.id, data: formData });
                } else {
                  createMutation.mutate(formData);
                }
              }}
            >
              {selectedNc
                ? t('qms.nonconformance_redesign.modal_save')
                : t('qms.nonconformance_redesign.modal_submit_create')}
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
              {t('qms.nonconformance_redesign.field_title_label')}
            </label>
            <Input
              id='field-1'
              placeholder={t('qms.nonconformance_redesign.field_title_placeholder')}
              defaultValue={selectedNc?.title}
            />
          </div>
          <div className={styles.il17}>
            <div>
              <label
                htmlFor='field-2'
                style={sectionTitle}
              >
                {t('qms.nonconformance_redesign.field_type_label')}
              </label>
              <Select
                id='field-2'
                defaultValue={selectedNc?.nc_type || 'product'}
                options={[
                  { value: 'product', label: t('qms.nonconformance_redesign.type_product') },
                  { value: 'process', label: t('qms.nonconformance_redesign.type_process') },
                  { value: 'material', label: t('qms.nonconformance_redesign.type_material') },
                  { value: 'service', label: t('qms.nonconformance_redesign.type_service') },
                ]}
              />
            </div>
            <div>
              <label
                htmlFor='field-3'
                style={sectionTitle}
              >
                {t('qms.nonconformance_redesign.field_severity_label')}
              </label>
              <Select
                id='field-3'
                defaultValue={selectedNc?.severity || 'minor'}
                options={[
                  { value: 'minor', label: t('qms.nonconformance_redesign.severity_minor') },
                  { value: 'major', label: t('qms.nonconformance_redesign.severity_major') },
                  { value: 'critical', label: t('qms.nonconformance_redesign.severity_critical') },
                ]}
              />
            </div>
            <div>
              <label
                htmlFor='field-4'
                style={sectionTitle}
              >
                {t('qms.nonconformance_redesign.drawer_product_name')}
              </label>
              <Input
                id='field-4'
                placeholder={t('qms.nonconformance_redesign.field_product_placeholder')}
                defaultValue={selectedNc?.product_name}
              />
            </div>
            <div>
              <label
                htmlFor='field-5'
                style={sectionTitle}
              >
                {t('qms.nonconformance_redesign.col_quantity')}
              </label>
              <Input
                id='field-5'
                type='number'
                placeholder={t('qms.nonconformance_redesign.field_quantity_placeholder')}
                defaultValue={selectedNc?.quantity}
              />
            </div>
          </div>
          <div>
            <label
              htmlFor='field-6'
              style={sectionTitle}
            >
              {t('qms.nonconformance_redesign.field_detail_label')}
            </label>
            <textarea
              id='field-6'
              rows={3}
              placeholder={t('qms.nonconformance_redesign.field_detail_placeholder')}
              defaultValue={selectedNc?.description}
              className={styles.il18}
            />
          </div>
        </div>
      </Modal>

      {/* 删除确认弹窗 */}
      <Modal
        open={!!deleteTarget}
        onClose={() => setDeleteTarget(null)}
        title={t('qms.nonconformance_redesign.delete_title')}
        size='sm'
        footer={
          <>
            <Button
              variant='ghost'
              onClick={() => setDeleteTarget(null)}
            >
              {t('qms.nonconformance_redesign.cancel')}
            </Button>
            <Button
              variant='danger'
              loading={deleteMutation.isPending}
              onClick={() => deleteTarget && deleteMutation.mutate(deleteTarget.id)}
            >
              {t('qms.nonconformance_redesign.delete_confirm')}
            </Button>
          </>
        }
      >
        <p className={styles.il19}>
          {t('qms.nonconformance_redesign.delete_message', { nc_no: deleteTarget?.nc_no })}
        </p>
      </Modal>

      <ToastContainer
        toasts={toasts}
        onDismiss={(id) => setToasts((prev) => prev.filter((t) => t.id !== id))}
      />
    </>
  );
};

export default QmsNonconformancePage;
