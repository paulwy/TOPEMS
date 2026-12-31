import { designTokens } from '@topems/tokens';
import React, { useState, useEffect, useMemo } from 'react';
import styles from './HrmPerformanceRedesignPage.module.css';
import { useQuery, useMutation, useQueryClient } from '@tanstack/react-query';
import { useTranslation } from 'react-i18next';
import i18n from '@/i18n';
import {
  Plus,
  Search,
  RefreshCw,
  Eye,
  Edit2,
  Trash2,
  Target,
  Award,
  TrendingUp,
  Star,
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
import { performanceReviewApi } from '@/api/hrm/performance';
import { departmentApi, employeeApi } from '@/api/hrm';
import type {
  PerformanceReview as ApiPerformanceReview,
  Department,
  Employee,
} from '@/api/hrm/types';

import '@/theme/redesign-tokens.css';
import '@/theme/redesign-global.css';

const QUERY_KEY = ['hrm', 'performance'];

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
const headingReset: React.CSSProperties = {
  margin: 0,
  color: 'var(--text-secondary)',
};
const sectionTitle: React.CSSProperties = {
  display: 'block',
  marginBottom: 4,
  fontSize: designTokens.typography.fontSize.scale['0.8125rem'],
  fontWeight: 500,
};

interface PerformanceReview {
  id: string;
  employee_id: string;
  /** 员工工号（后端 employee_number），取代此前编造的"评审编号" */
  employee_no: string;
  employee_name: string;
  department: string;
  period: string;
  rating: 'S' | 'A' | 'B' | 'C' | 'D' | '-';
  status: string;
  /** 后端 overall_rating；null 表示未评分，不能用 0 冒充 */
  score: number | null;
  improvement: string;
  created_at: string;
}

/** 分数 → 字母等级：仅作展示派生，不再作为可编辑输入 */
const letterFromScore = (score: number | null): PerformanceReview['rating'] => {
  if (score === null) return '-';
  if (score >= 95) return 'S';
  if (score >= 85) return 'A';
  if (score >= 75) return 'B';
  if (score >= 60) return 'C';
  return 'D';
};

const ratingLabel = (score: number | null): string => {
  const letter = letterFromScore(score);
  if (letter === '-') return '-';
  return `${letter} (${ratingConfig[letter].score})`;
};

const toNumberOrNull = (value: unknown): number | null => {
  if (value === null || value === undefined || value === '') return null;
  const num = Number(value);
  return Number.isFinite(num) ? num : null;
};

/** 兼容裸数组、{ records }、{ list }、{ items } 四种分页响应。 */
const extractRows = <T,>(response: unknown): T[] => {
  const res = response as
    { data?: { records?: T[]; list?: T[]; items?: T[] } | T[] } | T[] | null | undefined;
  if (Array.isArray(res)) return res;
  const data = res?.data;
  if (Array.isArray(data)) return data;
  return data?.records || data?.list || data?.items || [];
};

// 后端 PerformanceReview 字段 → 页面模型：不再编造评审编号、不默认 B 级
const mapApiPerformanceReviews = (apiReviews: ApiPerformanceReview[]): PerformanceReview[] => {
  return apiReviews.map((r) => {
    const score = toNumberOrNull(r.overall_rating);
    return {
      id: r.id,
      employee_id: r.employee_id,
      employee_no: r.employee_no || '-',
      employee_name: r.employee_name || '-',
      department: r.department_name || '-',
      period: r.review_period || '-',
      rating: letterFromScore(score),
      status: r.status || 'pending',
      score,
      improvement: r.comments || '',
      created_at: r.created_at,
    };
  });
};

const ratingConfig = {
  S: { label: 'S', variant: 'error' as const, score: '95-100' },
  A: { label: 'A', variant: 'warning' as const, score: '85-94' },
  B: { label: 'B', variant: 'info' as const, score: '75-84' },
  C: { label: 'C', variant: 'cyan' as const, score: '60-74' },
  D: { label: 'D', variant: 'default' as const, score: '<60' },
};

/** 等级 → 展示配置；未评分（'-'）返回 null，由调用方显示占位 */
const ratingOf = (letter: PerformanceReview['rating']) =>
  letter === '-' ? null : ratingConfig[letter];

/** 后端评核进行中状态（draft/pending 为待评估，completed 为已完成，archived 归档） */
const IN_REVIEW_STATUSES = ['submitted', 'self_reviewed', 'manager_reviewed', 'approved'];

const statusConfig: Record<
  string,
  { label: string; variant: 'warning' | 'info' | 'success' | 'default' }
> = {
  draft: { label: i18n.t('hrm.performance_redesign_page.k15'), variant: 'warning' },
  pending: { label: i18n.t('hrm.performance_redesign_page.k15'), variant: 'warning' },
  submitted: { label: i18n.t('hrm.performance_redesign_page.k16'), variant: 'info' },
  self_reviewed: { label: i18n.t('hrm.performance_redesign_page.k16'), variant: 'info' },
  manager_reviewed: { label: i18n.t('hrm.performance_redesign_page.k16'), variant: 'info' },
  approved: { label: i18n.t('hrm.performance_redesign_page.k16'), variant: 'warning' },
  completed: { label: i18n.t('hrm.performance_redesign_page.k17'), variant: 'success' },
  archived: { label: i18n.t('hrm.performance_redesign_page.k15'), variant: 'default' },
};

const HrmPerformanceRedesignPage: React.FC = () => {
  const { t } = useTranslation();
  const queryClient = useQueryClient();

  const [activeTab, setActiveTab] = useState<'all' | 'pending' | 'in_review' | 'completed'>('all');
  const [searchQuery, setSearchQuery] = useState('');
  const [debouncedSearch, setDebouncedSearch] = useState('');
  const [deptFilter, setDeptFilter] = useState<string>('all');
  const [currentPage, setCurrentPage] = useState(1);
  const [pageSize, setPageSize] = useState(10);

  const [detailDrawerOpen, setDetailDrawerOpen] = useState(false);
  const [selectedReview, setSelectedReview] = useState<PerformanceReview | null>(null);
  const [createModalOpen, setCreateModalOpen] = useState(false);
  const [deleteTarget, setDeleteTarget] = useState<PerformanceReview | null>(null);
  // 表单受控状态：不再用 document.getElementById 读未受控输入
  const [formEmployeeId, setFormEmployeeId] = useState('');
  const [formPeriod, setFormPeriod] = useState('');
  const [formScore, setFormScore] = useState('');
  const [formComments, setFormComments] = useState('');
  const [toasts, setToasts] = useState<Toast[]>([]);

  useEffect(() => {
    const timer = setTimeout(() => setDebouncedSearch(searchQuery.trim()), 300);
    return () => clearTimeout(timer);
  }, [searchQuery]);

  const { data, isLoading, error, refetch } = useQuery({
    queryKey: [...QUERY_KEY, currentPage, pageSize, debouncedSearch, deptFilter],
    queryFn: async () => {
      try {
        // 尝试调用真实 API（服务端分页）
        // 后端分页参数是 page_size（alias pageSize），部门筛选走 department_id
        const params: {
          page: number;
          page_size: number;
          search?: string;
          department_id?: string;
        } = {
          page: currentPage,
          page_size: pageSize,
        };
        if (debouncedSearch) {
          params.search = debouncedSearch;
        }
        if (deptFilter !== 'all') {
          params.department_id = deptFilter;
        }
        const res = await performanceReviewApi.list(params);
        const resData = res as unknown as {
          data?:
            | { list?: ApiPerformanceReview[]; items?: ApiPerformanceReview[]; total?: number }
            | ApiPerformanceReview[];
        };
        let apiReviews: ApiPerformanceReview[] = [];
        let total = 0;
        if (Array.isArray(resData)) {
          apiReviews = resData;
          total = resData.length;
        } else if (resData.data) {
          const dataObj = resData.data as {
            list?: ApiPerformanceReview[];
            items?: ApiPerformanceReview[];
            total?: number;
          };
          apiReviews = Array.isArray(resData.data)
            ? resData.data
            : dataObj.list || dataObj.items || [];
          total = dataObj.total || apiReviews.length;
        }
        if (Array.isArray(apiReviews)) {
          return { reviews: mapApiPerformanceReviews(apiReviews), total };
        }
        throw new Error(
          t('hrm.performance_redesign_page.list_unexpected_shape', '绩效列表返回格式异常')
        );
      } catch (e) {
        console.error('[HRM Performance] List API failed:', e);
        throw e instanceof Error
          ? e
          : new Error(t('hrm.performance_redesign_page.k65', '绩效记录加载失败'));
      }
    },
  });

  const reviews = data?.reviews || [];

  const pushToast = (type: Toast['variant'], message: string) => {
    const id = Date.now().toString();
    setToasts((prev) => [...prev, { id, variant: type, message }]);
    setTimeout(() => setToasts((prev) => prev.filter((t) => t.id !== id)), 3000);
  };

  const employeesQuery = useQuery<Employee[]>({
    queryKey: [...QUERY_KEY, 'employees-options'],
    queryFn: async () => extractRows<Employee>(await employeeApi.list({ page: 1, page_size: 200 })),
    staleTime: 5 * 60 * 1000,
  });

  const departmentsQuery = useQuery<Department[]>({
    queryKey: [...QUERY_KEY, 'departments-options'],
    queryFn: async () =>
      extractRows<Department>(await departmentApi.list({ page: 1, page_size: 200 })),
    staleTime: 5 * 60 * 1000,
  });

  const employees = employeesQuery.data || [];
  const departments = departmentsQuery.data || [];
  const departmentOptions = [
    { value: 'all', label: t('hrm.performance_redesign_page.k5') },
    ...departments.map((d) => ({ value: d.id, label: d.name })),
  ];
  const employeeOptions = employees.map((e) => ({
    value: e.id,
    label: `${e.name}${e.employee_no ? ` (${e.employee_no})` : ''}`,
  }));

  const deleteMutation = useMutation({
    mutationFn: async (id: string) => {
      await performanceReviewApi.delete(id);
      return id;
    },
    onSuccess: () => {
      queryClient.invalidateQueries({ queryKey: QUERY_KEY });
      setDeleteTarget(null);
      pushToast('success', t('hrm.performance_redesign_page.k59'));
    },
    onError: () => {
      pushToast('error', t('hrm.performance_redesign_page.k60'));
    },
  });

  const createMutation = useMutation({
    mutationFn: async (values: { employee_id: string; review_period: string }) => {
      // 后端 CreatePerformanceReviewRequest 只收 employee_id + review_period（+ 可选 reviewer_id）
      await performanceReviewApi.create({
        employee_id: values.employee_id,
        review_period: values.review_period,
      });
      return values;
    },
    onSuccess: () => {
      queryClient.invalidateQueries({ queryKey: QUERY_KEY });
      setCreateModalOpen(false);
      pushToast('success', t('hrm.performance_redesign_page.k61'));
    },
    onError: () => {
      pushToast('error', t('hrm.performance_redesign_page.k62'));
    },
  });

  const updateMutation = useMutation({
    mutationFn: async (values: { id: string; score: number | null; comments: string }) => {
      // 后端 UpdatePerformanceReviewRequest：overall_rating 是数值，评语字段名是 comments
      await performanceReviewApi.update(values.id, {
        ...(values.score === null ? {} : { overall_rating: values.score }),
        ...(values.comments ? { comments: values.comments } : {}),
      });
      return values;
    },
    onSuccess: () => {
      queryClient.invalidateQueries({ queryKey: QUERY_KEY });
      setCreateModalOpen(false);
      pushToast('success', t('hrm.performance_redesign_page.k63'));
    },
    onError: () => {
      pushToast('error', t('hrm.performance_redesign_page.k64'));
    },
  });

  // 服务端分页：直接使用 API 返回的数据，不再本地筛选和分页
  const filteredReviews = reviews;
  const totalItems = data?.total || 0;
  const totalPages = Math.max(1, Math.ceil(totalItems / pageSize));
  const pagedReviews = filteredReviews;

  useEffect(() => {
    setCurrentPage(1);
  }, [activeTab, deptFilter, debouncedSearch]);

  const stats = useMemo(() => {
    const total = reviews.length;
    const completed = reviews.filter((r) => r.status === 'completed').length;
    const scored = reviews.filter((r) => r.score !== null);
    const avgScore =
      scored.length > 0
        ? Math.round(scored.reduce((sum, r) => sum + (r.score ?? 0), 0) / scored.length)
        : null;
    const sCount = reviews.filter((r) => r.rating === 'S').length;
    return { total, completed, avgScore, sCount };
  }, [reviews]);

  const tabsConfig = useMemo(
    () => [
      { id: 'all', label: t('hrm.performance_redesign_page.k14') },
      {
        id: 'pending',
        label: t('hrm.performance_redesign_page.k15'),
        badge: reviews.filter((r) => r.status === 'pending').length,
      },
      {
        id: 'in_review',
        label: t('hrm.performance_redesign_page.k16'),
        badge: reviews.filter((r) => IN_REVIEW_STATUSES.includes(r.status)).length,
      },
      { id: 'completed', label: t('hrm.performance_redesign_page.k17'), badge: stats.completed },
    ],
    [stats, reviews, t]
  );

  const columns: DataTableColumn<PerformanceReview>[] = useMemo(
    () => [
      {
        key: 'employee_no',
        header: t('hrm.performance_redesign_page.k66'),
        sortable: true,
        render: (row) => <span className={styles.il1}>{row.employee_no}</span>,
      },
      {
        key: 'employee_name',
        header: t('hrm.performance_redesign_page.k19'),
        render: (row) => (
          <div>
            <div className={styles.il2}>{row.employee_name}</div>
            <div className={styles.il3}>{row.department}</div>
          </div>
        ),
      },
      {
        key: 'period',
        header: t('hrm.performance_redesign_page.k20'),
      },
      {
        key: 'rating',
        header: t('hrm.performance_redesign_page.k22'),
        align: 'center',
        render: (row) => {
          const config = ratingOf(row.rating) ?? {
            label: '-',
            variant: 'default' as const,
            score: '-',
          };
          return (
            <Badge variant={config.variant}>
              <Star
                size={12}
                className={styles.il6}
              />
              {config.label}
            </Badge>
          );
        },
      },
      {
        key: 'score',
        header: t('hrm.performance_redesign_page.k23'),
        align: 'right',
        sortable: true,
        render: (row) => (
          <span
            style={{
              fontFamily: 'var(--font-mono)',
              fontWeight: 'var(--font-weight-bold)',
              color: (row.score ?? 0) >= 90 ? 'var(--accent-primary)' : 'var(--text-primary)',
            }}
          >
            {row.score !== null ? `${row.score} ${t('hrm.performance_redesign_page.k30')}` : '-'}
          </span>
        ),
      },
      {
        key: 'status',
        header: t('hrm.performance_redesign_page.k25'),
        align: 'center',
        render: (row) => {
          const config = statusConfig[row.status] || statusConfig.pending;
          return <Badge variant={config.variant}>{config.label}</Badge>;
        },
      },
      {
        key: 'actions',
        header: t('hrm.performance_redesign_page.k26'),
        align: 'right',
        render: (row) => (
          <div className={styles.il8}>
            <Button
              variant='ghost'
              size='sm'
              leftIcon={<Eye size={14} />}
              onClick={() => {
                setSelectedReview(row);
                setDetailDrawerOpen(true);
              }}
            >
              {t('hrm.performance_redesign_page.k27')}
            </Button>
            <Button
              variant='ghost'
              size='sm'
              leftIcon={<Edit2 size={14} />}
              onClick={() => {
                setSelectedReview(row);
                setFormEmployeeId(row.employee_id);
                setFormPeriod(row.period === '-' ? '' : row.period);
                setFormScore(row.score === null ? '' : String(row.score));
                setFormComments(row.improvement);
                setCreateModalOpen(true);
              }}
            >
              {t('hrm.performance_redesign_page.k28')}
            </Button>
            <Button
              variant='ghost'
              size='sm'
              leftIcon={<Trash2 size={14} />}
              onClick={() => setDeleteTarget(row)}
            >
              {t('hrm.performance_redesign_page.k29')}
            </Button>
          </div>
        ),
      },
    ],
    [setSelectedReview, setDetailDrawerOpen, setCreateModalOpen, setDeleteTarget, t]
  );

  return (
    <>
      <ListPageTemplate<PerformanceReview>
        header={{
          title: t('hrm.performance_redesign_page.k0'),
          subtitle: t('hrm.performance_redesign_page.k1'),
          breadcrumbs: [
            { label: t('hrm.performance_redesign_page.k2'), href: '/dashboard' },
            { label: t('hrm.performance_redesign_page.k3') },
            { label: t('hrm.performance_redesign_page.k0') },
          ],
        }}
        toolbar={
          <>
            <div className={styles.il9}>
              <Input
                placeholder={t('hrm.performance_redesign_page.k4')}
                value={searchQuery}
                onChange={(e) => setSearchQuery(e.target.value)}
                leftIcon={<Search size={16} />}
                className={styles.il10}
              />
              <Select
                value={deptFilter}
                onChange={(e) => setDeptFilter(e.target.value)}
                options={departmentOptions}
                className={styles.il11}
              />
            </div>
            <div style={rowGap2}>
              <Button
                variant='ghost'
                leftIcon={<RefreshCw size={16} />}
                onClick={() => refetch()}
              >
                {t('hrm.performance_redesign_page.k6')}
              </Button>
              <Button
                variant='primary'
                leftIcon={<Plus size={16} />}
                onClick={() => {
                  setSelectedReview(null);
                  setFormEmployeeId('');
                  setFormPeriod('');
                  setFormScore('');
                  setFormComments('');
                  setCreateModalOpen(true);
                }}
              >
                {t('hrm.performance_redesign_page.k7')}
              </Button>
            </div>
          </>
        }
        columns={columns}
        data={pagedReviews}
        rowKey='id'
        loading={isLoading}
        error={error ? (error as Error).message : null}
        emptyTitle={t('hrm.performance_redesign_page.k8')}
        emptyDescription={t('hrm.performance_redesign_page.k9')}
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
              label={t('hrm.performance_redesign_page.k10')}
              value={stats.total}
              icon={Target}
              accent='cyan'
            />
            <StatTile
              loading={isLoading}
              label={t('hrm.performance_redesign_page.k11')}
              value={stats.completed}
              icon={Award}
              accent='success'
            />
            <StatTile
              loading={isLoading}
              label={t('hrm.performance_redesign_page.k12')}
              value={
                stats.avgScore === null
                  ? '-'
                  : `${stats.avgScore} ${t('hrm.performance_redesign_page.k30')}`
              }
              icon={TrendingUp}
              accent='warning'
            />
            <StatTile
              loading={isLoading}
              label={t('hrm.performance_redesign_page.k13')}
              value={stats.sCount}
              icon={Star}
              accent='amber'
            />
          </div>
        }
      >
        <Tabs
          tabs={tabsConfig}
          activeTab={activeTab}
          onChange={(id) => setActiveTab(id as 'all' | 'pending' | 'in_review' | 'completed')}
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

      {/* 绩效详情抽屉 */}
      <Drawer
        open={detailDrawerOpen}
        onClose={() => {
          setDetailDrawerOpen(false);
          setSelectedReview(null);
        }}
        title={t('hrm.performance_redesign_page.k34')}
        size='lg'
      >
        {selectedReview && (
          <div style={colGap4}>
            <Card>
              <div className={styles.il13}>
                <div>
                  <div style={detailLabel}>{selectedReview.employee_no}</div>
                  <div className={styles.il14}>{selectedReview.employee_name}</div>
                  <div className={styles.il15}>
                    {selectedReview.department} · {selectedReview.period}
                  </div>
                </div>
                <div style={rowGap2}>
                  <Badge variant={ratingOf(selectedReview.rating)?.variant || 'default'}>
                    {ratingOf(selectedReview.rating)?.label || '-'}
                  </Badge>
                  <Badge variant={statusConfig[selectedReview.status]?.variant || 'default'}>
                    {statusConfig[selectedReview.status]?.label ||
                      t('hrm.performance_redesign_page.k32')}
                  </Badge>
                </div>
              </div>
            </Card>

            {/* 评分大字体 */}
            {selectedReview.score !== null && (
              <Card title={t('hrm.performance_redesign_page.k23')}>
                <div
                  style={{
                    fontSize: 'var(--type-4xl)',
                    fontWeight: 'var(--font-weight-bold)',
                    textAlign: 'center',
                    color:
                      selectedReview.score >= 90 ? 'var(--accent-primary)' : 'var(--text-primary)',
                  }}
                >
                  {selectedReview.score}
                  <span className={styles.il16}> {t('hrm.performance_redesign_page.k30')}</span>
                </div>
                <div className={styles.il17}>
                  <Badge variant={ratingOf(selectedReview.rating)?.variant || 'default'}>
                    {ratingOf(selectedReview.rating)?.label || '-'}{' '}
                    {t('hrm.performance_redesign_page.k31')}
                  </Badge>
                </div>
              </Card>
            )}

            <Card title={t('hrm.performance_redesign_page.k35')}>
              <div className={styles.il18}>
                <div>
                  <div style={detailLabel}>{t('hrm.performance_redesign_page.k20')}</div>
                  <div style={detailValue}>{selectedReview.period}</div>
                </div>
                <div>
                  <div style={detailLabel}>{t('hrm.performance_redesign_page.k36')}</div>
                  <div className={styles.il20}>{formatDateTime(selectedReview.created_at)}</div>
                </div>
              </div>
            </Card>

            {selectedReview.improvement && (
              <Card title={t('hrm.performance_redesign_page.k37')}>
                <p style={headingReset}>{selectedReview.improvement}</p>
              </Card>
            )}
          </div>
        )}
      </Drawer>

      {/* 发起/编辑评估弹窗 */}
      <Modal
        open={createModalOpen}
        onClose={() => setCreateModalOpen(false)}
        title={
          selectedReview
            ? t('hrm.performance_redesign_page.k38')
            : t('hrm.performance_redesign_page.k39')
        }
        size='lg'
        footer={
          <>
            <Button
              variant='ghost'
              onClick={() => setCreateModalOpen(false)}
            >
              {t('hrm.performance_redesign_page.k40')}
            </Button>
            <Button
              variant='primary'
              loading={createMutation.isPending || updateMutation.isPending}
              onClick={() => {
                const score = toNumberOrNull(formScore);
                if (selectedReview) {
                  updateMutation.mutate({
                    id: selectedReview.id,
                    score,
                    comments: formComments.trim(),
                  });
                  return;
                }
                if (!formEmployeeId) {
                  pushToast('error', t('hrm.performance_redesign_page.k42'));
                  return;
                }
                if (!formPeriod.trim()) {
                  pushToast('error', t('hrm.performance_redesign_page.k43'));
                  return;
                }
                createMutation.mutate({
                  employee_id: formEmployeeId,
                  review_period: formPeriod.trim(),
                });
              }}
            >
              {selectedReview
                ? t('hrm.performance_redesign_page.k41')
                : t('hrm.performance_redesign_page.k7')}
            </Button>
          </>
        }
      >
        <div style={colGap4}>
          <div className={styles.il21}>
            <div>
              <label
                htmlFor='perf-employee'
                style={sectionTitle}
              >
                {t('hrm.performance_redesign_page.k42')}
              </label>
              {/* 员工下拉取真实员工列表，提交 employee_id 而不是姓名 */}
              <Select
                id='perf-employee'
                value={formEmployeeId}
                disabled={!!selectedReview}
                onChange={(e) => setFormEmployeeId(e.target.value)}
                options={employeeOptions}
              />
            </div>
            <div>
              <label
                htmlFor='perf-period'
                style={sectionTitle}
              >
                {t('hrm.performance_redesign_page.k43')}
              </label>
              <Input
                id='perf-period'
                placeholder='2026-H1'
                value={formPeriod}
                disabled={!!selectedReview}
                onChange={(e) => setFormPeriod(e.target.value)}
              />
            </div>
            <div>
              <label
                htmlFor='perf-score'
                style={sectionTitle}
              >
                {t('hrm.performance_redesign_page.k23')}
              </label>
              <Input
                id='perf-score'
                type='number'
                placeholder={t('hrm.performance_redesign_page.k47')}
                value={formScore}
                onChange={(e) => setFormScore(e.target.value)}
              />
            </div>
            <div>
              <label
                htmlFor='perf-rating'
                style={sectionTitle}
              >
                {t('hrm.performance_redesign_page.k22')}
              </label>
              {/* 等级由分数派生，不再作为可编造的独立输入 */}
              <Input
                id='perf-rating'
                value={ratingLabel(toNumberOrNull(formScore))}
                readOnly
              />
            </div>
          </div>
          <div>
            <label
              htmlFor='perf-comments'
              style={sectionTitle}
            >
              {t('hrm.performance_redesign_page.k37')}
            </label>
            <Input
              id='perf-comments'
              placeholder={t('hrm.performance_redesign_page.k50')}
              value={formComments}
              onChange={(e) => setFormComments(e.target.value)}
            />
          </div>
        </div>
      </Modal>

      {/* 删除确认弹窗 */}
      <Modal
        open={!!deleteTarget}
        onClose={() => setDeleteTarget(null)}
        title={t('hrm.performance_redesign_page.k56')}
        size='sm'
        footer={
          <>
            <Button
              variant='ghost'
              onClick={() => setDeleteTarget(null)}
            >
              {t('hrm.performance_redesign_page.k40')}
            </Button>
            <Button
              variant='danger'
              loading={deleteMutation.isPending}
              onClick={() => deleteTarget && deleteMutation.mutate(deleteTarget.id)}
            >
              {t('hrm.performance_redesign_page.k57')}
            </Button>
          </>
        }
      >
        <p style={headingReset}>
          {t('hrm.performance_redesign_page.k58', {
            name: deleteTarget?.employee_name,
            period: deleteTarget?.period,
          })}
        </p>
      </Modal>

      <ToastContainer
        toasts={toasts}
        onDismiss={(id) => setToasts((prev) => prev.filter((t) => t.id !== id))}
      />
    </>
  );
};

export default HrmPerformanceRedesignPage;
