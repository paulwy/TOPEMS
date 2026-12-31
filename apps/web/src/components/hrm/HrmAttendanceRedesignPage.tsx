import { designTokens } from '@topems/tokens';
import React, { useState, useEffect, useMemo } from 'react';
import styles from './HrmAttendanceRedesignPage.module.css';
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
import { attendanceApi } from '@/api/hrm/attendance';
import { employeeApi } from '@/api/hrm/employee';
import { departmentApi } from '@/api/hrm/department';
import type {
  AttendanceRecord as ApiAttendanceRecord,
  AttendanceSummary,
  Employee,
  Department,
} from '@/api/hrm/types';

import '@/theme/redesign-tokens.css';
import '@/theme/redesign-global.css';

const QUERY_KEY = ['hrm', 'attendance'];

// 详情/卡片重复样式（等价抽取，值不变）
const detailLabel: React.CSSProperties = {
  fontSize: 'var(--type-xs)',
  color: 'var(--text-secondary)',
};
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

interface AttendanceRecord {
  id: string;
  employee_id: string;
  /** 以下三项由列表接口 LEFT JOIN 带出，缺数据时为空串，渲染时统一显示占位 */
  emp_no: string;
  employee_name: string;
  department: string;
  /** 已格式化为 YYYY-MM-DD，后端返回 ISO 全串 */
  date: string;
  check_in: string;
  check_out: string;
  status: AttendanceStatusKey;
  /** 后端可能为 null（未结算工时），与 0 区分 */
  work_hours: number | null;
  remark: string;
}

type AttendanceStatusKey =
  'normal' | 'active' | 'late' | 'early_leave' | 'absent' | 'leave' | 'holiday';

const EMPTY = '-';

/** 后端日期为 ISO（2026-12-01T00:00:00Z），列表只展示日期段。 */
const formatDate = (raw?: string | null): string => {
  if (!raw) return '';
  const matched = /^(\d{4}-\d{2}-\d{2})/.exec(raw);
  return matched ? matched[1] : raw;
};

/** 后端时间为 TEXT（09:00:00），去掉秒。 */
const formatTime = (raw?: string | null): string => {
  if (!raw) return '';
  const matched = /^(\d{2}:\d{2})/.exec(raw);
  return matched ? matched[1] : raw;
};

/** 后端状态词表：normal/active/late/early_leave；历史脏值按 normal 兜底（与后端一致）。 */
const normalizeStatus = (raw?: string | null): AttendanceStatusKey => {
  switch ((raw || '').trim().toLowerCase()) {
    case 'late':
      return 'late';
    case 'early_leave':
    case 'early':
      return 'early_leave';
    case 'absent':
      return 'absent';
    case 'leave':
      return 'leave';
    case 'holiday':
      return 'holiday';
    case 'active':
      return 'active';
    default:
      return 'normal';
  }
};

