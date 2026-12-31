import { designTokens } from '@topems/tokens';
import React, { useState, useEffect, useMemo } from 'react';
import styles from './QmsInspectionRedesignPage.module.css';
import { useTranslation } from 'react-i18next';
import { useQuery, useMutation, useQueryClient } from '@tanstack/react-query';
import {
  Plus,
  Search,
  RefreshCw,
  Eye,
  Edit2,
  Trash2,
  ClipboardCheck,
  Clock,
  CheckCircle,
  XCircle,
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
import { inspectionApi } from '@/api/qms/inspection';
import { ensureApiSuccess } from '@/utils/apiResult';
import type {
  QualityCheck as ApiQualityCheck,
  CreateQualityCheckRequest,
  DefectRecord,
} from '@/api/qms/types';

import '@/theme/redesign-tokens.css';
import '@/theme/redesign-global.css';

const QUERY_KEY = ['qms', 'inspections'];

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
const gridTwoCol: React.CSSProperties = {
  display: 'grid',
  gridTemplateColumns: '1fr 1fr',
  gap: 'var(--space-4)',
};
const sectionTitle: React.CSSProperties = {
  display: 'block',
  marginBottom: 4,
  fontSize: designTokens.typography.fontSize.scale['0.8125rem'],
  fontWeight: 500,
};

interface Inspection {
  id: string;
  check_no: string;
  title: string;
  inspection_type: 'incoming' | 'process' | 'final';
  status: 'pending' | 'in_progress' | 'completed' | 'rejected';
  product_name: string;
  batch_no: string;
  inspector?: string;
  standard_id?: string;
  created_by?: string;
  result?: 'qualified' | 'unqualified' | 'pending';
  quantity: number;
  created_at: string;
  completed_at?: string;
}

// Mock 数据
// 将 API 返回的 QualityCheck 类型映射为页面使用的 Inspection 类型。
// 部分历史接口使用驼峰别名，收窄为可选字段（ApiQualityCheckCompat），避免 `as any`。
type InspectionTab = 'all' | 'pending' | 'in_progress' | 'completed' | 'rejected';
type ApiQualityCheckCompat = ApiQualityCheck & {
  check_no?: string;
  checkNo?: string;
  title?: string;
  name?: string;
  productName?: string;
  batch_no?: string;
  batchNo?: string;
  inspectorName?: string;
  check_date?: string;
  checkDate?: string;
};

const mapApiInspections = (apiChecks: ApiQualityCheckCompat[]): Inspection[] => {
  return apiChecks.map((c, index) => ({
    id: c.id,
    check_no:
      c.inspection_no || c.check_no || c.checkNo || `QC2026${String(index + 1).padStart(5, '0')}`,
    title: c.title || c.name || '-',
    inspection_type: (c.inspection_type as Inspection['inspection_type']) || 'incoming',
    status: (c.status as Inspection['status']) || 'pending',
    product_name: c.product_name || c.productName || '-',
    batch_no: c.batch_no || c.batchNo || '-',
    quantity: c.quantity || 0,
    inspector: c.inspector || c.inspectorName || '-',
    result: (c.result as Inspection['result']) || 'pending',
    created_at: c.created_at || new Date().toISOString(),
  }));
};

const QmsInspectionPage: React.FC = () => {
  const { t } = useTranslation();
  const queryClient = useQueryClient();

  const statusConfig = useMemo(
    () => ({
      pending: {
        label: t('qms.inspection_redesign.status_pending'),
        variant: 'warning' as const,
        icon: Clock,
      },
      in_progress: {
        label: t('qms.inspection_redesign.status_in_progress'),
        variant: 'info' as const,
        icon: ClipboardCheck,
      },
      completed: {
        label: t('qms.inspection_redesign.status_completed'),
        variant: 'success' as const,
        icon: CheckCircle,
      },
      rejected: {
        label: t('qms.inspection_redesign.status_rejected'),
        variant: 'error' as const,
        icon: XCircle,
      },
    }),
    [t]
  );

  const typeConfig = useMemo(
    () => ({
      incoming: { label: t('qms.inspection_redesign.type_incoming'), variant: 'cyan' as const },
      process: { label: t('qms.inspection_redesign.type_process'), variant: 'info' as const },
      final: { label: t('qms.inspection_redesign.type_final'), variant: 'amber' as const },
    }),
    [t]
  );

  const resultConfig = useMemo(
    () => ({
      qualified: {
        label: t('qms.inspection_redesign.result_qualified'),
        variant: 'success' as const,
      },
      unqualified: {
        label: t('qms.inspection_redesign.result_unqualified'),
        variant: 'error' as const,
      },
      pending: { label: t('qms.inspection_redesign.result_pending'), variant: 'default' as const },
    }),
    [t]
  );

  const [activeTab, setActiveTab] = useState<InspectionTab>('all');
  const [searchQuery, setSearchQuery] = useState('');
  const [debouncedSearch, setDebouncedSearch] = useState('');
  const [typeFilter, setTypeFilter] = useState<string>('all');
  const [currentPage, setCurrentPage] = useState(1);
  const [pageSize, setPageSize] = useState(10);

  const [defectDrawerOpen, setDefectDrawerOpen] = useState(false);
  const [defectPage, setDefectPage] = useState(1);
  const [detailDrawerOpen, setDetailDrawerOpen] = useState(false);
  const [selectedInspection, setSelectedInspection] = useState<Inspection | null>(null);
  const [createModalOpen, setCreateModalOpen] = useState(false);
  const [deleteTarget, setDeleteTarget] = useState<Inspection | null>(null);
  const [toasts, setToasts] = useState<Toast[]>([]);

  useEffect(() => {
    const timer = setTimeout(() => setDebouncedSearch(searchQuery.trim()), 300);
    return () => clearTimeout(timer);
  }, [searchQuery]);

  const { data, isLoading, error, refetch } = useQuery({
    queryKey: [...QUERY_KEY, currentPage, pageSize, debouncedSearch, typeFilter],
    queryFn: async () => {
      try {
        // 尝试调用真实 API（服务端分页）
        const params: { page: number; pageSize: number; search?: string; type?: string } = {
          page: currentPage,
          pageSize,
        };
        if (debouncedSearch) {
          params.search = debouncedSearch;
        }
        if (typeFilter !== 'all') {
          params.type = typeFilter;
        }
        const res = await inspectionApi.listChecks(params);
        const resData = res as unknown as
          | {
              data?: ApiQualityCheck[];
              list?: ApiQualityCheck[];
              items?: ApiQualityCheck[];
              total?: number;
            }
          | ApiQualityCheck[];
        let apiChecks: ApiQualityCheck[] = [];
        let total = 0;
        if (Array.isArray(resData)) {
          apiChecks = resData;
          total = resData.length;
        } else if (resData.data) {
          const dataObj = resData as {
            list?: ApiQualityCheck[];
            items?: ApiQualityCheck[];
            total?: number;
          };
          apiChecks = Array.isArray(resData.data)
            ? resData.data
            : dataObj.list || dataObj.items || [];
          total = dataObj.total || apiChecks.length;
        }
        // API 成功（含空结果）即使用真实数据：空结果显示空列表
        return { inspections: mapApiInspections(apiChecks), total };
      } catch (e) {
        console.error('[QMS Inspections] List API failed:', e);
        throw e instanceof Error
          ? e
          : new Error(t('qms.inspection_redesign.toast_list_fail', '质检单加载失败'));
      }
    },
  });

  const inspections = data?.inspections || [];

  const pushToast = (type: Toast['variant'], message: string) => {
    const id = Date.now().toString();
    setToasts((prev) => [...prev, { id, variant: type, message }]);
    setTimeout(() => setToasts((prev) => prev.filter((t) => t.id !== id)), 3000);
  };

  const deleteMutation = useMutation({
    mutationFn: async (id: string) => {
      // 真实软删（DELETE /qms/checks/{id}）：此前是 setTimeout 后直接返回 id，
      // 弹「删除成功」但记录仍在，刷新即复现。
      ensureApiSuccess(
        await inspectionApi.deleteCheck(id),
        t('qms.inspection_redesign.toast_delete_fail')
      );
      return id;
    },
    onSuccess: () => {
      queryClient.invalidateQueries({ queryKey: QUERY_KEY });
      setDeleteTarget(null);
      pushToast('success', t('qms.inspection_redesign.toast_delete_success'));
    },
    onError: (error: unknown) => {
      pushToast(
        'error',
        error instanceof Error && error.message
          ? error.message
          : t('qms.inspection_redesign.toast_delete_fail')
      );
    },
  });

  const createMutation = useMutation({
    mutationFn: async (data: Partial<Inspection>) => {
      ensureApiSuccess(
        await inspectionApi.createCheck({
          inspection_type: data.inspection_type ?? 'incoming',
          product_name: data.product_name,
          standard_id: data.standard_id,
          quantity: Number(data.quantity ?? 100),
          created_by: data.created_by,
        } as CreateQualityCheckRequest),
        t('qms.inspection_redesign.toast_create_fail')
      );
      return data;
    },
    onSuccess: () => {
      queryClient.invalidateQueries({ queryKey: QUERY_KEY });
      setCreateModalOpen(false);
      pushToast('success', t('qms.inspection_redesign.toast_create_success'));
    },
    onError: () => {
      pushToast('error', t('qms.inspection_redesign.toast_create_fail'));
    },
  });

  const updateMutation = useMutation({
    mutationFn: async ({ id, data }: { id: string; data: Partial<Inspection> }) => {
      ensureApiSuccess(
        await inspectionApi.updateCheck(id, {
          inspection_type: data.inspection_type,
          product_name: data.product_name,
          standard_id: data.standard_id,
          quantity: data.quantity !== undefined ? Number(data.quantity) : undefined,
        } as CreateQualityCheckRequest),
        t('qms.inspection_redesign.toast_update_fail')
      );
      return { id, data };
    },
    onSuccess: () => {
      queryClient.invalidateQueries({ queryKey: QUERY_KEY });
      setCreateModalOpen(false);
      pushToast('success', t('qms.inspection_redesign.toast_update_success'));
    },
    onError: () => {
      pushToast('error', t('qms.inspection_redesign.toast_update_fail'));
    },
  });

  // 服务端分页：直接使用 API 返回的数据，不再本地筛选和分页
  const filteredInspections = inspections;
  const totalItems = data?.total || 0;
  const totalPages = Math.max(1, Math.ceil(totalItems / pageSize));
  const pagedInspections = filteredInspections;

  useEffect(() => {
    setCurrentPage(1);
  }, [activeTab, typeFilter, debouncedSearch]);

  const stats = useMemo(() => {
    return {
      total: inspections.length,
      pending: inspections.filter((i) => i.status === 'pending').length,
      inProgress: inspections.filter((i) => i.status === 'in_progress').length,
      completed: inspections.filter((i) => i.status === 'completed').length,
      rejected: inspections.filter((i) => i.status === 'rejected').length,
    };
  }, [inspections]);

  const tabsConfig = useMemo(
    () => [
      { id: 'all', label: t('qms.inspection_redesign.tab_all') },
      { id: 'pending', label: t('qms.inspection_redesign.tab_pending'), badge: stats.pending },
      {
        id: 'in_progress',
        label: t('qms.inspection_redesign.tab_in_progress'),
        badge: stats.inProgress,
      },
      {
        id: 'completed',
        label: t('qms.inspection_redesign.tab_completed'),
        badge: stats.completed,
      },
      { id: 'rejected', label: t('qms.inspection_redesign.tab_rejected'), badge: stats.rejected },
    ],
    [stats, t]
  );

  // 缺陷记录（后端 GET /defect-records：qa_inspection_results 中不合格行），打开抽屉才查询
  const {
    data: defectData,
    isLoading: defectLoading,
    refetch: refetchDefects,
  } = useQuery({
    queryKey: ['qms', 'defect-records', defectPage],
    queryFn: async () => {
      const res = await inspectionApi.listDefectRecords({ page: defectPage, page_size: 10 });
      const payload = (
        res as unknown as {
          data?: { items?: DefectRecord[]; total?: number };
        }
      ).data;
      return { items: payload?.items ?? [], total: payload?.total ?? 0 };
    },
    enabled: defectDrawerOpen,
  });
  const defectItems = defectData?.items ?? [];
  const defectTotal = defectData?.total ?? 0;

  const columns: DataTableColumn<Inspection>[] = useMemo(
    () => [
      {
        key: 'check_no',
        header: t('qms.inspection_redesign.col_check_no'),
        sortable: true,
        render: (row) => <span className={styles.il1}>{row.check_no}</span>,
      },
      {
        key: 'title',
        header: t('qms.inspection_redesign.col_title'),
        render: (row) => (
          <div>
            <div className={styles.il2}>{row.title}</div>
            <div className={styles.il3}>{row.batch_no}</div>
          </div>
        ),
      },
      {
        key: 'inspection_type',
        header: t('qms.inspection_redesign.col_type'),
        align: 'center',
        render: (row) => {
          const config = typeConfig[row.inspection_type] || typeConfig.incoming;
          return <Badge variant={config.variant}>{config.label}</Badge>;
        },
      },
      {
        key: 'product_name',
        header: t('qms.inspection_redesign.col_product'),
      },
      {
        key: 'quantity',
        header: t('qms.inspection_redesign.col_quantity'),
        align: 'right',
        render: (row) => <span>{row.quantity.toLocaleString()}</span>,
      },
      {
        key: 'inspector',
        header: t('qms.inspection_redesign.col_inspector'),
        render: (row) =>
          row.inspector ? (
            <div className={styles.il4}>
              <User
                size={14}
                className={styles.il5}
              />
              <span>{row.inspector}</span>
            </div>
          ) : (
            <span className={styles.il6}>-</span>
          ),
      },
      {
        key: 'result',
        header: t('qms.inspection_redesign.col_result'),
        align: 'center',
        render: (row) => {
          if (!row.result) return <span className={styles.il7}>-</span>;
          const config = resultConfig[row.result] || resultConfig.pending;
          return <Badge variant={config.variant}>{config.label}</Badge>;
        },
      },
      {
        key: 'status',
        header: t('qms.inspection_redesign.col_status'),
        align: 'center',
        render: (row) => {
          const config = statusConfig[row.status] || statusConfig.pending;
          return <Badge variant={config.variant}>{config.label}</Badge>;
        },
      },
      {
        key: 'actions',
        header: t('qms.inspection_redesign.col_actions'),
        align: 'right',
        render: (row) => (
          <div className={styles.il8}>
            <Button
              variant='ghost'
              size='sm'
              leftIcon={<Eye size={14} />}
              onClick={() => {
                setSelectedInspection(row);
                setDetailDrawerOpen(true);
              }}
            >
              {t('qms.inspection_redesign.action_detail')}
            </Button>
            <Button
              variant='ghost'
              size='sm'
              leftIcon={<Edit2 size={14} />}
              onClick={() => {
                setSelectedInspection(row);
                setCreateModalOpen(true);
              }}
            >
              {t('qms.inspection_redesign.action_edit')}
            </Button>
            <Button
              variant='ghost'
              size='sm'
              leftIcon={<Trash2 size={14} />}
              onClick={() => setDeleteTarget(row)}
            >
              {t('qms.inspection_redesign.action_delete')}
            </Button>
          </div>
        ),
      },
    ],
    [setSelectedInspection, setDetailDrawerOpen, setCreateModalOpen, setDeleteTarget, t]
  );

  return (
    <>
      <ListPageTemplate<Inspection>
        header={{
          title: t('qms.inspection_redesign.header_title'),
          subtitle: t('qms.inspection_redesign.header_subtitle'),
          breadcrumbs: [
            { label: t('qms.inspection_redesign.breadcrumb_home'), href: '/dashboard' },
            { label: t('qms.inspection_redesign.breadcrumb_qms') },
            { label: t('qms.inspection_redesign.breadcrumb_inspection') },
          ],
        }}
        toolbar={
          <>
            <div className={styles.il9}>
              <Input
                placeholder={t('qms.inspection_redesign.search_placeholder')}
                value={searchQuery}
                onChange={(e) => setSearchQuery(e.target.value)}
                leftIcon={<Search size={16} />}
                className={styles.il10}
              />
              <Select
                value={typeFilter}
                onChange={(e) => setTypeFilter(e.target.value)}
                options={[
                  { value: 'all', label: t('qms.inspection_redesign.type_filter_all') },
                  { value: 'incoming', label: t('qms.inspection_redesign.type_incoming') },
                  { value: 'process', label: t('qms.inspection_redesign.type_process') },
                  { value: 'final', label: t('qms.inspection_redesign.type_final') },
                ]}
                className={styles.il11}
              />
            </div>
            <div style={rowGap2}>
              <Button
                variant='ghost'
                leftIcon={<AlertTriangle size={16} />}
                onClick={() => {
                  setDefectPage(1);
                  setDefectDrawerOpen(true);
                }}
              >
                {t('qms.inspection_redesign.defect_records_entry')}
              </Button>
              <Button
                variant='ghost'
                leftIcon={<RefreshCw size={16} />}
                onClick={() => refetch()}
              >
                {t('qms.inspection_redesign.refresh')}
              </Button>
              <Button
                variant='primary'
                leftIcon={<Plus size={16} />}
                onClick={() => {
                  setSelectedInspection(null);
                  setCreateModalOpen(true);
                }}
              >
                {t('qms.inspection_redesign.create')}
              </Button>
            </div>
          </>
        }
        columns={columns}
        data={pagedInspections}
        rowKey='id'
        loading={isLoading}
        error={error ? (error as Error).message : null}
        emptyTitle={t('qms.inspection_redesign.empty_title')}
        emptyDescription={t('qms.inspection_redesign.empty_description')}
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
              label={t('qms.inspection_redesign.stat_total')}
              value={stats.total}
              icon={ClipboardCheck}
              accent='cyan'
            />
            <StatTile
              loading={isLoading}
              label={t('qms.inspection_redesign.tab_pending')}
              value={stats.pending}
              icon={Clock}
              accent='warning'
            />
            <StatTile
              loading={isLoading}
              label={t('qms.inspection_redesign.tab_in_progress')}
              value={stats.inProgress}
              icon={AlertTriangle}
              accent='amber'
            />
            <StatTile
              loading={isLoading}
              label={t('qms.inspection_redesign.tab_completed')}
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
          onChange={(id) => setActiveTab(id as InspectionTab)}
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

      {/* 缺陷记录抽屉（GET /defect-records） */}
      <Drawer
        open={defectDrawerOpen}
        onClose={() => setDefectDrawerOpen(false)}
        title={t('qms.inspection_redesign.defect_drawer_title')}
        size='lg'
      >
        <div style={colGap4}>
          <div style={rowGap2}>
            <Button
              variant='ghost'
              leftIcon={<RefreshCw size={16} />}
              onClick={() => refetchDefects()}
            >
              {t('qms.inspection_redesign.refresh')}
            </Button>
          </div>
          {defectLoading ? (
            <div style={detailLabel}>{t('qms.inspection_redesign.defect_loading')}</div>
          ) : defectItems.length === 0 ? (
            <div style={detailLabel}>{t('qms.inspection_redesign.defect_empty')}</div>
          ) : (
            <>
              {defectItems.map((item) => (
                <Card key={item.id}>
                  <div style={colGap4}>
                    <div style={{ ...rowGap2, justifyContent: 'space-between' }}>
                      <span style={detailValue}>{item.item_name}</span>
                      <Badge variant='error'>
                        {t('qms.inspection_redesign.result_unqualified')}
                      </Badge>
                    </div>
                    <div style={{ ...gridTwoCol, gap: 'var(--space-3)' }}>
                      <div>
                        <div style={detailLabel}>
                          {t('qms.inspection_redesign.defect_standard')}
                        </div>
                        <div style={detailValue}>{item.standard_value || '-'}</div>
                      </div>
                      <div>
                        <div style={detailLabel}>
                          {t('qms.inspection_redesign.defect_measured')}
                        </div>
                        <div style={detailValue}>{item.measured_value || '-'}</div>
                      </div>
                    </div>
                    {item.remark && (
                      <div>
                        <div style={detailLabel}>{t('qms.inspection_redesign.defect_remark')}</div>
                        <div style={detailValue}>{item.remark}</div>
                      </div>
                    )}
                    <div style={detailLabel}>
                      {t('qms.inspection_redesign.defect_inspection')}: {item.inspection_id} ·{' '}
                      {item.created_at}
                    </div>
                  </div>
                </Card>
              ))}
              <div className={styles.il12}>
                <Pagination
                  current={defectPage}
                  total={Math.max(1, Math.ceil(defectTotal / 10))}
                  pageSize={10}
                  totalItems={defectTotal}
                  onChange={setDefectPage}
                />
              </div>
            </>
          )}
        </div>
      </Drawer>

      {/* 检验单详情抽屉 */}
      <Drawer
        open={detailDrawerOpen}
        onClose={() => {
          setDetailDrawerOpen(false);
          setSelectedInspection(null);
        }}
        title={t('qms.inspection_redesign.drawer_title')}
        size='lg'
      >
        {selectedInspection && (
          <div style={colGap4}>
            <Card>
              <div className={styles.il13}>
                <div>
                  <div style={detailLabel}>{selectedInspection.check_no}</div>
                  <div className={styles.il14}>{selectedInspection.title}</div>
                </div>
                <div style={rowGap2}>
                  <Badge
                    variant={typeConfig[selectedInspection.inspection_type]?.variant || 'default'}
                  >
                    {typeConfig[selectedInspection.inspection_type]?.label ||
                      t('qms.inspection_redesign.unknown')}
                  </Badge>
                  <Badge variant={statusConfig[selectedInspection.status]?.variant || 'default'}>
                    {statusConfig[selectedInspection.status]?.label ||
                      t('qms.inspection_redesign.unknown')}
                  </Badge>
                </div>
              </div>
            </Card>

            <Card title={t('qms.inspection_redesign.card_basic_info')}>
              <div style={gridTwoCol}>
                <div>
                  <div style={detailLabel}>{t('qms.inspection_redesign.drawer_product_name')}</div>
                  <div style={detailValue}>{selectedInspection.product_name}</div>
                </div>
                <div>
                  <div style={detailLabel}>{t('qms.inspection_redesign.drawer_batch_no')}</div>
                  <div className={styles.il15}>{selectedInspection.batch_no}</div>
                </div>
                <div>
                  <div style={detailLabel}>{t('qms.inspection_redesign.col_quantity')}</div>
                  <div style={detailValue}>{selectedInspection.quantity.toLocaleString()}</div>
                </div>
                <div>
                  <div style={detailLabel}>{t('qms.inspection_redesign.col_inspector')}</div>
                  <div style={detailValue}>
                    {selectedInspection.inspector || t('qms.inspection_redesign.unassigned')}
                  </div>
                </div>
              </div>
            </Card>

            <Card title={t('qms.inspection_redesign.card_time')}>
              <div style={gridTwoCol}>
                <div>
                  <div style={detailLabel}>{t('qms.inspection_redesign.drawer_created_at')}</div>
                  <div className={styles.il16}>{formatDateTime(selectedInspection.created_at)}</div>
                </div>
                <div>
                  <div style={detailLabel}>{t('qms.inspection_redesign.drawer_completed_at')}</div>
                  <div className={styles.il17}>
                    {formatDateTime(selectedInspection.completed_at)}
                  </div>
                </div>
              </div>
            </Card>

            {selectedInspection.result && (
              <Card title={t('qms.inspection_redesign.card_result')}>
                <div className={styles.il18}>
                  {selectedInspection.result === 'qualified' ? (
                    <CheckCircle
                      size={24}
                      className={styles.il19}
                    />
                  ) : (
                    <XCircle
                      size={24}
                      className={styles.il20}
                    />
                  )}
                  <span style={detailValue}>
                    {selectedInspection.result === 'qualified'
                      ? t('qms.inspection_redesign.result_qualified_text')
                      : t('qms.inspection_redesign.result_unqualified_text')}
                  </span>
                </div>
              </Card>
            )}
          </div>
        )}
      </Drawer>

      {/* 新建/编辑检验单弹窗 */}
      <Modal
        open={createModalOpen}
        onClose={() => setCreateModalOpen(false)}
        title={
          selectedInspection
            ? t('qms.inspection_redesign.modal_edit_title')
            : t('qms.inspection_redesign.create')
        }
        size='lg'
        footer={
          <>
            <Button
              variant='ghost'
              onClick={() => setCreateModalOpen(false)}
            >
              {t('qms.inspection_redesign.cancel')}
            </Button>
            <Button
              variant='primary'
              onClick={() => {
                const formData: Partial<Inspection> = {
                  check_no: '',
                  product_name:
                    (document.getElementById('field-3') as HTMLInputElement)?.value || '',
                  batch_no: (document.getElementById('field-4') as HTMLInputElement)?.value || '',
                  inspection_type:
                    ((document.getElementById('field-2') as HTMLSelectElement)
                      ?.value as Inspection['inspection_type']) || 'incoming',
                  inspector: '',
                  quantity: Number(
                    (document.getElementById('field-5') as HTMLInputElement)?.value || 0
                  ),
                };
                if (selectedInspection) {
                  updateMutation.mutate({ id: selectedInspection.id, data: formData });
                } else {
                  createMutation.mutate(formData);
                }
              }}
            >
              {selectedInspection
                ? t('qms.inspection_redesign.modal_save')
                : t('qms.inspection_redesign.modal_submit_create')}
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
              {t('qms.inspection_redesign.field_title_label')}{' '}
              <span className={styles.il21}>*</span>
            </label>
            <Input
              id='field-1'
              placeholder={t('qms.inspection_redesign.field_title_placeholder')}
              defaultValue={selectedInspection?.title}
            />
          </div>
          <div className={styles.il22}>
            <div>
              <label
                htmlFor='field-2'
                style={sectionTitle}
              >
                {t('qms.inspection_redesign.field_type_label')}
              </label>
              <Select
                id='field-2'
                defaultValue={selectedInspection?.inspection_type || 'incoming'}
                options={[
                  { value: 'incoming', label: t('qms.inspection_redesign.type_incoming') },
                  { value: 'process', label: t('qms.inspection_redesign.type_process') },
                  { value: 'final', label: t('qms.inspection_redesign.type_final') },
                ]}
              />
            </div>
            <div>
              <label
                htmlFor='field-3'
                style={sectionTitle}
              >
                {t('qms.inspection_redesign.field_product_label')}{' '}
                <span className={styles.il23}>*</span>
              </label>
              <Input
                id='field-3'
                placeholder={t('qms.inspection_redesign.field_product_placeholder')}
                defaultValue={selectedInspection?.product_name}
              />
            </div>
            <div>
              <label
                htmlFor='field-4'
                style={sectionTitle}
              >
                {t('qms.inspection_redesign.field_batch_no_label')}
              </label>
              <Input
                id='field-4'
                placeholder={t('qms.inspection_redesign.field_batch_no_placeholder')}
                defaultValue={selectedInspection?.batch_no}
              />
            </div>
            <div>
              <label
                htmlFor='field-5'
                style={sectionTitle}
              >
                {t('qms.inspection_redesign.field_quantity_label')}{' '}
                <span className={styles.il24}>*</span>
              </label>
              <Input
                id='field-5'
                type='number'
                placeholder={t('qms.inspection_redesign.field_quantity_placeholder')}
                defaultValue={selectedInspection?.quantity}
              />
            </div>
          </div>
        </div>
      </Modal>

      {/* 删除确认弹窗 */}
      <Modal
        open={!!deleteTarget}
        onClose={() => setDeleteTarget(null)}
        title={t('qms.inspection_redesign.delete_title')}
        size='sm'
        footer={
          <>
            <Button
              variant='ghost'
              onClick={() => setDeleteTarget(null)}
            >
              {t('qms.inspection_redesign.cancel')}
            </Button>
            <Button
              variant='danger'
              loading={deleteMutation.isPending}
              onClick={() => deleteTarget && deleteMutation.mutate(deleteTarget.id)}
            >
              {t('qms.inspection_redesign.delete_confirm')}
            </Button>
          </>
        }
      >
        <p className={styles.il25}>
          {t('qms.inspection_redesign.delete_message', { check_no: deleteTarget?.check_no })}
        </p>
      </Modal>

      <ToastContainer
        toasts={toasts}
        onDismiss={(id) => setToasts((prev) => prev.filter((t) => t.id !== id))}
      />
    </>
  );
};

export default QmsInspectionPage;
