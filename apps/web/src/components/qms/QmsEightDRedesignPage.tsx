import { designTokens } from '@topems/tokens';
import React, { useState, useEffect, useMemo } from 'react';
import styles from './QmsEightDRedesignPage.module.css';
import { useTranslation } from 'react-i18next';
import { useQuery, useMutation, useQueryClient } from '@tanstack/react-query';
import {
  Plus,
  Search,
  RefreshCw,
  Eye,
  Edit2,
  Trash2,
  FileText,
  Clock,
  CheckCircle,
  AlertTriangle,
  User,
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
import { eightDApi } from '@/api/qms/eightD';
import { ensureApiSuccess } from '@/utils/apiResult';
import type { EightDReport as ApiEightDReport } from '@/api/qms/types';

import '@/theme/redesign-tokens.css';
import '@/theme/redesign-global.css';

const QUERY_KEY = ['qms', 'eight-d'];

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

/** 字段与后端 qms::models::EightDReport（qms.qa_eightd_reports）逐项对齐 */
interface EightDReport {
  id: string;
  report_no: string;
  title: string;
  /** 后端词表：initiated/in_progress/containment/root_cause/permanent_action/verified/closed/cancelled */
  status: string;
  severity: 'minor' | 'major' | 'critical';
  priority?: string;
  /** 后端 d2_problem_description */
  problem_description?: string;
  /** 后端 assignee（责任人）；旧页面写作 owner，该列在表中不存在 */
  assignee?: string;
  due_date?: string;
  created_at: string;
}

// Mock 数据
// 将 API 返回的 EightDReport 类型映射为页面使用的 EightDReport 类型。
// 部分历史接口使用驼峰别名，收窄为可选字段（ApiEightDReportCompat），避免 `as any`。
type EightDTab = 'all' | 'in_progress' | 'closed';
type BadgeVariant = 'warning' | 'amber' | 'info' | 'cyan' | 'success' | 'default' | 'error';
type ApiEightDReportCompat = ApiEightDReport & {
  report_no?: string;
  reportNo?: string;
  title?: string;
  name?: string;
  status?: string;
  severity?: string;
  priority?: string;
  d2_problem_description?: string;
  problemDescription?: string;
  assignee?: string;
  due_date?: string;
  dueDate?: string;
  created_at?: string;
};

const mapApiEightDReports = (apiReports: ApiEightDReportCompat[]): EightDReport[] => {
  return apiReports.map((r, index) => ({
    id: r.id,
    report_no: r.report_no || r.reportNo || `8D${String(index + 1).padStart(5, '0')}`,
    title: r.title || r.name || '-',
    status: r.status || 'initiated',
    severity: (r.severity as EightDReport['severity']) || 'major',
    priority: r.priority,
    problem_description: r.d2_problem_description || r.problemDescription,
    assignee: r.assignee,
    due_date: r.due_date || r.dueDate,
    created_at: r.created_at || new Date().toISOString(),
  }));
};

const QmsEightDRedesignPage: React.FC = () => {
  const { t } = useTranslation();
  const queryClient = useQueryClient();

  const statusConfig = useMemo<
    Record<string, { label: string; variant: BadgeVariant; step: number }>
  >(
    () => ({
      initiated: { label: t('qms.eight_d_redesign.status_initiated'), variant: 'warning', step: 1 },
      in_progress: {
        label: t('qms.eight_d_redesign.status_in_progress'),
        variant: 'warning',
        step: 2,
      },
      containment: {
        label: t('qms.eight_d_redesign.status_containment'),
        variant: 'amber',
        step: 3,
      },
      root_cause: { label: t('qms.eight_d_redesign.status_root_cause'), variant: 'info', step: 4 },
      permanent_action: {
        label: t('qms.eight_d_redesign.status_permanent_action'),
        variant: 'info',
        step: 5,
      },
      verified: { label: t('qms.eight_d_redesign.status_verified'), variant: 'cyan', step: 6 },
      closed: { label: t('qms.eight_d_redesign.status_closed'), variant: 'success', step: 8 },
      cancelled: {
        label: t('qms.eight_d_redesign.status_cancelled'),
        variant: 'default',
        step: 0,
      },
    }),
    [t]
  );

  const severityConfig = useMemo(
    () => ({
      minor: { label: t('qms.eight_d_redesign.severity_minor'), variant: 'default' as const },
      major: { label: t('qms.eight_d_redesign.severity_major'), variant: 'warning' as const },
      critical: { label: t('qms.eight_d_redesign.severity_critical'), variant: 'error' as const },
    }),
    [t]
  );

  const [activeTab, setActiveTab] = useState<EightDTab>('all');
  const [searchQuery, setSearchQuery] = useState('');
  const [debouncedSearch, setDebouncedSearch] = useState('');
  const [severityFilter, setSeverityFilter] = useState<string>('all');
  const [currentPage, setCurrentPage] = useState(1);
  const [pageSize, setPageSize] = useState(10);

  const [detailDrawerOpen, setDetailDrawerOpen] = useState(false);
  const [selectedReport, setSelectedReport] = useState<EightDReport | null>(null);
  const [createModalOpen, setCreateModalOpen] = useState(false);
  const [deleteTarget, setDeleteTarget] = useState<EightDReport | null>(null);
  const [toasts, setToasts] = useState<Toast[]>([]);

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
        const res = await eightDApi.listEightDReports();
        const resData = res as unknown as
          | {
              data?: ApiEightDReport[];
              list?: ApiEightDReport[];
              items?: ApiEightDReport[];
              total?: number;
            }
          | ApiEightDReport[];
        let apiReports: ApiEightDReport[] = [];
        let total = 0;
        if (Array.isArray(resData)) {
          apiReports = resData;
          total = resData.length;
        } else if (resData.data) {
          const dataObj = resData as {
            list?: ApiEightDReport[];
            items?: ApiEightDReport[];
            total?: number;
          };
          apiReports = Array.isArray(resData.data)
            ? resData.data
            : dataObj.list || dataObj.items || [];
          total = dataObj.total || apiReports.length;
        }
        if (Array.isArray(apiReports)) {
          return { reports: mapApiEightDReports(apiReports), total };
        }
        throw new Error(t('qms.eight_d_redesign.list_unexpected_shape', '8D 报告列表返回格式异常'));
      } catch (e) {
        console.error('[QMS 8D Reports] List API failed:', e);
        throw e instanceof Error
          ? e
          : new Error(t('qms.eight_d_redesign.toast_list_fail', '8D 报告加载失败'));
      }
    },
  });

  const reports = data?.reports ?? [];

  const pushToast = (type: Toast['variant'], message: string) => {
    const id = Date.now().toString();
    setToasts((prev) => [...prev, { id, variant: type, message }]);
    setTimeout(() => setToasts((prev) => prev.filter((t) => t.id !== id)), 3000);
  };

  const deleteMutation = useMutation({
    mutationFn: async (id: string) => {
      // 真实软删（DELETE /qms/eightd/{id}）：此前是 setTimeout 后直接返回 id，
      // 弹「删除成功」但记录仍在，刷新即复现。
      ensureApiSuccess(
        await eightDApi.deleteEightDReport(id),
        t('qms.eight_d_redesign.toast_delete_fail')
      );
      return id;
    },
    onSuccess: () => {
      queryClient.invalidateQueries({ queryKey: QUERY_KEY });
      setDeleteTarget(null);
      pushToast('success', t('qms.eight_d_redesign.toast_delete_success'));
    },
    onError: (error: unknown) => {
      pushToast(
        'error',
        error instanceof Error && error.message
          ? error.message
          : t('qms.eight_d_redesign.toast_delete_fail')
      );
    },
  });

  const createMutation = useMutation({
    mutationFn: async (data: Partial<EightDReport>) => {
      // 只提交后端 CreateEightDRequest 接收的字段（report_no 由后端生成；
      // 8D 表没有 product/customer/source/current_step/owner 列，旧提交会被 serde 静默丢弃）
      ensureApiSuccess(
        await eightDApi.createEightDReport({
          reportNo: '',
          title: data.title || '',
          problemDescription: data.problem_description || '',
          severity: data.severity || 'minor',
          priority: data.priority,
          assignee: data.assignee,
          dueDate: data.due_date,
        }),
        t('qms.eight_d_redesign.toast_create_fail')
      );
      return data;
    },
    onSuccess: () => {
      queryClient.invalidateQueries({ queryKey: QUERY_KEY });
      setCreateModalOpen(false);
      pushToast('success', t('qms.eight_d_redesign.toast_create_success'));
    },
    onError: () => {
      pushToast('error', t('qms.eight_d_redesign.toast_create_fail'));
    },
  });

  const updateMutation = useMutation({
    mutationFn: async ({ id, data }: { id: string; data: Partial<EightDReport> }) => {
      // 只提交后端 UpdateEightDRequest 接收的字段（status 推进走 8D 步骤端点，不在本表单）
      ensureApiSuccess(
        await eightDApi.updateEightDReport(id, {
          title: data.title,
          problemDescription: data.problem_description,
          severity: data.severity,
          priority: data.priority,
          assignee: data.assignee,
          dueDate: data.due_date,
        }),
        t('qms.eight_d_redesign.toast_update_fail')
      );
      return { id, data };
    },
    onSuccess: () => {
      queryClient.invalidateQueries({ queryKey: QUERY_KEY });
      setCreateModalOpen(false);
      pushToast('success', t('qms.eight_d_redesign.toast_update_success'));
    },
    onError: () => {
      pushToast('error', t('qms.eight_d_redesign.toast_update_fail'));
    },
  });

  // 服务端分页：直接使用 API 返回的数据，不再本地筛选和分页
  const filteredReports = reports;
  const totalItems = data?.total || 0;
  const totalPages = Math.max(1, Math.ceil(totalItems / pageSize));
  const pagedReports = filteredReports;

  useEffect(() => {
    setCurrentPage(1);
  }, [activeTab, severityFilter, debouncedSearch]);

  const stats = useMemo(() => {
    return {
      total: reports.length,
      inProgress: reports.filter((r) => r.status !== 'closed' && r.status !== 'cancelled').length,
      closed: reports.filter((r) => r.status === 'closed').length,
      critical: reports.filter(
        (r) => r.severity === 'critical' && r.status !== 'closed' && r.status !== 'cancelled'
      ).length,
    };
  }, [reports]);

  const tabsConfig = useMemo(
    () => [
      { id: 'all', label: t('qms.eight_d_redesign.tab_all') },
      {
        id: 'in_progress',
        label: t('qms.eight_d_redesign.tab_in_progress'),
        badge: stats.inProgress,
      },
      { id: 'closed', label: t('qms.eight_d_redesign.tab_closed'), badge: stats.closed },
    ],
    [stats, t]
  );

  const columns: DataTableColumn<EightDReport>[] = useMemo(
    () => [
      {
        key: 'report_no',
        header: t('qms.eight_d_redesign.col_report_no'),
        sortable: true,
        render: (row) => <span className={styles.il1}>{row.report_no}</span>,
      },
      {
        key: 'title',
        header: t('qms.eight_d_redesign.col_title'),
        render: (row) => (
          <div>
            <div className={styles.il2}>{row.title}</div>
            <div className={styles.il3}>{row.problem_description || '-'}</div>
          </div>
        ),
      },
      {
        key: 'severity',
        header: t('qms.eight_d_redesign.col_severity'),
        align: 'center',
        render: (row) => {
          const config = severityConfig[row.severity] || severityConfig.minor;
          return <Badge variant={config.variant}>{config.label}</Badge>;
        },
      },
      {
        key: 'priority',
        header: t('qms.eight_d_redesign.col_priority'),
        align: 'center',
        render: (row) => <span className={styles.il4}>{row.priority || '-'}</span>,
      },
      {
        key: 'assignee',
        header: t('qms.eight_d_redesign.col_owner'),
        render: (row) => (
          <div className={styles.il6}>
            <User
              size={14}
              className={styles.il7}
            />
            <span>{row.assignee || '-'}</span>
          </div>
        ),
      },
      {
        key: 'due_date',
        header: t('qms.eight_d_redesign.col_due_date'),
        sortable: true,
        render: (row) => (
          <span
            style={{
              color:
                row.status !== 'closed' &&
                row.status !== 'cancelled' &&
                row.due_date &&
                new Date(row.due_date) < new Date()
                  ? 'var(--error-500)'
                  : 'inherit',
            }}
          >
            {row.due_date ? row.due_date.slice(0, 10) : '-'}
          </span>
        ),
      },
      {
        key: 'status',
        header: t('qms.eight_d_redesign.col_status'),
        align: 'center',
        render: (row) => {
          const config = statusConfig[row.status] || statusConfig.initiated;
          return <Badge variant={config.variant}>{config.label}</Badge>;
        },
      },
      {
        key: 'actions',
        header: t('qms.eight_d_redesign.col_actions'),
        align: 'right',
        render: (row) => (
          <div className={styles.il8}>
            <Button
              variant='ghost'
              size='sm'
              leftIcon={<Eye size={14} />}
              onClick={() => {
                setSelectedReport(row);
                setDetailDrawerOpen(true);
              }}
            >
              {t('qms.eight_d_redesign.action_detail')}
            </Button>
            <Button
              variant='ghost'
              size='sm'
              leftIcon={<Edit2 size={14} />}
              onClick={() => {
                setSelectedReport(row);
                setCreateModalOpen(true);
              }}
            >
              {t('qms.eight_d_redesign.action_edit')}
            </Button>
            <Button
              variant='ghost'
              size='sm'
              leftIcon={<Trash2 size={14} />}
              onClick={() => setDeleteTarget(row)}
            >
              {t('qms.eight_d_redesign.action_delete')}
            </Button>
          </div>
        ),
      },
    ],
    [setSelectedReport, setDetailDrawerOpen, setCreateModalOpen, setDeleteTarget, t]
  );

  return (
    <>
      <ListPageTemplate<EightDReport>
        header={{
          title: t('qms.eight_d_redesign.header_title'),
          subtitle: t('qms.eight_d_redesign.header_subtitle'),
          breadcrumbs: [
            { label: t('qms.eight_d_redesign.breadcrumb_home'), href: '/dashboard' },
            { label: t('qms.eight_d_redesign.breadcrumb_qms') },
            { label: t('qms.eight_d_redesign.breadcrumb_eight_d') },
          ],
        }}
        toolbar={
          <>
            <div className={styles.il9}>
              <Input
                placeholder={t('qms.eight_d_redesign.search_placeholder')}
                value={searchQuery}
                onChange={(e) => setSearchQuery(e.target.value)}
                leftIcon={<Search size={16} />}
                className={styles.il10}
              />
              <Select
                value={severityFilter}
                onChange={(e) => setSeverityFilter(e.target.value)}
                options={[
                  { value: 'all', label: t('qms.eight_d_redesign.severity_filter_all') },
                  { value: 'minor', label: t('qms.eight_d_redesign.severity_minor') },
                  { value: 'major', label: t('qms.eight_d_redesign.severity_major') },
                  { value: 'critical', label: t('qms.eight_d_redesign.severity_critical') },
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
                {t('qms.eight_d_redesign.refresh')}
              </Button>
              <Button
                variant='primary'
                leftIcon={<Plus size={16} />}
                onClick={() => {
                  setSelectedReport(null);
                  setCreateModalOpen(true);
                }}
              >
                {t('qms.eight_d_redesign.create')}
              </Button>
            </div>
          </>
        }
        columns={columns}
        data={pagedReports}
        rowKey='id'
        loading={isLoading}
        error={reports.length === 0 && error ? (error as Error).message : null}
        emptyTitle={t('qms.eight_d_redesign.empty_title')}
        emptyDescription={t('qms.eight_d_redesign.empty_description')}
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
              label={t('qms.eight_d_redesign.stat_total')}
              value={stats.total}
              icon={FileText}
              accent='cyan'
            />
            <StatTile
              loading={isLoading}
              label={t('qms.eight_d_redesign.tab_in_progress')}
              value={stats.inProgress}
              icon={Clock}
              accent='warning'
            />
            <StatTile
              loading={isLoading}
              label={t('qms.eight_d_redesign.tab_closed')}
              value={stats.closed}
              icon={CheckCircle}
              accent='success'
            />
            <StatTile
              loading={isLoading}
              label={t('qms.eight_d_redesign.stat_critical_open')}
              value={stats.critical}
              icon={AlertTriangle}
              accent='error'
            />
          </div>
        }
      >
        <Tabs
          tabs={tabsConfig}
          activeTab={activeTab}
          onChange={(id) => setActiveTab(id as EightDTab)}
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

      {/* 8D 报告详情抽屉 */}
      <Drawer
        open={detailDrawerOpen}
        onClose={() => {
          setDetailDrawerOpen(false);
          setSelectedReport(null);
        }}
        title={t('qms.eight_d_redesign.drawer_title')}
        size='lg'
      >
        {selectedReport && (
          <div style={colGap4}>
            <Card>
              <div className={styles.il13}>
                <div>
                  <div style={detailLabel}>{selectedReport.report_no}</div>
                  <div className={styles.il14}>{selectedReport.title}</div>
                </div>
                <div style={rowGap2}>
                  <Badge variant={severityConfig[selectedReport.severity]?.variant || 'default'}>
                    {severityConfig[selectedReport.severity]?.label ||
                      t('qms.eight_d_redesign.unknown')}
                  </Badge>
                  <Badge variant={statusConfig[selectedReport.status]?.variant || 'default'}>
                    {statusConfig[selectedReport.status]?.label ||
                      t('qms.eight_d_redesign.unknown')}
                  </Badge>
                </div>
              </div>
            </Card>

            {/* 8D 步骤进度 */}
            <Card title={t('qms.eight_d_redesign.drawer_steps_title')}>
              <div className={styles.il15}>
                <div className={styles.il16}>
                  {t('qms.eight_d_redesign.drawer_current_step')}
                  {statusConfig[selectedReport.status]?.label || t('qms.eight_d_redesign.unknown')}
                </div>
                <div className={styles.il17}>
                  {[1, 2, 3, 4, 5, 6, 7, 8].map((step) => (
                    <div
                      key={step}
                      style={{
                        flex: 1,
                        height: 6,
                        borderRadius: 'var(--radius-lg, 12px)',
                        backgroundColor:
                          step <= (statusConfig[selectedReport.status]?.step || 1)
                            ? 'var(--accent-primary)'
                            : 'var(--surface-3)',
                      }}
                    />
                  ))}
                </div>
                <div className={styles.il18}>
                  <span>D1</span>
                  <span>D2</span>
                  <span>D3</span>
                  <span>D4</span>
                  <span>D5</span>
                  <span>D6</span>
                  <span>D7</span>
                  <span>D8</span>
                </div>
              </div>
            </Card>

            <Card title={t('qms.eight_d_redesign.drawer_basic_info')}>
              <div className={styles.il19}>
                <div>
                  <div style={detailLabel}>
                    {t('qms.eight_d_redesign.drawer_problem_description')}
                  </div>
                  <div style={detailValue}>{selectedReport.problem_description || '-'}</div>
                </div>
                <div>
                  <div style={detailLabel}>{t('qms.eight_d_redesign.col_priority')}</div>
                  <div style={detailValue}>{selectedReport.priority || '-'}</div>
                </div>
                <div>
                  <div style={detailLabel}>{t('qms.eight_d_redesign.col_owner')}</div>
                  <div style={detailValue}>{selectedReport.assignee || '-'}</div>
                </div>
                <div>
                  <div style={detailLabel}>{t('qms.eight_d_redesign.col_due_date')}</div>
                  <div className={styles.il20}>
                    {selectedReport.due_date ? selectedReport.due_date.slice(0, 10) : '-'}
                  </div>
                </div>
                <div>
                  <div style={detailLabel}>{t('qms.eight_d_redesign.drawer_created_at')}</div>
                  <div className={styles.il21}>{formatDateTime(selectedReport.created_at)}</div>
                </div>
              </div>
            </Card>
          </div>
        )}
      </Drawer>

      {/* 新建/编辑 8D 报告弹窗 */}
      <Modal
        open={createModalOpen}
        onClose={() => setCreateModalOpen(false)}
        title={
          selectedReport
            ? t('qms.eight_d_redesign.modal_edit_title')
            : t('qms.eight_d_redesign.create')
        }
        size='lg'
        footer={
          <>
            <Button
              variant='ghost'
              onClick={() => setCreateModalOpen(false)}
            >
              {t('qms.eight_d_redesign.cancel')}
            </Button>
            <Button
              variant='primary'
              onClick={() => {
                const formData: Partial<EightDReport> = {
                  title: (document.getElementById('field-1') as HTMLInputElement)?.value || '',
                  priority:
                    (document.getElementById('field-2') as HTMLSelectElement)?.value || undefined,
                  severity:
                    ((document.getElementById('field-3') as HTMLSelectElement)
                      ?.value as EightDReport['severity']) || undefined,
                  problem_description:
                    (document.getElementById('field-4') as HTMLInputElement)?.value || undefined,
                  assignee:
                    (document.getElementById('field-5') as HTMLInputElement)?.value || undefined,
                  due_date:
                    (document.getElementById('field-6') as HTMLInputElement)?.value || undefined,
                };
                if (selectedReport) {
                  updateMutation.mutate({ id: selectedReport.id, data: formData });
                } else {
                  createMutation.mutate(formData);
                }
              }}
            >
              {selectedReport
                ? t('qms.eight_d_redesign.modal_save')
                : t('qms.eight_d_redesign.modal_submit_create')}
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
              {t('qms.eight_d_redesign.field_title_label')}
            </label>
            <Input
              id='field-1'
              placeholder={t('qms.eight_d_redesign.field_title_placeholder')}
              defaultValue={selectedReport?.title}
            />
          </div>
          <div className={styles.il22}>
            <div>
              <label
                htmlFor='field-2'
                style={sectionTitle}
              >
                {t('qms.eight_d_redesign.field_priority_label')}
              </label>
              <Select
                id='field-2'
                defaultValue={selectedReport?.priority || 'medium'}
                options={[
                  { value: 'low', label: t('qms.eight_d_redesign.priority_low') },
                  { value: 'medium', label: t('qms.eight_d_redesign.priority_medium') },
                  { value: 'high', label: t('qms.eight_d_redesign.priority_high') },
                  { value: 'urgent', label: t('qms.eight_d_redesign.priority_urgent') },
                ]}
              />
            </div>
            <div>
              <label
                htmlFor='field-3'
                style={sectionTitle}
              >
                {t('qms.eight_d_redesign.field_severity_label')}
              </label>
              <Select
                id='field-3'
                defaultValue={selectedReport?.severity || 'minor'}
                options={[
                  { value: 'minor', label: t('qms.eight_d_redesign.severity_minor') },
                  { value: 'major', label: t('qms.eight_d_redesign.severity_major') },
                  { value: 'critical', label: t('qms.eight_d_redesign.severity_critical') },
                ]}
              />
            </div>
            <div>
              <label
                htmlFor='field-4'
                style={sectionTitle}
              >
                {t('qms.eight_d_redesign.field_problem_description_label')}
              </label>
              <Input
                id='field-4'
                placeholder={t('qms.eight_d_redesign.field_problem_description_placeholder')}
                defaultValue={selectedReport?.problem_description}
              />
            </div>
            <div>
              <label
                htmlFor='field-5'
                style={sectionTitle}
              >
                {t('qms.eight_d_redesign.col_owner')}
              </label>
              <Input
                id='field-5'
                placeholder={t('qms.eight_d_redesign.field_owner_placeholder')}
                defaultValue={selectedReport?.assignee}
              />
            </div>
            <div>
              <label
                htmlFor='field-6'
                style={sectionTitle}
              >
                {t('qms.eight_d_redesign.col_due_date')}
              </label>
              <Input
                id='field-6'
                type='date'
                defaultValue={selectedReport?.due_date}
              />
            </div>
          </div>
        </div>
      </Modal>

      {/* 删除确认弹窗 */}
      <Modal
        open={!!deleteTarget}
        onClose={() => setDeleteTarget(null)}
        title={t('qms.eight_d_redesign.delete_title')}
        size='sm'
        footer={
          <>
            <Button
              variant='ghost'
              onClick={() => setDeleteTarget(null)}
            >
              {t('qms.eight_d_redesign.cancel')}
            </Button>
            <Button
              variant='danger'
              loading={deleteMutation.isPending}
              onClick={() => deleteTarget && deleteMutation.mutate(deleteTarget.id)}
            >
              {t('qms.eight_d_redesign.delete_confirm')}
            </Button>
          </>
        }
      >
        <p className={styles.il23}>
          {t('qms.eight_d_redesign.delete_message', { report_no: deleteTarget?.report_no })}
        </p>
      </Modal>

      <ToastContainer
        toasts={toasts}
        onDismiss={(id) => setToasts((prev) => prev.filter((t) => t.id !== id))}
      />
    </>
  );
};

export default QmsEightDRedesignPage;