// 将 API 返回的 AttendanceRecord 类型映射为页面使用的 AttendanceRecord 类型
// 注意：不得用行号伪造工号，也不得把缺失姓名/部门写成 '-' 常量，否则会把"没查到"伪装成真实数据。
const mapApiAttendance = (apiRecords: ApiAttendanceRecord[]): AttendanceRecord[] => {
  return apiRecords.map((r) => ({
    id: r.id,
    employee_id: r.employee_id || '',
    emp_no: (r.employee_no || '').trim(),
    employee_name: (r.employee_name || '').trim(),
    department: (r.department_name || '').trim(),
    date: formatDate(r.date),
    check_in: formatTime(r.check_in ?? r.check_in_time),
    check_out: formatTime(r.check_out ?? r.check_out_time),
    status: normalizeStatus(r.status),
    work_hours: typeof r.work_hours === 'number' ? r.work_hours : null,
    remark: (r.notes || '').trim(),
  }));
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

const statusConfig: Record<
  AttendanceStatusKey,
  {
    label: string;
    variant: 'success' | 'warning' | 'amber' | 'error' | 'info' | 'cyan' | 'default';
  }
> = {
  normal: { label: i18n.t('hrm.attendance_redesign_page.k15'), variant: 'success' },
  // active 是历史存量数据（clock-in 兜底值），业务含义同"正常出勤"
  active: { label: i18n.t('hrm.attendance_redesign_page.k15'), variant: 'success' },
  late: { label: i18n.t('hrm.attendance_redesign_page.k18'), variant: 'warning' },
  early_leave: { label: i18n.t('hrm.attendance_redesign_page.k19'), variant: 'amber' },
  absent: { label: i18n.t('hrm.attendance_redesign_page.k20'), variant: 'error' },
  leave: { label: i18n.t('hrm.attendance_redesign_page.k17'), variant: 'info' },
  holiday: { label: i18n.t('hrm.attendance_redesign_page.k21'), variant: 'cyan' },
};

/**
 * 页签 → 服务端状态筛选。页签是真筛选（走后端），不是对当前页做二次截取。
 * `normal` 需带历史值 `active`，`abnormal` = late + early_leave。
 */
const TAB_STATUS_FILTER: Record<'all' | 'normal' | 'abnormal', string | null> = {
  all: null,
  normal: 'normal,active',
  abnormal: 'late,early_leave',
};

const HrmAttendanceRedesignPage: React.FC = () => {
  const { t } = useTranslation();
  const queryClient = useQueryClient();

  const [activeTab, setActiveTab] = useState<'all' | 'normal' | 'abnormal'>('all');
  const [searchQuery, setSearchQuery] = useState('');
  const [debouncedSearch, setDebouncedSearch] = useState('');
  const [deptFilter, setDeptFilter] = useState<string>('all');
  const [currentPage, setCurrentPage] = useState(1);
  const [pageSize, setPageSize] = useState(10);

  const [detailDrawerOpen, setDetailDrawerOpen] = useState(false);
  const [selectedRecord, setSelectedRecord] = useState<AttendanceRecord | null>(null);
  const [createModalOpen, setCreateModalOpen] = useState(false);
  const [deleteTarget, setDeleteTarget] = useState<AttendanceRecord | null>(null);
  const [toasts, setToasts] = useState<Toast[]>([]);

  useEffect(() => {
    const timer = setTimeout(() => setDebouncedSearch(searchQuery.trim()), 300);
    return () => clearTimeout(timer);
  }, [searchQuery]);

  const { data, isLoading, error, refetch } = useQuery({
    queryKey: [...QUERY_KEY, currentPage, pageSize, debouncedSearch, deptFilter, activeTab],
    queryFn: async () => {
      try {
        // 服务端分页 + 服务端筛选：参数名必须与后端一致（page_size / department_id / status）
        const params: {
          page: number;
          page_size: number;
          search?: string;
          department_id?: string;
          status?: string;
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
        const tabStatus = TAB_STATUS_FILTER[activeTab];
        if (tabStatus) {
          params.status = tabStatus;
        }
        const res = await attendanceApi.list(params);
        const payload = (res as { data?: unknown }).data;
        const apiRecords = extractRows<ApiAttendanceRecord>(res);
        const total =
          (payload as { total?: number } | undefined)?.total ??
          (Array.isArray(payload) ? payload.length : apiRecords.length);
        return { records: mapApiAttendance(apiRecords), total };
      } catch (e) {
        console.error('[HRM Attendance] List API failed:', e);
        throw e instanceof Error
          ? e
          : new Error(t('hrm.attendance_redesign_page.k66', '考勤记录加载失败'));
      }
    },
    // 列表失败时保留 error 展示，不能静默返回空集合假装"没有数据"
    retry: false,
  });

  // 统计卡走租户级聚合接口，不再对"当前分页"求和当总览
  const summaryQuery = useQuery({
    queryKey: [...QUERY_KEY, 'summary'],
    queryFn: async () => {
      const res = await attendanceApi.summary();
      return (res as { data?: AttendanceSummary }).data ?? null;
    },
    retry: false,
  });

  const records = data?.records || [];

  const employeesQuery = useQuery<Employee[]>({
    queryKey: [...QUERY_KEY, 'employees-options'],
    queryFn: async () => extractRows<Employee>(await employeeApi.list({ page: 1, pageSize: 500 })),
    staleTime: 5 * 60 * 1000,
  });

  const departmentsQuery = useQuery<Department[]>({
    queryKey: [...QUERY_KEY, 'departments-options'],
    queryFn: async () =>
      extractRows<Department>(await departmentApi.list({ page: 1, pageSize: 500 })),
    staleTime: 5 * 60 * 1000,
  });

  const employees = employeesQuery.data || [];
  const departments = departmentsQuery.data || [];
  const departmentOptions = [
    { value: 'all', label: t('hrm.attendance_redesign_page.k5') },
    // 传部门ID而非名称：同名部门不会串数据，后端按 employees.department_id 过滤
    ...departments.map((d) => ({ value: d.id, label: d.name })),
  ];
  const employeeOptions = employees.map((e) => ({
    value: e.id,
    label: `${e.name} (${e.department_name || e.employee_no})`,
  }));

  const pushToast = (type: Toast['variant'], message: string) => {
    const id = Date.now().toString();
    setToasts((prev) => [...prev, { id, variant: type, message }]);
    setTimeout(() => setToasts((prev) => prev.filter((t) => t.id !== id)), 3000);
  };

  const deleteMutation = useMutation({
    mutationFn: async (id: string) => {
      await attendanceApi.delete(id);
      return id;
    },
    onSuccess: () => {
      queryClient.invalidateQueries({ queryKey: QUERY_KEY });
      setDeleteTarget(null);
      pushToast('success', t('hrm.attendance_redesign_page.k60'));
    },
    onError: () => {
      pushToast('error', t('hrm.attendance_redesign_page.k61'));
    },
  });

  const createMutation = useMutation({
    mutationFn: async (data: Partial<AttendanceRecord> & { work_hours?: number }) => {
      // 后端 date 是 DateTime<Utc>，必须传 RFC3339；状态只接受 normal/late/early_leave
      const payload = {
        employee_id: data.employee_id,
        date: data.date ? `${data.date}T00:00:00Z` : '',
        check_in: data.check_in,
        check_out: data.check_out,
        status: data.status,
        work_hours: data.work_hours,
        notes: data.remark,
      };
      await attendanceApi.create(payload);
      return data;
    },
    onSuccess: () => {
      queryClient.invalidateQueries({ queryKey: QUERY_KEY });
      setCreateModalOpen(false);
      pushToast('success', t('hrm.attendance_redesign_page.k62'));
    },
    onError: () => {
      pushToast('error', t('hrm.attendance_redesign_page.k63'));
    },
  });

  const updateMutation = useMutation({
    mutationFn: async ({ id, data }: { id: string; data: Partial<AttendanceRecord> }) => {
      const payload = {
        check_in: data.check_in,
        check_out: data.check_out,
        status: data.status,
        // null 表示"未结算工时"，不提交该字段以免把已有工时清零
        work_hours: data.work_hours ?? undefined,
        notes: data.remark,
      };
      await attendanceApi.update(id, payload);
      return { id, data };
    },
    onSuccess: () => {
      queryClient.invalidateQueries({ queryKey: QUERY_KEY });
      setCreateModalOpen(false);
      pushToast('success', t('hrm.attendance_redesign_page.k64'));
    },
    onError: () => {
      pushToast('error', t('hrm.attendance_redesign_page.k65'));
    },
  });

  // 服务端分页：直接使用 API 返回的数据，不再本地筛选和分页
  const filteredRecords = records;
  const totalItems = data?.total || 0;
  const totalPages = Math.max(1, Math.ceil(totalItems / pageSize));
  const pagedRecords = filteredRecords;

  useEffect(() => {
    setCurrentPage(1);
  }, [activeTab, deptFilter, debouncedSearch]);

  const stats = useMemo(() => {
    const summary = summaryQuery.data;
    return {
      // 统计卡取服务端聚合；接口失败时为 null → 卡片显示占位，不伪造 0
      total: summary ? String(summary.total) : EMPTY,
      normal: summary ? String(summary.normal) : EMPTY,
      abnormal: summary ? String(summary.late + summary.early_leave) : EMPTY,
      totalWorkHours: summary ? summary.total_work_hours.toFixed(1) : EMPTY,
    };
  }, [summaryQuery.data]);

  const tabsConfig = useMemo(
    () => [
      { id: 'all', label: t('hrm.attendance_redesign_page.k14') },
      { id: 'normal', label: t('hrm.attendance_redesign_page.k15'), badge: stats.normal },
      { id: 'abnormal', label: t('hrm.attendance_redesign_page.k16'), badge: stats.abnormal },
      // 请假状态当前无写入方，页签按后端筛选真实返回空集，徽标不臆造数字
    ],
    [stats, t]
  );

  const columns: DataTableColumn<AttendanceRecord>[] = useMemo(
    () => [
      {
        key: 'date',
        header: t('hrm.attendance_redesign_page.k22'),
        sortable: true,
        render: (row) => <span className={styles.il1}>{row.date || EMPTY}</span>,
      },
      {
        key: 'emp_no',
        header: t('hrm.attendance_redesign_page.k23'),
        render: (row) => <span className={styles.il2}>{row.emp_no || EMPTY}</span>,
      },
      {
        key: 'employee_name',
        header: t('hrm.attendance_redesign_page.k24'),
        render: (row) => (
          <div className={styles.il3}>
            {row.employee_name || EMPTY}
            {row.department ? (
              <span
                style={{
                  marginLeft: 'var(--space-2)',
                  color: 'var(--text-tertiary)',
                  fontSize: designTokens.typography.fontSize.xs,
                }}
              >
                {row.department}
              </span>
            ) : null}
          </div>
        ),
      },
      {
        key: 'check_in',
        header: t('hrm.attendance_redesign_page.k25'),
        align: 'center',
        render: (row) => <span className={styles.il4}>{row.check_in || EMPTY}</span>,
      },
      {
        key: 'check_out',
        header: t('hrm.attendance_redesign_page.k26'),
        align: 'center',
        render: (row) => <span className={styles.il5}>{row.check_out || EMPTY}</span>,
      },
      {
        key: 'work_hours',
        header: t('hrm.attendance_redesign_page.k27'),
        align: 'right',
        sortable: true,
        render: (row) => (
          <span className={styles.il6}>
            {row.work_hours === null ? EMPTY : `${row.work_hours}h`}
          </span>
        ),
      },
      {
        // 后端无加班字段（hrm.attendance_records 无该列），原"加班"列恒为 '-'，改为真实存在的备注
        key: 'remark',
        header: t('hrm.attendance_redesign_page.k43'),
        render: (row) => (
          <span style={{ color: row.remark ? 'var(--text-secondary)' : 'var(--text-tertiary)' }}>
            {row.remark || EMPTY}
          </span>
        ),
      },
      {
        key: 'status',
        header: t('hrm.attendance_redesign_page.k29'),
        align: 'center',
        render: (row) => {
          const config = statusConfig[row.status] || statusConfig.normal;
          return <Badge variant={config.variant}>{config.label}</Badge>;
        },
      },
      {
        key: 'actions',
        header: t('hrm.attendance_redesign_page.k30'),
        align: 'right',
        render: (row) => (
          <div className={styles.il7}>
            <Button
              variant='ghost'
              size='sm'
              leftIcon={<Eye size={14} />}
              onClick={() => {
                setSelectedRecord(row);
                setDetailDrawerOpen(true);
              }}
            >
              {t('hrm.attendance_redesign_page.k31')}
            </Button>
            <Button
              variant='ghost'
              size='sm'
              leftIcon={<Edit2 size={14} />}
              onClick={() => {
                setSelectedRecord(row);
                setCreateModalOpen(true);
              }}
            >
              {t('hrm.attendance_redesign_page.k32')}
            </Button>
            <Button
              variant='ghost'
              size='sm'
              leftIcon={<Trash2 size={14} />}
              onClick={() => setDeleteTarget(row)}
            >
              {t('hrm.attendance_redesign_page.k33')}
            </Button>
          </div>
        ),
      },
    ],
    [setSelectedRecord, setDetailDrawerOpen, setCreateModalOpen, setDeleteTarget, t]
  );

  return (
    <>
      <ListPageTemplate<AttendanceRecord>
        header={{
          title: t('hrm.attendance_redesign_page.k0'),
          subtitle: t('hrm.attendance_redesign_page.k1'),
          breadcrumbs: [
            { label: t('hrm.attendance_redesign_page.k2'), href: '/dashboard' },
            { label: t('hrm.attendance_redesign_page.k3') },
            { label: t('hrm.attendance_redesign_page.k0') },
          ],
        }}
        toolbar={
          <>
            <div className={styles.il8}>
              <Input
                placeholder={t('hrm.attendance_redesign_page.k4')}
                value={searchQuery}
                onChange={(e) => setSearchQuery(e.target.value)}
                leftIcon={<Search size={16} />}
                className={styles.il9}
              />
              <Select
                value={deptFilter}
                onChange={(e) => setDeptFilter(e.target.value)}
                options={departmentOptions}
                className={styles.il10}
              />
            </div>
            <div className={styles.il11}>
              <Button
                variant='ghost'
                leftIcon={<RefreshCw size={16} />}
                onClick={() => refetch()}
              >
                {t('hrm.attendance_redesign_page.k6')}
              </Button>
              <Button
                variant='primary'
                leftIcon={<Plus size={16} />}
                onClick={() => {
                  setSelectedRecord(null);
                  setCreateModalOpen(true);
                }}
              >
                {t('hrm.attendance_redesign_page.k7')}
              </Button>
            </div>
          </>
        }
        columns={columns}
        data={pagedRecords}
        rowKey='id'
        loading={isLoading}
        error={error ? (error as Error).message : null}
        emptyTitle={t('hrm.attendance_redesign_page.k8')}
        emptyDescription={t('hrm.attendance_redesign_page.k9')}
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
              label={t('hrm.attendance_redesign_page.k10')}
              value={stats.total}
              icon={Calendar}
              accent='cyan'
            />
            <StatTile
              loading={isLoading}
              label={t('hrm.attendance_redesign_page.k11')}
              value={stats.normal}
              icon={CheckCircle}
              accent='success'
            />
            <StatTile
              loading={isLoading}
              label={t('hrm.attendance_redesign_page.k12')}
              value={stats.abnormal}
              icon={AlertTriangle}
              accent='warning'
            />
            <StatTile
              // 后端无加班列，原"总加班时长"恒为 0；改为真实可汇总的总工时
              loading={summaryQuery.isLoading}
              label={t('hrm.attendance_redesign_page.k67')}
              value={stats.totalWorkHours === EMPTY ? EMPTY : `${stats.totalWorkHours}h`}
              icon={Clock}
              accent='amber'
            />
          </div>
        }
      >
        <Tabs
          tabs={tabsConfig}
          activeTab={activeTab}
          onChange={(id) => setActiveTab(id as 'all' | 'normal' | 'abnormal')}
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

      {/* 考勤详情抽屉 */}
      <Drawer
        open={detailDrawerOpen}
        onClose={() => {
          setDetailDrawerOpen(false);
          setSelectedRecord(null);
        }}
        title={t('hrm.attendance_redesign_page.k36')}
        size='lg'
      >
        {selectedRecord && (
          <div style={colGap4}>
            <Card>
              <div className={styles.il13}>
                <div>
                  <div style={detailLabel}>{selectedRecord.date}</div>
                  <div className={styles.il14}>{selectedRecord.employee_name}</div>
                  <div className={styles.il15}>
                    {selectedRecord.department} · {selectedRecord.emp_no}
                  </div>
                </div>
                <Badge variant={statusConfig[selectedRecord.status]?.variant || 'default'}>
                  {statusConfig[selectedRecord.status]?.label ||
                    t('hrm.attendance_redesign_page.k34')}
                </Badge>
              </div>
            </Card>

            <Card title={t('hrm.attendance_redesign_page.k37')}>
              <div style={gridTwoCol}>
                <div>
                  <div style={detailLabel}>{t('hrm.attendance_redesign_page.k25')}</div>
                  <div className={styles.il16}>{selectedRecord.check_in}</div>
                </div>
                <div>
                  <div style={detailLabel}>{t('hrm.attendance_redesign_page.k26')}</div>
                  <div className={styles.il17}>{selectedRecord.check_out}</div>
                </div>
              </div>
            </Card>

            <Card title={t('hrm.attendance_redesign_page.k38')}>
              <div style={gridTwoCol}>
                <div>
                  <div style={detailLabel}>{t('hrm.attendance_redesign_page.k39')}</div>
                  <div className={styles.il18}>
                    {selectedRecord.work_hours === null
                      ? EMPTY
                      : `${selectedRecord.work_hours} ${t('hrm.attendance_redesign_page.k40')}`}
                  </div>
                </div>
                <div>
                  {/* 后端无加班列，原"加班时长"恒显示"无"；改为真实可读的备注 */}
                  <div style={detailLabel}>{t('hrm.attendance_redesign_page.k43')}</div>
                  <div style={{ fontSize: 'var(--type-sm)', color: 'var(--text-secondary)' }}>
                    {selectedRecord.remark || t('hrm.attendance_redesign_page.k42')}
                  </div>
                </div>
              </div>
            </Card>

            {selectedRecord.remark && (
              <Card title={t('hrm.attendance_redesign_page.k43')}>
                <p style={headingReset}>{selectedRecord.remark}</p>
              </Card>
            )}
          </div>
        )}
      </Drawer>

      {/* 补录/编辑考勤弹窗 */}
      <Modal
        open={createModalOpen}
        onClose={() => setCreateModalOpen(false)}
        title={
          selectedRecord
            ? t('hrm.attendance_redesign_page.k44')
            : t('hrm.attendance_redesign_page.k45')
        }
        size='lg'
        footer={
          <>
            <Button
              variant='ghost'
              onClick={() => setCreateModalOpen(false)}
            >
              {t('hrm.attendance_redesign_page.k46')}
            </Button>
            <Button
              variant='primary'
              onClick={() => {
                const employeeId =
                  (document.getElementById('field-1') as HTMLSelectElement)?.value || '';
                const workHoursRaw = (document.getElementById('field-6') as HTMLInputElement)
                  ?.value;
                const formData: Partial<AttendanceRecord> & { work_hours?: number } = {
                  employee_id: employeeId,
                  status: selectedRecord?.status || 'normal',
                  date: (document.getElementById('field-2') as HTMLInputElement)?.value || '',
                  check_in: (document.getElementById('field-3') as HTMLInputElement)?.value || '',
                  check_out: (document.getElementById('field-4') as HTMLInputElement)?.value || '',
                  work_hours: workHoursRaw ? Number(workHoursRaw) : undefined,
                  remark: (document.getElementById('field-7') as HTMLInputElement)?.value || '',
                };
                if (selectedRecord) {
                  updateMutation.mutate({ id: selectedRecord.id, data: formData });
                } else {
                  createMutation.mutate(formData);
                }
              }}
            >
              {selectedRecord
                ? t('hrm.attendance_redesign_page.k47')
                : t('hrm.attendance_redesign_page.k48')}
            </Button>
          </>
        }
      >
        <div style={colGap4}>
          <div className={styles.il19}>
            <div>
              <label
                htmlFor='field-1'
                style={sectionTitle}
              >
                {t('hrm.attendance_redesign_page.k49')}
              </label>
              <Select
                id='field-1'
                defaultValue={selectedRecord?.employee_id || employees[0]?.id || ''}
                options={employeeOptions}
                disabled={employeesQuery.isLoading}
                placeholder={
                  employeesQuery.isLoading
                    ? t('hrm.attendance_redesign_page.employee_loading')
                    : t('hrm.attendance_redesign_page.employee_empty')
                }
              />
            </div>
            <div>
              <label
                htmlFor='field-2'
                style={sectionTitle}
              >
                {t('hrm.attendance_redesign_page.k50')}
              </label>
              <Input
                id='field-2'
                type='date'
                defaultValue={selectedRecord?.date || new Date().toLocaleDateString('sv-SE')}
              />
            </div>
            <div>
              <label
                htmlFor='field-3'
                style={sectionTitle}
              >
                {t('hrm.attendance_redesign_page.k25')}
              </label>
              <Input
                id='field-3'
                type='time'
                defaultValue={selectedRecord?.check_in || '09:00'}
              />
            </div>
            <div>
              <label
                htmlFor='field-4'
                style={sectionTitle}
              >
                {t('hrm.attendance_redesign_page.k26')}
              </label>
              <Input
                id='field-4'
                type='time'
                defaultValue={selectedRecord?.check_out || '18:00'}
              />
            </div>
            <div>
              <label
                htmlFor='field-5'
                style={sectionTitle}
              >
                {t('hrm.attendance_redesign_page.k53')}
              </label>
              <Select
                id='field-5'
                defaultValue={selectedRecord?.status || 'normal'}
                options={[
                  // 只列后端词表内的值：normal / late / early_leave
                  { value: 'normal', label: t('hrm.attendance_redesign_page.k15') },
                  { value: 'late', label: t('hrm.attendance_redesign_page.k18') },
                  { value: 'early_leave', label: t('hrm.attendance_redesign_page.k19') },
                ]}
              />
            </div>
            <div>
              <label
                htmlFor='field-6'
                style={sectionTitle}
              >
                {t('hrm.attendance_redesign_page.k27')}
              </label>
              <Input
                id='field-6'
                type='number'
                placeholder={t('hrm.attendance_redesign_page.k55')}
                defaultValue={selectedRecord?.work_hours ?? ''}
              />
            </div>
          </div>
          <div>
            <label
              htmlFor='field-7'
              style={sectionTitle}
            >
              {t('hrm.attendance_redesign_page.k43')}
            </label>
            <Input
              id='field-7'
              placeholder={t('hrm.attendance_redesign_page.k56')}
              defaultValue={selectedRecord?.remark}
            />
          </div>
        </div>
      </Modal>

      {/* 删除确认弹窗 */}
      <Modal
        open={!!deleteTarget}
        onClose={() => setDeleteTarget(null)}
        title={t('hrm.attendance_redesign_page.k57')}
        size='sm'
        footer={
          <>
            <Button
              variant='ghost'
              onClick={() => setDeleteTarget(null)}
            >
              {t('hrm.attendance_redesign_page.k46')}
            </Button>
            <Button
              variant='danger'
              loading={deleteMutation.isPending}
              onClick={() => deleteTarget && deleteMutation.mutate(deleteTarget.id)}
            >
              {t('hrm.attendance_redesign_page.k58')}
            </Button>
          </>
        }
      >
        <p style={headingReset}>
          {t('hrm.attendance_redesign_page.k59', {
            name: deleteTarget?.employee_name,
            date: deleteTarget?.date,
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

export default HrmAttendanceRedesignPage;
