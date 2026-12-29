import { designTokens } from '@topems/tokens';
import React, { useState, useEffect, useMemo } from 'react';
import styles from './CrmOpportunityRedesignPage.module.css';
import { useTranslation } from 'react-i18next';
import { useQuery, useMutation, useQueryClient } from '@tanstack/react-query';
import {
  Plus,
  Search,
  RefreshCw,
  Eye,
  Edit2,
  Trash2,
  Target,
  CheckCircle,
  TrendingUp,
  DollarSign,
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
import { opportunityApi } from '@/api/crm/opportunity';
import type { Opportunity as ApiOpportunity } from '@/api/crm/types';

import '@/theme/redesign-tokens.css';
import '@/theme/redesign-global.css';

const QUERY_KEY = ['crm', 'opportunities'];

// 详情/卡片重复样式（等价抽取，值不变）
const detailLabel: React.CSSProperties = {
  fontSize: 'var(--type-xs)',
  color: 'var(--text-secondary)',
};
const detailValue: React.CSSProperties = {
  fontSize: 'var(--type-sm)',
  fontWeight: 'var(--font-weight-medium)',
};
const heroValue: React.CSSProperties = {
  fontSize: 'var(--type-lg)',
  fontWeight: 'var(--font-weight-bold)',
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

interface Opportunity {
  id: string;
  opp_no: string;
  name: string;
  customer_name: string;
  stage: 'lead' | 'qualified' | 'proposal' | 'negotiation' | 'won' | 'lost';
  amount: number;
  expected_date: string;
  probability: number;
  owner: string;
  source: 'referral' | 'website' | 'cold_call' | 'exhibition' | 'other';
  created_at: string;
}

// API 返回行可能带页面兼容字段（opp_no/customer_name/expected_date 等别名），用宽松输入类型承载
type RawApiOpportunity = ApiOpportunity & {
  opp_no?: string;
  title?: string;
  customer_name?: string;
  customerName?: string;
  amount?: number;
  expected_date?: string;
  expectedDate?: string;
  owner?: string;
  source?: string;
};

// 将 API 返回的 Opportunity 类型映射为页面使用的 Opportunity 类型
const mapApiOpportunities = (apiOpportunities: RawApiOpportunity[]): Opportunity[] => {
  return apiOpportunities.map((o, index) => ({
    id: o.id,
    opp_no: o.opp_no || `OPP2026${String(index + 1).padStart(5, '0')}`,
    name: o.name || o.title || '-',
    customer_name: o.customer_name || o.customerName || '-',
    stage: (o.stage as Opportunity['stage']) || 'lead',
    // 后端真实字段是 value / close_date / owner_id，页面兼容旧字段
    amount: Number(o.value ?? o.amount ?? 0),
    expected_date: o.close_date || o.expected_date || o.expectedDate || '-',
    probability: o.win_rate || 0,
    owner: o.owner_name || o.owner_id || o.owner || '-',
    source: (o.source as Opportunity['source']) || 'other',
    created_at: o.created_at,
  }));
};

/** 日期控件产出 YYYY-MM-DD，后端 close_date 是 DateTime<Utc>，补成当天 00:00:00Z */
const toRfc3339Date = (value?: string): string | undefined => {
  if (!value) return undefined;
  const normalized = /^\d{4}-\d{2}-\d{2}$/.test(value) ? `${value}T00:00:00Z` : value;
  const parsed = new Date(normalized);
  return Number.isNaN(parsed.getTime()) ? undefined : parsed.toISOString();
};

/** 商机提交体：只发后端 Create/UpdateOpportunityRequest 认识的字段 */
const buildOpportunityPayload = (data: Partial<Opportunity>, isCreate: boolean) => ({
  ...(isCreate ? { opp_no: '' } : {}),
  name: data.name || '',
  customer_name: data.customer_name || undefined,
  value: String(data.amount ?? 0),
  win_rate: Number(data.probability ?? 0),
  close_date: toRfc3339Date(data.expected_date),
});

const CrmOpportunityRedesignPage: React.FC = () => {
  const { t } = useTranslation();
  const queryClient = useQueryClient();

  // 金额格式化（含"万"单位，需 t() 取数，故置于组件内）
  const formatAmount = (value: number) => {
    if (value >= 10000) {
      return t('crm.opportunity_redesign.format.amount_wan', { v0: (value / 10000).toFixed(1) });
    }
    return `¥${value.toLocaleString('zh-CN')}`;
  };

  const stageConfig = {
    lead: { label: t('crm.opportunity_redesign.stage_lead'), variant: 'default' as const, step: 1 },
    qualified: {
      label: t('crm.opportunity_redesign.stage_qualified'),
      variant: 'info' as const,
      step: 2,
    },
    proposal: {
      label: t('crm.opportunity_redesign.stage_proposal'),
      variant: 'amber' as const,
      step: 3,
    },
    negotiation: {
      label: t('crm.opportunity_redesign.stage_negotiation'),
      variant: 'warning' as const,
      step: 4,
    },
    won: { label: t('crm.opportunity_redesign.stage_won'), variant: 'success' as const, step: 5 },
    lost: { label: t('crm.opportunity_redesign.stage_lost'), variant: 'error' as const, step: 6 },
  };

  const sourceConfig = {
    referral: { label: t('crm.opportunity_redesign.source_referral'), variant: 'success' as const },
    website: { label: t('crm.opportunity_redesign.source_website'), variant: 'info' as const },
    cold_call: { label: t('crm.opportunity_redesign.source_cold_call'), variant: 'cyan' as const },
    exhibition: {
      label: t('crm.opportunity_redesign.source_exhibition'),
      variant: 'amber' as const,
    },
    other: { label: t('crm.opportunity_redesign.source_other'), variant: 'default' as const },
  };

  const [activeTab, setActiveTab] = useState<'all' | 'pipeline' | 'won' | 'lost'>('all');
  const [searchQuery, setSearchQuery] = useState('');
  const [debouncedSearch, setDebouncedSearch] = useState('');
  const [stageFilter, setStageFilter] = useState<string>('all');
  const [currentPage, setCurrentPage] = useState(1);
  const [pageSize, setPageSize] = useState(10);

  const [detailDrawerOpen, setDetailDrawerOpen] = useState(false);
  const [selectedOpp, setSelectedOpp] = useState<Opportunity | null>(null);
  const [createModalOpen, setCreateModalOpen] = useState(false);
  const [deleteTarget, setDeleteTarget] = useState<Opportunity | null>(null);
  const [toasts, setToasts] = useState<Toast[]>([]);

  useEffect(() => {
    const timer = setTimeout(() => setDebouncedSearch(searchQuery.trim()), 300);
    return () => clearTimeout(timer);
  }, [searchQuery]);

  const { data, isLoading, error, refetch } = useQuery({
    queryKey: [...QUERY_KEY, currentPage, pageSize, debouncedSearch, stageFilter],
    queryFn: async () => {
      try {
        // 尝试调用真实 API（服务端分页）
        const params: { page: number; pageSize: number; search?: string; stage?: string } = {
          page: currentPage,
          pageSize,
        };
        if (debouncedSearch) {
          params.search = debouncedSearch;
        }
        if (stageFilter !== 'all') {
          params.stage = stageFilter;
        }
        const res = await opportunityApi.list(params);
        const resData = res as unknown as {
          data?:
            | { list?: ApiOpportunity[]; items?: ApiOpportunity[]; total?: number }
            | ApiOpportunity[];
        };
        let apiOpportunities: ApiOpportunity[] = [];
        let total = 0;
        if (Array.isArray(resData)) {
          apiOpportunities = resData;
          total = resData.length;
        } else if (resData.data) {
          const dataObj = resData.data as {
            list?: ApiOpportunity[];
            items?: ApiOpportunity[];
            total?: number;
          };
          apiOpportunities = Array.isArray(resData.data)
            ? resData.data
            : dataObj.list || dataObj.items || [];
          total = dataObj.total || apiOpportunities.length;
        }
        if (Array.isArray(apiOpportunities)) {
          return { opportunities: mapApiOpportunities(apiOpportunities), total };
        }
      } catch (e) {
        const detail = e instanceof Error && e.message ? `: ${e.message}` : '';
        throw new Error(t('crm.opportunity_redesign.error_load') + detail);
      }
      throw new Error(t('crm.opportunity_redesign.error_load'));
    },
  });

  const opportunities = data?.opportunities || [];

  const pushToast = (type: Toast['variant'], message: string) => {
    const id = Date.now().toString();
    setToasts((prev) => [...prev, { id, variant: type, message }]);
    setTimeout(() => setToasts((prev) => prev.filter((t) => t.id !== id)), 3000);
  };

  const deleteMutation = useMutation({
    mutationFn: (id: string) => opportunityApi.delete(id),
    onSuccess: () => {
      queryClient.invalidateQueries({ queryKey: QUERY_KEY });
      setDeleteTarget(null);
      pushToast('success', t('crm.opportunity_redesign.toast_delete_success'));
    },
    onError: () => {
      pushToast('error', t('crm.opportunity_redesign.toast_delete_fail'));
    },
  });

  const createMutation = useMutation({
    mutationFn: async (data: Partial<Opportunity>) => {
      await opportunityApi.create(buildOpportunityPayload(data, true));
    },
    onSuccess: () => {
      queryClient.invalidateQueries({ queryKey: QUERY_KEY });
      setCreateModalOpen(false);
      pushToast('success', t('crm.opportunity_redesign.toast_create_success'));
    },
    onError: () => {
      pushToast('error', t('crm.opportunity_redesign.toast_create_fail'));
    },
  });

  const updateMutation = useMutation({
    mutationFn: async ({ id, data }: { id: string; data: Partial<Opportunity> }) => {
      await opportunityApi.update(id, buildOpportunityPayload(data, false));
      return { id, data };
    },
    onSuccess: () => {
      queryClient.invalidateQueries({ queryKey: QUERY_KEY });
      setCreateModalOpen(false);
      pushToast('success', t('crm.opportunity_redesign.toast_update_success'));
    },
    onError: () => {
      pushToast('error', t('crm.opportunity_redesign.toast_update_fail'));
    },
  });

  // 服务端分页：直接使用 API 返回的数据，不再本地筛选和分页
  const filteredOpportunities = opportunities;
  const totalItems = data?.total || 0;
  const totalPages = Math.max(1, Math.ceil(totalItems / pageSize));
  const pagedOpportunities = filteredOpportunities;

  useEffect(() => {
    setCurrentPage(1);
  }, [activeTab, stageFilter, debouncedSearch]);

  const stats = useMemo(() => {
    const pipeline = opportunities.filter((o) => !['won', 'lost'].includes(o.stage));
    const pipelineAmount = pipeline.reduce((sum, o) => sum + o.amount * (o.probability / 100), 0);
    const wonAmount = opportunities
      .filter((o) => o.stage === 'won')
      .reduce((sum, o) => sum + o.amount, 0);
    return {
      total: opportunities.length,
      pipeline: pipeline.length,
      pipelineAmount,
      wonAmount,
    };
  }, [opportunities]);

  const tabsConfig = useMemo(
    () => [
      { id: 'all', label: t('crm.opportunity_redesign.tab_all') },
      { id: 'pipeline', label: t('crm.opportunity_redesign.tab_pipeline'), badge: stats.pipeline },
      {
        id: 'won',
        label: t('crm.opportunity_redesign.stage_won'),
        badge: opportunities.filter((o) => o.stage === 'won').length,
      },
      {
        id: 'lost',
        label: t('crm.opportunity_redesign.stage_lost'),
        badge: opportunities.filter((o) => o.stage === 'lost').length,
      },
    ],
    [stats, opportunities, t]
  );

  const columns: DataTableColumn<Opportunity>[] = useMemo(
    () => [
      {
        key: 'opp_no',
        header: t('crm.opportunity_redesign.col_opp_no'),
        sortable: true,
        render: (row) => <span className={styles.il1}>{row.opp_no}</span>,
      },
      {
        key: 'name',
        header: t('crm.opportunity_redesign.col_name'),
        render: (row) => <div className={styles.il2}>{row.name}</div>,
      },
      {
        key: 'stage',
        header: t('crm.opportunity_redesign.col_stage'),
        align: 'center',
        render: (row) => {
          const config = stageConfig[row.stage] || stageConfig.lead;
          return <Badge variant={config.variant}>{config.label}</Badge>;
        },
      },
      {
        key: 'amount',
        header: t('crm.opportunity_redesign.col_amount'),
        align: 'right',
        sortable: true,
        render: (row) => <span className={styles.il3}>{formatAmount(row.amount)}</span>,
      },
      {
        key: 'probability',
        header: t('crm.opportunity_redesign.col_probability'),
        align: 'center',
        render: (row) => <span className={styles.il4}>{row.probability}%</span>,
      },
      {
        key: 'source',
        header: t('crm.opportunity_redesign.col_source'),
        align: 'center',
        render: (row) => {
          const config = sourceConfig[row.source] || sourceConfig.other;
          return <Badge variant={config.variant}>{config.label}</Badge>;
        },
      },
      {
        key: 'owner',
        header: t('crm.opportunity_redesign.field_owner'),
        render: (row) => (
          <div className={styles.il5}>
            <User
              size={14}
              className={styles.il6}
            />
            <span>{row.owner}</span>
          </div>
        ),
      },
      {
        key: 'expected_date',
        header: t('crm.opportunity_redesign.col_expected_date'),
        sortable: true,
      },
      {
        key: 'actions',
        header: t('crm.opportunity_redesign.col_actions'),
        align: 'right',
        render: (row) => (
          <div className={styles.il7}>
            <Button
              variant='ghost'
              size='sm'
              leftIcon={<Eye size={14} />}
              onClick={() => {
                setSelectedOpp(row);
                setDetailDrawerOpen(true);
              }}
            >
              {t('crm.opportunity_redesign.action_detail')}
            </Button>
            <Button
              variant='ghost'
              size='sm'
              leftIcon={<Edit2 size={14} />}
              onClick={() => {
                setSelectedOpp(row);
                setCreateModalOpen(true);
              }}
            >
              {t('crm.opportunity_redesign.action_edit')}
            </Button>
            <Button
              variant='ghost'
              size='sm'
              leftIcon={<Trash2 size={14} />}
              onClick={() => setDeleteTarget(row)}
            >
              {t('crm.opportunity_redesign.action_delete')}
            </Button>
          </div>
        ),
      },
    ],
    [setSelectedOpp, setDetailDrawerOpen, setCreateModalOpen, setDeleteTarget, t]
  );

  return (
    <>
      <ListPageTemplate<Opportunity>
        header={{
          title: t('crm.opportunity_redesign.title'),
          subtitle: t('crm.opportunity_redesign.subtitle'),
          breadcrumbs: [
            { label: t('crm.opportunity_redesign.breadcrumb_home'), href: '/dashboard' },
            { label: t('crm.opportunity_redesign.breadcrumb_crm') },
            { label: t('crm.opportunity_redesign.title') },
          ],
        }}
        toolbar={
          <>
            <div className={styles.il8}>
              <Input
                placeholder={t('crm.opportunity_redesign.search_placeholder')}
                value={searchQuery}
                onChange={(e) => setSearchQuery(e.target.value)}
                leftIcon={<Search size={16} />}
                className={styles.il9}
              />
              <Select
                value={stageFilter}
                onChange={(e) => setStageFilter(e.target.value)}
                options={[
                  { value: 'all', label: t('crm.opportunity_redesign.filter_stage_all') },
                  { value: 'lead', label: t('crm.opportunity_redesign.stage_lead') },
                  { value: 'qualified', label: t('crm.opportunity_redesign.stage_qualified') },
                  { value: 'proposal', label: t('crm.opportunity_redesign.stage_proposal') },
                  { value: 'negotiation', label: t('crm.opportunity_redesign.stage_negotiation') },
                  { value: 'won', label: t('crm.opportunity_redesign.stage_won') },
                  { value: 'lost', label: t('crm.opportunity_redesign.stage_lost') },
                ]}
                className={styles.il10}
              />
            </div>
            <div className={styles.il11}>
              <Button
                variant='ghost'
                leftIcon={<RefreshCw size={16} />}
                onClick={() => refetch()}
              >
                {t('crm.opportunity_redesign.btn_refresh')}
              </Button>
              <Button
                variant='primary'
                leftIcon={<Plus size={16} />}
                onClick={() => {
                  setSelectedOpp(null);
                  setCreateModalOpen(true);
                }}
              >
                {t('crm.opportunity_redesign.btn_create')}
              </Button>
            </div>
          </>
        }
        columns={columns}
        data={pagedOpportunities}
        rowKey='id'
        loading={isLoading}
        error={error ? (error as Error).message : null}
        emptyTitle={t('crm.opportunity_redesign.empty_title')}
        emptyDescription={t('crm.opportunity_redesign.empty_description')}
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
              label={t('crm.opportunity_redesign.stat_total')}
              value={stats.total}
              icon={Target}
              accent='cyan'
            />
            <StatTile
              loading={isLoading}
              label={t('crm.opportunity_redesign.stat_pipeline')}
              value={stats.pipeline}
              icon={TrendingUp}
              accent='warning'
            />
            <StatTile
              loading={isLoading}
              label={t('crm.opportunity_redesign.stat_pipeline_amount')}
              value={formatAmount(stats.pipelineAmount)}
              icon={DollarSign}
              accent='amber'
            />
            <StatTile
              loading={isLoading}
              label={t('crm.opportunity_redesign.stat_won_amount')}
              value={formatAmount(stats.wonAmount)}
              icon={CheckCircle}
              accent='success'
            />
          </div>
        }
      >
        <Tabs
          tabs={tabsConfig}
          activeTab={activeTab}
          onChange={(id) => setActiveTab(id as 'all' | 'pipeline' | 'won' | 'lost')}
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

      {/* 商机详情抽屉 */}
      <Drawer
        open={detailDrawerOpen}
        onClose={() => {
          setDetailDrawerOpen(false);
          setSelectedOpp(null);
        }}
        title={t('crm.opportunity_redesign.drawer_title')}
        size='lg'
      >
        {selectedOpp && (
          <div style={colGap4}>
            <Card>
              <div className={styles.il13}>
                <div>
                  <div style={detailLabel}>{selectedOpp.opp_no}</div>
                  <div className={styles.il14}>{selectedOpp.name}</div>
                  <div className={styles.il15}>{selectedOpp.customer_name}</div>
                </div>
                <Badge variant={stageConfig[selectedOpp.stage]?.variant || 'default'}>
                  {stageConfig[selectedOpp.stage]?.label ||
                    t('crm.opportunity_redesign.label_unknown')}
                </Badge>
              </div>
            </Card>

            {/* 销售阶段进度 */}
            <Card title={t('crm.opportunity_redesign.section_stage')}>
              <div className={styles.il16}>
                <div className={styles.il17}>
                  {['lead', 'qualified', 'proposal', 'negotiation', 'won'].map((stage) => {
                    const config = stageConfig[stage as keyof typeof stageConfig];
                    const isActive =
                      (stageConfig[selectedOpp.stage]?.step || 0) >= (config?.step || 0);
                    return (
                      <div
                        key={stage}
                        style={{
                          flex: 1,
                          textAlign: 'center',
                          padding: 'var(--space-2)',
                          borderRadius: 'var(--radius-sm)',
                          backgroundColor: isActive ? 'var(--accent-primary)' : 'var(--surface-2)',
                          color: isActive ? 'var(--text-on-accent)' : 'var(--text-secondary)',
                          fontSize: 'var(--type-xs)',
                        }}
                      >
                        {config?.label}
                      </div>
                    );
                  })}
                </div>
              </div>
            </Card>

            <Card title={t('crm.opportunity_redesign.section_info')}>
              <div className={styles.il18}>
                <div>
                  <div style={detailLabel}>{t('crm.opportunity_redesign.col_amount')}</div>
                  <div style={heroValue}>{formatAmount(selectedOpp.amount)}</div>
                </div>
                <div>
                  <div style={detailLabel}>{t('crm.opportunity_redesign.col_probability')}</div>
                  <div style={heroValue}>{selectedOpp.probability}%</div>
                </div>
                <div>
                  <div style={detailLabel}>{t('crm.opportunity_redesign.field_expected_date')}</div>
                  <div className={styles.il19}>{selectedOpp.expected_date}</div>
                </div>
                <div>
                  <div style={detailLabel}>{t('crm.opportunity_redesign.field_source')}</div>
                  <div style={detailValue}>
                    {sourceConfig[selectedOpp.source]?.label ||
                      t('crm.opportunity_redesign.label_unknown')}
                  </div>
                </div>
                <div>
                  <div style={detailLabel}>{t('crm.opportunity_redesign.field_owner')}</div>
                  <div style={detailValue}>{selectedOpp.owner}</div>
                </div>
                <div>
                  <div style={detailLabel}>{t('crm.opportunity_redesign.field_create_time')}</div>
                  <div className={styles.il20}>{formatDateTime(selectedOpp.created_at)}</div>
                </div>
              </div>
            </Card>
          </div>
        )}
      </Drawer>

      {/* 新建/编辑商机弹窗 */}
      <Modal
        open={createModalOpen}
        onClose={() => setCreateModalOpen(false)}
        title={
          selectedOpp
            ? t('crm.opportunity_redesign.modal_edit_title')
            : t('crm.opportunity_redesign.modal_create_title')
        }
        size='lg'
        footer={
          <>
            <Button
              variant='ghost'
              onClick={() => setCreateModalOpen(false)}
            >
              {t('crm.opportunity_redesign.btn_cancel')}
            </Button>
            <Button
              variant='primary'
              onClick={() => {
                const formData: Partial<Opportunity> = {
                  name: (document.getElementById('field-1') as HTMLInputElement)?.value || '',
                  customer_name:
                    (document.getElementById('field-2') as HTMLInputElement)?.value || '',
                  amount: Number(
                    (document.getElementById('field-4') as HTMLInputElement)?.value || 0
                  ),
                  expected_date:
                    (document.getElementById('field-6') as HTMLInputElement)?.value || '',
                  probability: Number(
                    (document.getElementById('field-5') as HTMLInputElement)?.value || 0
                  ),
                  owner: '',
                };
                if (selectedOpp) {
                  updateMutation.mutate({ id: selectedOpp.id, data: formData });
                } else {
                  createMutation.mutate(formData);
                }
              }}
            >
              {selectedOpp
                ? t('crm.opportunity_redesign.btn_save')
                : t('crm.opportunity_redesign.btn_submit_create')}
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
              {t('crm.opportunity_redesign.field_name_required')}
            </label>
            <Input
              id='field-1'
              placeholder={t('crm.opportunity_redesign.ph_name_example')}
              defaultValue={selectedOpp?.name}
            />
          </div>
          <div className={styles.il21}>
            <div>
              <label
                htmlFor='field-2'
                style={sectionTitle}
              >
                {t('crm.opportunity_redesign.field_customer_name_required')}
              </label>
              <Input
                id='field-2'
                placeholder={t('crm.opportunity_redesign.ph_customer_name')}
                defaultValue={selectedOpp?.customer_name}
              />
            </div>
            <div>
              <label
                htmlFor='field-3'
                style={sectionTitle}
              >
                {t('crm.opportunity_redesign.field_stage_required')}
              </label>
              <Select
                id='field-3'
                defaultValue={selectedOpp?.stage || 'lead'}
                options={[
                  { value: 'lead', label: t('crm.opportunity_redesign.stage_lead') },
                  { value: 'qualified', label: t('crm.opportunity_redesign.stage_qualified') },
                  { value: 'proposal', label: t('crm.opportunity_redesign.stage_proposal') },
                  { value: 'negotiation', label: t('crm.opportunity_redesign.stage_negotiation') },
                  { value: 'won', label: t('crm.opportunity_redesign.stage_won') },
                  { value: 'lost', label: t('crm.opportunity_redesign.stage_lost') },
                ]}
              />
            </div>
            <div>
              <label
                htmlFor='field-4'
                style={sectionTitle}
              >
                {t('crm.opportunity_redesign.field_amount')}
              </label>
              <Input
                id='field-4'
                type='number'
                placeholder={t('crm.opportunity_redesign.ph_amount_example')}
                defaultValue={selectedOpp?.amount}
              />
            </div>
            <div>
              <label
                htmlFor='field-5'
                style={sectionTitle}
              >
                {t('crm.opportunity_redesign.field_probability')}
              </label>
              <Input
                id='field-5'
                type='number'
                placeholder={t('crm.opportunity_redesign.ph_probability_example')}
                defaultValue={selectedOpp?.probability}
              />
            </div>
            <div>
              <label
                htmlFor='field-6'
                style={sectionTitle}
              >
                {t('crm.opportunity_redesign.field_expected_date')}
              </label>
              <Input
                id='field-6'
                type='date'
                defaultValue={selectedOpp?.expected_date}
              />
            </div>
            <div>
              <label
                htmlFor='field-7'
                style={sectionTitle}
              >
                {t('crm.opportunity_redesign.field_source')}
              </label>
              <Select
                id='field-7'
                defaultValue={selectedOpp?.source || 'other'}
                options={[
                  { value: 'referral', label: t('crm.opportunity_redesign.source_referral') },
                  { value: 'website', label: t('crm.opportunity_redesign.source_website') },
                  { value: 'cold_call', label: t('crm.opportunity_redesign.source_cold_call') },
                  { value: 'exhibition', label: t('crm.opportunity_redesign.source_exhibition') },
                  { value: 'other', label: t('crm.opportunity_redesign.source_other') },
                ]}
              />
            </div>
          </div>
        </div>
      </Modal>

      {/* 删除确认弹窗 */}
      <Modal
        open={!!deleteTarget}
        onClose={() => setDeleteTarget(null)}
        title={t('crm.opportunity_redesign.delete_title')}
        size='sm'
        footer={
          <>
            <Button
              variant='ghost'
              onClick={() => setDeleteTarget(null)}
            >
              {t('crm.opportunity_redesign.btn_cancel')}
            </Button>
            <Button
              variant='danger'
              loading={deleteMutation.isPending}
              onClick={() => deleteTarget && deleteMutation.mutate(deleteTarget.id)}
            >
              {t('crm.opportunity_redesign.btn_confirm_delete')}
            </Button>
          </>
        }
      >
        <p className={styles.il22}>
          {t('crm.opportunity_redesign.delete_confirm_message', { name: deleteTarget?.name })}
        </p>
      </Modal>

      <ToastContainer
        toasts={toasts}
        onDismiss={(id) => setToasts((prev) => prev.filter((t) => t.id !== id))}
      />
    </>
  );
};

export default CrmOpportunityRedesignPage;
