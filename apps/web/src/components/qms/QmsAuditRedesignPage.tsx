import { designTokens } from '@topems/tokens';
import React, { useState, useEffect, useMemo } from 'react';
import styles from './QmsAuditRedesignPage.module.css';
import { useTranslation } from 'react-i18next';
import { useQuery, useMutation, useQueryClient } from '@tanstack/react-query';
import {
  Plus,
  Search,
  RefreshCw,
  Eye,
  Edit2,
  Ban,
  ClipboardCheck,
  Clock,
  CheckCircle,
  AlertTriangle,
  Calendar,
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
import { auditApi } from '@/api/qms/audit';
import { ensureApiSuccess } from '@/utils/apiResult';
import type { AuditPlan as ApiAuditPlan } from '@/api/qms/types';

import '@/theme/redesign-tokens.css';
import '@/theme/redesign-global.css';

const QUERY_KEY = ['qms', 'audit'];

// 详情/卡片重复样式（等价抽取，值不变）
const detailLabel: React.CSSProperties = {
  fontSize: 'var(--type-xs)',
  color: 'var(--text-secondary)',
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

interface AuditPlan {
  id: string;
  audit_no: string;
  title: string;
  audit_type: 'internal' | 'external' | 'system' | 'process' | 'product' | 'supplier';
  status: 'planned' | 'in_progress' | 'completed' | 'cancelled';
  scope: string;
  /** 计划排期日：取后端 scheduled_start */
  plan_date: string;
  actual_date?: string;
  findings: number;
  created_at: string;
}

// Mock 数据
// 将 API 返回的 AuditPlan 类型映射为页面使用的 AuditPlan 类型。
// 部分历史接口使用驼峰别名，收窄为可选字段（ApiAuditPlanCompat），避免 `as any`。
type AuditTab = 'all' | 'planned' | 'in_progress' | 'completed';
type ApiAuditPlanCompat = ApiAuditPlan & {
  audit_no?: string;
  auditNo?: string;
  name?: string;
  auditee?: string;
  auditeeName?: string;
  auditorName?: string;
  plan_date?: string;
  plannedDate?: string;
  completed_date?: string;
  completedDate?: string;
  department?: string;
  remark?: string;
  findings?: number;
};

const mapApiAuditPlans = (apiPlans: ApiAuditPlanCompat[]): AuditPlan[] => {
  return apiPlans.map((p, index) => ({
    id: p.id,
    audit_no:
      p.audit_no || p.auditNo || p.plan_no || `AUD2026${String(index + 1).padStart(5, '0')}`,
    title: p.title || p.name || '-',
    audit_type: (p.audit_type as AuditPlan['audit_type']) || 'internal',
    status: (p.status as AuditPlan['status']) || 'planned',
    plan_date: p.scheduled_start || p.plan_date || p.planned_date || p.plannedDate || '-',
    scope: p.scope || '-',
    findings: p.findings || 0,
    created_at: p.created_at || new Date().toISOString(),
  }));
};

const QmsAuditRedesignPage: React.FC = () => {
  const { t } = useTranslation();
  const queryClient = useQueryClient();

  const statusConfig = useMemo(
    () => ({
      planned: {
        label: t('qms.audit_redesign.status_planned'),
        variant: 'info' as const,
        icon: Calendar,
      },
      in_progress: {
        label: t('qms.audit_redesign.status_in_progress'),
        variant: 'warning' as const,
        icon: ClipboardCheck,
      },
      completed: {
        label: t('qms.audit_redesign.status_completed'),
        variant: 'success' as const,
        icon: CheckCircle,
      },
      cancelled: {
        label: t('qms.audit_redesign.status_cancelled'),
        variant: 'default' as const,
        icon: AlertTriangle,
      },
    }),
    [t]
  );

  const typeConfig = useMemo(
    () => ({
      internal: { label: t('qms.audit_redesign.type_internal'), variant: 'cyan' as const },
      external: { label: t('qms.audit_redesign.type_external'), variant: 'info' as const },
      system: { label: t('qms.audit_redesign.type_system'), variant: 'amber' as const },
      process: { label: t('qms.audit_redesign.type_process'), variant: 'warning' as const },
      product: { label: t('qms.audit_redesign.type_product'), variant: 'success' as const },
      supplier: { label: t('qms.audit_redesign.type_supplier'), variant: 'default' as const },
    }),
    [t]
  );

  const [activeTab, setActiveTab] = useState<AuditTab>('all');
  const [searchQuery, setSearchQuery] = useState('');
  const [debouncedSearch, setDebouncedSearch] = useState('');
  const [typeFilter, setTypeFilter] = useState<string>('all');
  const [currentPage, setCurrentPage] = useState(1);
  const [pageSize, setPageSize] = useState(10);

  const [detailDrawerOpen, setDetailDrawerOpen] = useState(false);
  const [selectedAudit, setSelectedAudit] = useState<AuditPlan | null>(null);
  const [createModalOpen, setCreateModalOpen] = useState(false);
  const [deleteTarget, setDeleteTarget] = useState<AuditPlan | null>(null);
  const [toasts, setToasts] = useState<Toast[]>([]);

  useEffect(() => {
    const timer = setTimeout(() => setDebouncedSearch(searchQuery.trim()), 300);
    return () => clearTimeout(timer);
  }, [searchQuery]);

  const { data, isLoading, error, refetch } = useQuery({
    queryKey: [...QUERY_KEY, currentPage, pageSize, debouncedSearch, typeFilter, activeTab],
    queryFn: async () => {
      try {
        // 服务端分页/检索：page / page_size / search / audit_type / status 全部交给后端
        const res = await auditApi.listAuditPlans({
          page: currentPage,
          page_size: pageSize,
          search: debouncedSearch || undefined,
          audit_type: typeFilter !== 'all' ? typeFilter : undefined,
          status: activeTab !== 'all' ? activeTab : undefined,
        });
        return {
          audits: mapApiAuditPlans(res.data.plans as unknown as ApiAuditPlan[]),
          total: res.data.total,
        };
      } catch (e) {
        console.error('[QMS Audit] List API failed:', e);
        throw e instanceof Error
          ? e
          : new Error(t('qms.audit_redesign.toast_list_fail', '审核计划加载失败'));
      }
    },
  });

  const audits = data?.audits || [];

  const pushToast = (type: Toast['variant'], message: string) => {
    const id = Date.now().toString();
    setToasts((prev) => [...prev, { id, variant: type, message }]);
    setTimeout(() => setToasts((prev) => prev.filter((t) => t.id !== id)), 3000);
  };

  /**
   * 取消计划（不是删除）：审核计划是质量审计留痕，不提供删除。
   * 此前这里是 setTimeout 假成功，记录仍在；改走 POST /audit-plans/{id}/cancel，
   * 由后端 FSM 判 draft/scheduled/in_progress → cancelled，终态返回 409。
   */
  const cancelMutation = useMutation({
    mutationFn: async (id: string) => {
      ensureApiSuccess(
        await auditApi.cancelAuditPlan(id),
        t('qms.audit_redesign.toast_cancel_fail')
      );
      return id;
    },
    onSuccess: () => {
      queryClient.invalidateQueries({ queryKey: QUERY_KEY });
      setDeleteTarget(null);
      pushToast('success', t('qms.audit_redesign.toast_cancel_success'));
    },
    onError: (error: unknown) => {
      pushToast(
        'error',
        error instanceof Error && error.message
          ? error.message
          : t('qms.audit_redesign.toast_cancel_fail')
      );
    },
  });

  const createMutation = useMutation({
    mutationFn: async (data: Partial<AuditPlan>) => {
      // 只提交后端 CreateAuditPlanRequest 接收的字段：此前额外传 audit_no/auditor/auditee
      // 会被 serde 静默丢弃（plan_no 由后端生成、审计员属任务层），表单看起来填了却没存。
      ensureApiSuccess(
        await auditApi.createAuditPlan({
          title: data.title || '',
          audit_type: data.audit_type || 'internal',
          scope: data.scope || undefined,
          scheduled_start: data.plan_date || undefined,
        }),
        t('qms.audit_redesign.toast_create_fail')
      );
      return data;
    },
    onSuccess: () => {
      queryClient.invalidateQueries({ queryKey: QUERY_KEY });
      setCreateModalOpen(false);
      pushToast('success', t('qms.audit_redesign.toast_create_success'));
    },
    onError: () => {
      pushToast('error', t('qms.audit_redesign.toast_create_fail'));
    },
  });

  const updateMutation = useMutation({
    mutationFn: async ({ id, data }: { id: string; data: Partial<AuditPlan> }) => {
      // 状态推进走专门端点（有 FSM 前置条件），基本信息走 PUT（仅 draft 可改）。
      if (data.status === 'completed') {
        ensureApiSuccess(
          await auditApi.completeAuditPlan(id),
          t('qms.audit_redesign.toast_update_fail')
        );
      } else if (data.status === 'in_progress') {
        ensureApiSuccess(
          await auditApi.startAuditPlan(id),
          t('qms.audit_redesign.toast_update_fail')
        );
      } else {
        ensureApiSuccess(
          await auditApi.updateAuditPlan(id, {
            title: data.title || undefined,
            audit_type: data.audit_type || undefined,
            scope: data.scope || undefined,
            scheduled_start: data.plan_date || undefined,
          }),
          t('qms.audit_redesign.toast_update_fail')
        );
      }
      return { id, data };
    },
    onSuccess: () => {
      queryClient.invalidateQueries({ queryKey: QUERY_KEY });
      setCreateModalOpen(false);
      pushToast('success', t('qms.audit_redesign.toast_update_success'));
    },
    onError: () => {
      pushToast('error', t('qms.audit_redesign.toast_update_fail'));
    },
  });

  // 服务端分页：直接使用 API 返回的数据，不再本地筛选和分页
  const filteredAudits = audits;
  const totalItems = data?.total || 0;
  const totalPages = Math.max(1, Math.ceil(totalItems / pageSize));
  const pagedAudits = filteredAudits;

  useEffect(() => {
    setCurrentPage(1);
  }, [activeTab, typeFilter, debouncedSearch]);

  // 角标需要全量计数：按状态各取 1 条只为拿 total（后端 COUNT，不拉数据）
  const { data: statusCounts } = useQuery({
    queryKey: [...QUERY_KEY, 'status-counts', debouncedSearch, typeFilter],
    queryFn: async () => {
      const base = {
        page: 1,
        page_size: 1,
        search: debouncedSearch || undefined,
        audit_type: typeFilter !== 'all' ? typeFilter : undefined,
      };
      const [all, planned, inProgress, completed] = await Promise.all([
        auditApi.listAuditPlans(base),
        auditApi.listAuditPlans({ ...base, status: 'planned' }),
        auditApi.listAuditPlans({ ...base, status: 'in_progress' }),
        auditApi.listAuditPlans({ ...base, status: 'completed' }),
      ]);
      return {
        total: all.data.total,
        planned: planned.data.total,
        inProgress: inProgress.data.total,
        completed: completed.data.total,
      };
    },
  });

  const stats = useMemo(() => {
    return {
      total: statusCounts?.total ?? 0,
      planned: statusCounts?.planned ?? 0,
      inProgress: statusCounts?.inProgress ?? 0,
      completed: statusCounts?.completed ?? 0,
    };
  }, [statusCounts]);

  const tabsConfig = useMemo(
    () => [
      { id: 'all', label: t('qms.audit_redesign.tab_all') },
      { id: 'planned', label: t('qms.audit_redesign.tab_planned'), badge: stats.planned },
      {
        id: 'in_progress',
        label: t('qms.audit_redesign.tab_in_progress'),
        badge: stats.inProgress,
      },
      { id: 'completed', label: t('qms.audit_redesign.tab_completed'), badge: stats.completed },
    ],
    [stats, t]
  );

  const columns: DataTableColumn<AuditPlan>[] = useMemo(
    () => [
      {
        key: 'audit_no',
        header: t('qms.audit_redesign.col_audit_no'),
        sortable: true,
        render: (row) => <span className={styles.il1}>{row.audit_no}</span>,
      },
      {
        key: 'title',
        header: t('qms.audit_redesign.col_title'),
        render: (row) => (
          <div>
            <div className={styles.il2}>{row.title}</div>
            <div className={styles.il3}>{row.scope}</div>
          </div>
        ),
      },
      {
        key: 'audit_type',
        header: t('qms.audit_redesign.col_type'),
        align: 'center',
        render: (row) => {
          const config = typeConfig[row.audit_type] || typeConfig.internal;
          return <Badge variant={config.variant}>{config.label}</Badge>;
        },
      },
      {
        key: 'plan_date',
        header: t('qms.audit_redesign.col_plan_date'),
        sortable: true,
      },
      {
        key: 'findings',
        header: t('qms.audit_redesign.col_findings'),
        align: 'center',
        render: (row) =>
          row.findings > 0 ? (
            <Badge variant='warning'>
              {row.findings} {t('qms.audit_redesign.findings_unit')}
            </Badge>
          ) : (
            <span className={styles.il4}>-</span>
          ),
      },
      {
        key: 'status',
        header: t('qms.audit_redesign.col_status'),
        align: 'center',
        render: (row) => {
          const config = statusConfig[row.status] || statusConfig.planned;
          return <Badge variant={config.variant}>{config.label}</Badge>;
        },
      },
      {
        key: 'actions',
        header: t('qms.audit_redesign.col_actions'),
        align: 'right',
        render: (row) => (
          <div className={styles.il5}>
            <Button
              variant='ghost'
              size='sm'
              leftIcon={<Eye size={14} />}
              onClick={() => {
                setSelectedAudit(row);
                setDetailDrawerOpen(true);
              }}
            >
              {t('qms.audit_redesign.action_detail')}
            </Button>
            <Button
              variant='ghost'
              size='sm'
              leftIcon={<Edit2 size={14} />}
              onClick={() => {
                setSelectedAudit(row);
                setCreateModalOpen(true);
              }}
            >
              {t('qms.audit_redesign.action_edit')}
            </Button>
            {(row.status === 'planned' || row.status === 'in_progress') && (
              <Button
                variant='ghost'
                size='sm'
                leftIcon={<Ban size={14} />}
                onClick={() => setDeleteTarget(row)}
              >
                {t('qms.audit_redesign.action_cancel')}
              </Button>
            )}
          </div>
        ),
      },
    ],
    [setSelectedAudit, setDetailDrawerOpen, setCreateModalOpen, setDeleteTarget, t]
  );

  return (
    <>
      <ListPageTemplate<AuditPlan>
        header={{
          title: t('qms.audit_redesign.header_title'),
          subtitle: t('qms.audit_redesign.header_subtitle'),
          breadcrumbs: [
            { label: t('qms.audit_redesign.breadcrumb_home'), href: '/dashboard' },
            { label: t('qms.audit_redesign.breadcrumb_qms') },
            { label: t('qms.audit_redesign.breadcrumb_audit') },
          ],
        }}
        toolbar={
          <>
            <div className={styles.il6}>
              <Input
                placeholder={t('qms.audit_redesign.search_placeholder')}
                value={searchQuery}
                onChange={(e) => setSearchQuery(e.target.value)}
                leftIcon={<Search size={16} />}
                className={styles.il7}
              />
              <Select
                value={typeFilter}
                onChange={(e) => setTypeFilter(e.target.value)}
                options={[
                  { value: 'all', label: t('qms.audit_redesign.type_filter_all') },
                  { value: 'internal', label: t('qms.audit_redesign.type_internal') },
                  { value: 'external', label: t('qms.audit_redesign.type_external') },
                  { value: 'process', label: t('qms.audit_redesign.type_process') },
                  { value: 'product', label: t('qms.audit_redesign.type_product') },
                  { value: 'supplier', label: t('qms.audit_redesign.type_supplier') },
                ]}
                className={styles.il8}
              />
            </div>
            <div style={rowGap2}>
              <Button
                variant='ghost'
                leftIcon={<RefreshCw size={16} />}
                onClick={() => refetch()}
              >
                {t('qms.audit_redesign.refresh')}
              </Button>
              <Button
                variant='primary'
                leftIcon={<Plus size={16} />}
                onClick={() => {
                  setSelectedAudit(null);
                  setCreateModalOpen(true);
                }}
              >
                {t('qms.audit_redesign.create')}
              </Button>
            </div>
          </>
        }
        columns={columns}
        data={pagedAudits}
        rowKey='id'
        loading={isLoading}
        error={error ? (error as Error).message : null}
        emptyTitle={t('qms.audit_redesign.empty_title')}
        emptyDescription={t('qms.audit_redesign.empty_description')}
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
              label={t('qms.audit_redesign.stat_total')}
              value={stats.total}
              icon={ClipboardCheck}
              accent='cyan'
            />
            <StatTile
              loading={isLoading}
              label={t('qms.audit_redesign.tab_planned')}
              value={stats.planned}
              icon={Calendar}
              accent='amber'
            />
            <StatTile
              loading={isLoading}
              label={t('qms.audit_redesign.tab_in_progress')}
              value={stats.inProgress}
              icon={Clock}
              accent='warning'
            />
          </div>
        }
      >
        <Tabs
          tabs={tabsConfig}
          activeTab={activeTab}
          onChange={(id) => setActiveTab(id as AuditTab)}
        />
      </ListPageTemplate>

      {
        <div className={styles.il9}>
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

      {/* 审核计划详情抽屉 */}
      <Drawer
        open={detailDrawerOpen}
        onClose={() => {
          setDetailDrawerOpen(false);
          setSelectedAudit(null);
        }}
        title={t('qms.audit_redesign.drawer_title')}
        size='lg'
      >
        {selectedAudit && (
          <div style={colGap4}>
            <Card>
              <div className={styles.il10}>
                <div>
                  <div style={detailLabel}>{selectedAudit.audit_no}</div>
                  <div className={styles.il11}>{selectedAudit.title}</div>
                </div>
                <div style={rowGap2}>
                  <Badge variant={typeConfig[selectedAudit.audit_type]?.variant || 'default'}>
                    {typeConfig[selectedAudit.audit_type]?.label || t('qms.audit_redesign.unknown')}
                  </Badge>
                  <Badge variant={statusConfig[selectedAudit.status]?.variant || 'default'}>
                    {statusConfig[selectedAudit.status]?.label || t('qms.audit_redesign.unknown')}
                  </Badge>
                </div>
              </div>
            </Card>

            <Card title={t('qms.audit_redesign.card_scope')}>
              <p className={styles.il12}>{selectedAudit.scope}</p>
            </Card>

            <Card title={t('qms.audit_redesign.card_basic_info')}>
              <div className={styles.il13}>
                <div>
                  <div style={detailLabel}>{t('qms.audit_redesign.col_plan_date')}</div>
                  <div className={styles.il14}>{selectedAudit.plan_date}</div>
                </div>
                <div>
                  <div style={detailLabel}>{t('qms.audit_redesign.drawer_actual_date')}</div>
                  <div className={styles.il15}>{selectedAudit.actual_date || '-'}</div>
                </div>
                <div>
                  <div style={detailLabel}>{t('qms.audit_redesign.drawer_findings')}</div>
                  <div className={styles.il16}>
                    {selectedAudit.findings} {t('qms.audit_redesign.findings_unit')}
                  </div>
                </div>
                <div>
                  <div style={detailLabel}>{t('qms.audit_redesign.drawer_created_at')}</div>
                  <div className={styles.il17}>{formatDateTime(selectedAudit.created_at)}</div>
                </div>
              </div>
            </Card>
          </div>
        )}
      </Drawer>

      {/* 新建/编辑审核计划弹窗 */}
      <Modal
        open={createModalOpen}
        onClose={() => setCreateModalOpen(false)}
        title={
          selectedAudit ? t('qms.audit_redesign.modal_edit_title') : t('qms.audit_redesign.create')
        }
        size='lg'
        footer={
          <>
            <Button
              variant='ghost'
              onClick={() => setCreateModalOpen(false)}
            >
              {t('qms.audit_redesign.cancel')}
            </Button>
            <Button
              variant='primary'
              onClick={() => {
                const formData: Partial<AuditPlan> = {
                  title: (document.getElementById('field-1') as HTMLInputElement)?.value || '',
                  audit_type:
                    ((document.getElementById('field-2') as HTMLSelectElement)
                      ?.value as AuditPlan['audit_type']) || 'internal',
                  plan_date: (document.getElementById('field-5') as HTMLInputElement)?.value || '',
                  scope: (document.getElementById('field-6') as HTMLInputElement)?.value || '',
                };
                if (selectedAudit) {
                  updateMutation.mutate({ id: selectedAudit.id, data: formData });
                } else {
                  createMutation.mutate(formData);
                }
              }}
            >
              {selectedAudit
                ? t('qms.audit_redesign.modal_save')
                : t('qms.audit_redesign.modal_submit_create')}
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
              {t('qms.audit_redesign.field_title_label')}
            </label>
            <Input
              id='field-1'
              placeholder={t('qms.audit_redesign.field_title_placeholder')}
              defaultValue={selectedAudit?.title}
            />
          </div>
          <div className={styles.il18}>
            <div>
              <label
                htmlFor='field-2'
                style={sectionTitle}
              >
                {t('qms.audit_redesign.field_type_label')}
              </label>
              <Select
                id='field-2'
                defaultValue={selectedAudit?.audit_type || 'internal'}
                options={[
                  { value: 'internal', label: t('qms.audit_redesign.type_internal') },
                  { value: 'external', label: t('qms.audit_redesign.type_external') },
                  { value: 'process', label: t('qms.audit_redesign.type_process') },
                  { value: 'product', label: t('qms.audit_redesign.type_product') },
                  { value: 'supplier', label: t('qms.audit_redesign.type_supplier') },
                ]}
              />
            </div>
            <div>
              <label
                htmlFor='field-5'
                style={sectionTitle}
              >
                {t('qms.audit_redesign.col_plan_date')}
              </label>
              <Input
                id='field-5'
                type='date'
                defaultValue={selectedAudit?.plan_date}
              />
            </div>
          </div>
          <div>
            <label
              htmlFor='field-6'
              style={sectionTitle}
            >
              {t('qms.audit_redesign.card_scope')}
            </label>
            <Input
              id='field-6'
              placeholder={t('qms.audit_redesign.field_scope_placeholder')}
              defaultValue={selectedAudit?.scope}
            />
          </div>
        </div>
      </Modal>

      {/* 取消确认弹窗（审核计划是审计留痕，不做删除） */}
      <Modal
        open={!!deleteTarget}
        onClose={() => setDeleteTarget(null)}
        title={t('qms.audit_redesign.cancel_title')}
        size='sm'
        footer={
          <>
            <Button
              variant='ghost'
              onClick={() => setDeleteTarget(null)}
            >
              {t('qms.audit_redesign.cancel')}
            </Button>
            <Button
              variant='danger'
              loading={cancelMutation.isPending}
              onClick={() => deleteTarget && cancelMutation.mutate(deleteTarget.id)}
            >
              {t('qms.audit_redesign.cancel_confirm')}
            </Button>
          </>
        }
      >
        <p className={styles.il19}>
          {t('qms.audit_redesign.cancel_message', { audit_no: deleteTarget?.audit_no })}
        </p>
      </Modal>

      <ToastContainer
        toasts={toasts}
        onDismiss={(id) => setToasts((prev) => prev.filter((t) => t.id !== id))}
      />
    </>
  );
};

export default QmsAuditRedesignPage;
