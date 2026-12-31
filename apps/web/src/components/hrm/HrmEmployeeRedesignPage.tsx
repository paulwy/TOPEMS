import { designTokens } from '@topems/tokens';
import React, { useCallback, useState, useEffect, useMemo } from 'react';
import styles from './HrmEmployeeRedesignPage.module.css';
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
  Users,
  UserCheck,
  UserMinus,
  Building,
  DollarSign,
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
import { employeeApi } from '@/api/hrm/employee';
import { departmentApi } from '@/api/hrm/department';
import { EMPTY_DISPLAY, formatDateTime } from '@/utils/format';
import type { Employee as ApiEmployee, EmployeeStats, Department } from '@/api/hrm/types';

import '@/theme/redesign-tokens.css';
import '@/theme/redesign-global.css';

const QUERY_KEY = ['hrm', 'employees'];

/**
 * 表格列 key → 后端排序字段。
 *
 * 后端只接受白名单列（`svc/hrm/src/services/employee_service.rs` 的
 * `employee_sort_column`），未知列会回退到工号；因此这里没登记的列
 * 也不该被标成 sortable，否则点了没反应。
 */
const SORT_FIELD_MAP: Record<string, string | undefined> = {
  emp_no: 'employee_number',
  hire_date: 'hire_date',
  salary: 'monthly_salary',
};

type EmployeeSort = { key: string; direction: 'asc' | 'desc' };

/** 员工管理列表默认口径：按工号升序（不是插入顺序）。 */
const DEFAULT_SORT: EmployeeSort = { key: 'emp_no', direction: 'asc' };

/** 后端默认排序字段，未知列也会回退到它（与后端白名单的兜底口径一致）。 */
const DEFAULT_SORT_FIELD = 'employee_number';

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

interface Employee {
  id: string;
  emp_no: string;
  name: string;
  department: string;
  department_id?: string;
  /** 空字符串表示后端未维护职位，渲染层不展示副标题 */
  position: string;
  /** 空字符串表示后端未维护职级，渲染层展示占位而不是猜测 P5 */
  level: 'P5' | 'P6' | 'P7' | 'P8' | 'M1' | 'M2' | '';
  status: 'active' | 'probation' | 'resigned' | '';
  phone: string;
  email: string;
  join_date: string;
  /** null 表示后端未返回薪资，与真实 0 区分 */
  salary: number | null;
  manager: string;
  created_at: string;
}

// 将 API 返回的 Employee 类型映射为页面使用的 Employee 类型
// 兼容后端字段名差异（主字段 + 可选别名），避免在映射内反复 as any
type RawApiEmployee = {
  id: string;
  emp_no?: string;
  employee_no?: string;
  name?: string;
  employee_name?: string;
  department?: string;
  department_name?: string;
  department_id?: string;
  position?: string;
  level?: string;
  joblevel?: string;
  status?: string;
  phone?: string;
  mobile?: string;
  email?: string;
  join_date?: string;
  hire_date?: string;
  salary?: number;
  manager?: string;
  leader?: string;
  created_at?: string;
};

// 后端若返回未解密的加密字段（aes-256-gcm / key_version / JSON blob），
// 前端兜底脱敏，避免把密文直接展示给用户（G7 数据渲染错误兜底）
const isEncryptedBlob = (v: string | undefined): boolean =>
  !!v && (v.includes('aes-256-gcm') || v.includes('key_version') || /^\{\s*"/.test(v));

// 部门字段出现 "0-" 等「数字前缀+空名」异常格式时兜底为 '-'
const normalizeDepartment = (v: string | undefined): string =>
  !v || /^\d+-$/.test(v.trim()) ? '-' : v.trim();

const mapApiEmployees = (
  apiEmployees: RawApiEmployee[],
  departments: Department[] = []
): Employee[] => {
  const departmentNames = new Map(departments.map((d) => [d.id, d.name]));
  return apiEmployees.map((e) => ({
    id: e.id,
    // 不臆造工号：后端没给就显示占位，避免把序号伪装成员工编号
    emp_no: e.emp_no || e.employee_no || EMPTY_DISPLAY,
    name: e.name || e.employee_name || EMPTY_DISPLAY,
    department: normalizeDepartment(
      e.department_name ||
        e.department ||
        (e.department_id ? departmentNames.get(e.department_id) : undefined)
    ),
    department_id: e.department_id,
    position: e.position || '',
    level: (e.joblevel || e.level || '') as Employee['level'],
    status: (e.status as Employee['status']) || '',
    phone: isEncryptedBlob(e.phone) ? EMPTY_DISPLAY : e.phone || e.mobile || EMPTY_DISPLAY,
    email: e.email || EMPTY_DISPLAY,
    join_date: e.join_date || e.hire_date || EMPTY_DISPLAY,
    salary: e.salary === null || e.salary === undefined ? null : Number(e.salary),
    manager: e.manager || e.leader || EMPTY_DISPLAY,
    created_at: e.created_at ?? EMPTY_DISPLAY,
  }));
};

const levelConfig = {
  P5: { label: 'P5', variant: 'default' as const },
  P6: { label: 'P6', variant: 'info' as const },
  P7: { label: 'P7', variant: 'cyan' as const },
  P8: { label: 'P8', variant: 'amber' as const },
  M1: { label: 'M1', variant: 'warning' as const },
  M2: { label: 'M2', variant: 'error' as const },
};

const statusConfig: Record<
  string,
  { label: string; variant: 'success' | 'warning' | 'info' | 'default' }
> = {
  active: { label: i18n.t('hrm.employee_redesign_page.k15'), variant: 'success' },
  probation: { label: i18n.t('hrm.employee_redesign_page.k16'), variant: 'warning' },
  resigned: { label: i18n.t('hrm.employee_redesign_page.k18'), variant: 'default' },
};

const formatSalary = (value: number | null) => {
  if (value === null || !Number.isFinite(value)) return EMPTY_DISPLAY;
  return `¥${value.toLocaleString('zh-CN')}`;
};

const HrmEmployeeRedesignPage: React.FC = () => {
  const { t } = useTranslation();
  const queryClient = useQueryClient();

  const [activeTab, setActiveTab] = useState<'all' | 'active' | 'probation' | 'resigned'>('all');
  const [searchQuery, setSearchQuery] = useState('');
  const [debouncedSearch, setDebouncedSearch] = useState('');
  const [deptFilter, setDeptFilter] = useState<string>('all');
  const [currentPage, setCurrentPage] = useState(1);
  const [pageSize, setPageSize] = useState(10);
  // 排序走服务端：翻页/筛选都带着同一组排序参数，避免“只排当前页”的假象
  const [sort, setSort] = useState<EmployeeSort>({ ...DEFAULT_SORT });

  const [detailDrawerOpen, setDetailDrawerOpen] = useState(false);
  const [selectedEmployee, setSelectedEmployee] = useState<Employee | null>(null);
  const [createModalOpen, setCreateModalOpen] = useState(false);
  const [deleteTarget, setDeleteTarget] = useState<Employee | null>(null);
  const [toasts, setToasts] = useState<Toast[]>([]);

  // 部门选项必须来自当前租户，不能再用演示常量（技术部/产品部/设计部/市场部）
  const { data: departments = [] } = useQuery<Department[]>({
    queryKey: ['hrm', 'departments', 'employee-options'],
    queryFn: async () => {
      const res = await departmentApi.list({ page_size: 100 });
      return res.code === 200 && res.data ? res.data.items || [] : [];
    },
    staleTime: 60_000,
  });

  useEffect(() => {
    const timer = setTimeout(() => setDebouncedSearch(searchQuery.trim()), 300);
    return () => clearTimeout(timer);
  }, [searchQuery]);

  const { data, isLoading, error, refetch } = useQuery({
    queryKey: [
      ...QUERY_KEY,
      currentPage,
      pageSize,
      debouncedSearch,
      deptFilter,
      activeTab,
      sort.key,
      sort.direction,
      departments.length,
    ],
    queryFn: async () => {
      try {
        // 尝试调用真实 API（服务端分页）
        const params: {
          page: number;
          page_size: number;
          search?: string;
          status?: string;
          department_id?: string;
          sort_by?: string;
          sort_order?: 'asc' | 'desc';
        } = {
          page: currentPage,
          page_size: pageSize,
          sort_by: SORT_FIELD_MAP[sort.key] ?? DEFAULT_SORT_FIELD,
          sort_order: sort.direction,
        };
        if (debouncedSearch) {
          params.search = debouncedSearch;
        }
        if (activeTab !== 'all') {
          params.status = activeTab;
        }
        if (deptFilter !== 'all') {
          params.department_id = deptFilter;
        }
        const res = await employeeApi.list(params);
        const resData = res as unknown as {
          data?: { list?: ApiEmployee[]; items?: ApiEmployee[]; total?: number } | ApiEmployee[];
        };
        let apiEmployees: ApiEmployee[] = [];
        let total = 0;
        if (Array.isArray(resData)) {
          apiEmployees = resData;
          total = resData.length;
        } else if (resData.data) {
          const dataObj = resData.data as {
            list?: ApiEmployee[];
            items?: ApiEmployee[];
            total?: number;
          };
          apiEmployees = Array.isArray(resData.data)
            ? resData.data
            : dataObj.list || dataObj.items || [];
          total = dataObj.total || apiEmployees.length;
        }
        if (Array.isArray(apiEmployees)) {
          return { employees: mapApiEmployees(apiEmployees, departments), total };
        }
        throw new Error(
          t('hrm.employee_redesign_page.list_unexpected_shape', '员工列表返回格式异常')
        );
      } catch (e) {
        console.error('[HRM Employees] List API failed:', e);
        throw e instanceof Error
          ? e
          : new Error(t('hrm.employee_redesign_page.k66', '员工列表加载失败'));
      }
    },
  });

  const employees = data?.employees || [];

  // 统计走服务端租户级聚合；失败时保持 undefined，让卡片显示占位，
  // 绝不用 0 填充——否则“接口挂了”和“确实没有员工”在页面上无法区分。
  const { data: employeeStats } = useQuery<EmployeeStats | null>({
    queryKey: [...QUERY_KEY, 'stats'],
    queryFn: async () => {
      const res = await employeeApi.stats();
      if (res.code === 200 && res.data) {
        return res.data;
      }
      throw new Error(res.message || t('hrm.employee_redesign_page.k65'));
    },
    retry: false,
    staleTime: 60_000,
  });

  const pushToast = (type: Toast['variant'], message: string) => {
    const id = Date.now().toString();
    setToasts((prev) => [...prev, { id, variant: type, message }]);
    setTimeout(() => setToasts((prev) => prev.filter((t) => t.id !== id)), 3000);
  };

  const deleteMutation = useMutation({
    mutationFn: async (id: string) => {
      await employeeApi.delete(id);
      return id;
    },
    onSuccess: () => {
      queryClient.invalidateQueries({ queryKey: QUERY_KEY });
      setDeleteTarget(null);
      pushToast('success', t('hrm.employee_redesign_page.k60'));
    },
    onError: () => {
      pushToast('error', t('hrm.employee_redesign_page.k61'));
    },
  });

  const createMutation = useMutation({
    mutationFn: async (data: Partial<Employee>) => {
      const payload = {
        name: data.name || '',
        employee_no: data.emp_no,
        department_id: data.department_id,
        position: data.position,
        joblevel: data.level,
        status: data.status,
        phone: data.phone,
        email: data.email,
        hire_date: data.join_date,
        // null 表示"未填写"，提交时不能变成显式 null 覆盖后端值
        salary: data.salary ?? undefined,
        manager: data.manager,
      };
      await employeeApi.create(payload);
      return data;
    },
    onSuccess: () => {
      queryClient.invalidateQueries({ queryKey: QUERY_KEY });
      setCreateModalOpen(false);
      pushToast('success', t('hrm.employee_redesign_page.k62'));
    },
    onError: () => {
      pushToast('error', t('hrm.employee_redesign_page.k63'));
    },
  });

  const updateMutation = useMutation({
    mutationFn: async ({ id, data }: { id: string; data: Partial<Employee> }) => {
      const payload = {
        name: data.name,
        department_id: data.department_id,
        position: data.position,
        joblevel: data.level,
        status: data.status,
        phone: data.phone,
        email: data.email,
        hire_date: data.join_date,
        salary: data.salary ?? undefined,
        manager: data.manager,
      };
      await employeeApi.update(id, payload);
      return { id, data };
    },
    onSuccess: () => {
      queryClient.invalidateQueries({ queryKey: QUERY_KEY });
      setCreateModalOpen(false);
      pushToast('success', t('hrm.employee_redesign_page.k64'));
    },
    onError: () => {
      pushToast('error', t('hrm.employee_redesign_page.k65'));
    },
  });

  // 服务端分页：直接使用 API 返回的数据；再按 pageSize 兜底切片，
  // 避免后端分页参数漂移时把整页数据全渲染出来（表格行数 > 工具栏“X 条/页”）。
  const filteredEmployees = employees;
  const totalItems = data?.total || 0;
  const totalPages = Math.max(1, Math.ceil(totalItems / pageSize));
  const pagedEmployees = filteredEmployees.slice(0, pageSize);

  useEffect(() => {
    setCurrentPage(1);
  }, [activeTab, deptFilter, debouncedSearch]);

  const stats = useMemo(
    () => ({
      // undefined 表示统计不可用，交给 StatTile 渲染占位
      total: employeeStats?.total,
      active: employeeStats?.active,
      probation: employeeStats?.probation,
      resigned: employeeStats?.resigned,
      totalSalary:
        employeeStats?.monthly_salary_total === null ||
        employeeStats?.monthly_salary_total === undefined
          ? null
          : Number(employeeStats.monthly_salary_total),
    }),
    [employeeStats]
  );

  const tabsConfig = useMemo(
    () => [
      { id: 'all', label: t('hrm.employee_redesign_page.k14') },
      { id: 'active', label: t('hrm.employee_redesign_page.k15'), badge: stats.active },
      { id: 'probation', label: t('hrm.employee_redesign_page.k16'), badge: stats.probation },
      {
        id: 'resigned',
        label: t('hrm.employee_redesign_page.k18'),
        badge: stats.resigned,
      },
    ],
    [stats, t]
  );

  const columns: DataTableColumn<Employee>[] = useMemo(
    () => [
      {
        key: 'emp_no',
        header: t('hrm.employee_redesign_page.k19'),
        sortable: true,
        render: (row) => <span className={styles.il1}>{row.emp_no}</span>,
      },
      {
        key: 'name',
        header: t('hrm.employee_redesign_page.k20'),
        render: (row) => (
          <div>
            <div className={styles.il2}>{row.name}</div>
            {/* 职位为空时不渲染副标题，避免每行挂一个孤立的 "-" */}
            {row.position && <div className={styles.il3}>{row.position}</div>}
          </div>
        ),
      },
      {
        key: 'department',
        header: t('hrm.employee_redesign_page.k21'),
        render: (row) => (
          <div className={styles.il4}>
            <Building
              size={14}
              className={styles.il5}
            />
            <span>{row.department}</span>
          </div>
        ),
      },
      {
        key: 'level',
        header: t('hrm.employee_redesign_page.k22'),
        align: 'center',
        render: (row) => {
          const config = row.level ? levelConfig[row.level] : undefined;
          if (!config) return <span className={styles.il6}>{EMPTY_DISPLAY}</span>;
          return <Badge variant={config.variant}>{config.label}</Badge>;
        },
      },
      {
        key: 'phone',
        header: t('hrm.employee_redesign_page.k23'),
        render: (row) => <span className={styles.il6}>{row.phone}</span>,
      },
      {
        key: 'salary',
        header: t('hrm.employee_redesign_page.k24'),
        align: 'right',
        sortable: true,
        render: (row) => <span className={styles.il7}>{formatSalary(row.salary)}</span>,
      },
      {
        key: 'join_date',
        header: t('hrm.employee_redesign_page.k25'),
        sortable: true,
      },
      {
        key: 'status',
        header: t('hrm.employee_redesign_page.k26'),
        align: 'center',
        render: (row) => {
          const config = row.status ? statusConfig[row.status] : undefined;
          if (!config) return <span className={styles.il6}>{EMPTY_DISPLAY}</span>;
          return <Badge variant={config.variant}>{config.label}</Badge>;
        },
      },
      {
        key: 'actions',
        header: t('hrm.employee_redesign_page.k27'),
        align: 'right',
        render: (row) => (
          <div className={styles.il8}>
            <Button
              variant='ghost'
              size='sm'
              leftIcon={<Eye size={14} />}
              onClick={() => {
                setSelectedEmployee(row);
                setDetailDrawerOpen(true);
              }}
            >
              {t('hrm.employee_redesign_page.k28')}
            </Button>
            <Button
              variant='ghost'
              size='sm'
              leftIcon={<Edit2 size={14} />}
              onClick={() => {
                setSelectedEmployee(row);
                setCreateModalOpen(true);
              }}
            >
              {t('hrm.employee_redesign_page.k29')}
            </Button>
            <Button
              variant='ghost'
              size='sm'
              leftIcon={<Trash2 size={14} />}
              onClick={() => setDeleteTarget(row)}
            >
              {t('hrm.employee_redesign_page.k30')}
            </Button>
          </div>
        ),
      },
    ],
    [setSelectedEmployee, setDetailDrawerOpen, setCreateModalOpen, setDeleteTarget, t]
  );

  const departmentOptions = useMemo(
    () => [
      { value: 'all', label: t('hrm.employee_redesign_page.k5') },
      ...departments.map((dept) => ({ value: dept.id, label: dept.name })),
    ],
    [departments, t]
  );

  // 列头点击改排序：排序变了，原页码不再成立，回到第 1 页。
  const handleSort = useCallback((key: string, direction: 'asc' | 'desc') => {
    setSort({ key, direction });
    setCurrentPage(1);
  }, []);

  return (
    <>
      <ListPageTemplate<Employee>
        header={{
          title: t('hrm.employee_redesign_page.k0'),
          subtitle: t('hrm.employee_redesign_page.k1'),
          breadcrumbs: [
            { label: t('hrm.employee_redesign_page.k2'), href: '/dashboard' },
            { label: t('hrm.employee_redesign_page.k3') },
            { label: t('hrm.employee_redesign_page.k0') },
          ],
        }}
        toolbar={
          <>
            <div className={styles.il9}>
              <Input
                placeholder={t('hrm.employee_redesign_page.k4')}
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
                {t('hrm.employee_redesign_page.k6')}
              </Button>
              <Button
                variant='primary'
                leftIcon={<Plus size={16} />}
                onClick={() => {
                  setSelectedEmployee(null);
                  setCreateModalOpen(true);
                }}
              >
                {t('hrm.employee_redesign_page.k7')}
              </Button>
            </div>
          </>
        }
        columns={columns}
        data={pagedEmployees}
        rowKey='id'
        loading={isLoading}
        error={error ? (error as Error).message : null}
        emptyTitle={t('hrm.employee_redesign_page.k8')}
        emptyDescription={t('hrm.employee_redesign_page.k9')}
        tableProps={{ sort, onSort: handleSort }}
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
              label={t('hrm.employee_redesign_page.k10')}
              value={stats.total}
              icon={Users}
              accent='cyan'
            />
            <StatTile
              loading={isLoading}
              label={t('hrm.employee_redesign_page.k11')}
              value={stats.active}
              icon={UserCheck}
              accent='success'
            />
            <StatTile
              loading={isLoading}
              label={t('hrm.employee_redesign_page.k12')}
              value={stats.probation}
              icon={UserMinus}
              accent='warning'
            />
            <StatTile
              loading={isLoading}
              label={t('hrm.employee_redesign_page.k13')}
              value={formatSalary(stats.totalSalary)}
              icon={DollarSign}
              accent='amber'
            />
          </div>
        }
      >
        <Tabs
          tabs={tabsConfig}
          activeTab={activeTab}
          onChange={(id) => setActiveTab(id as 'all' | 'active' | 'probation' | 'resigned')}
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

      {/* 员工详情抽屉 */}
      <Drawer
        open={detailDrawerOpen}
        onClose={() => {
          setDetailDrawerOpen(false);
          setSelectedEmployee(null);
        }}
        title={t('hrm.employee_redesign_page.k33')}
        size='lg'
      >
        {selectedEmployee && (
          <div style={colGap4}>
            <Card>
              <div className={styles.il13}>
                <div>
                  <div style={detailLabel}>{selectedEmployee.emp_no}</div>
                  <div className={styles.il14}>{selectedEmployee.name}</div>
                  <div className={styles.il15}>
                    {[selectedEmployee.department, selectedEmployee.position]
                      .filter((v) => v && v !== EMPTY_DISPLAY)
                      .join(' · ') || EMPTY_DISPLAY}
                  </div>
                </div>
                <div style={rowGap2}>
                  <Badge
                    variant={
                      (selectedEmployee.level && levelConfig[selectedEmployee.level]?.variant) ||
                      'default'
                    }
                  >
                    {(selectedEmployee.level && levelConfig[selectedEmployee.level]?.label) ||
                      EMPTY_DISPLAY}
                  </Badge>
                  <Badge
                    variant={
                      (selectedEmployee.status && statusConfig[selectedEmployee.status]?.variant) ||
                      'default'
                    }
                  >
                    {(selectedEmployee.status && statusConfig[selectedEmployee.status]?.label) ||
                      EMPTY_DISPLAY}
                  </Badge>
                </div>
              </div>
            </Card>

            <Card title={t('hrm.employee_redesign_page.k34')}>
              <div style={gridTwoCol}>
                <div>
                  <div style={detailLabel}>{t('hrm.employee_redesign_page.k23')}</div>
                  <div className={styles.il16}>{selectedEmployee.phone}</div>
                </div>
                <div>
                  <div style={detailLabel}>{t('hrm.employee_redesign_page.k35')}</div>
                  <div className={styles.il17}>{selectedEmployee.email}</div>
                </div>
                <div>
                  <div style={detailLabel}>{t('hrm.employee_redesign_page.k36')}</div>
                  <div className={styles.il18}>{selectedEmployee.manager}</div>
                </div>
                <div>
                  <div style={detailLabel}>{t('hrm.employee_redesign_page.k25')}</div>
                  <div className={styles.il19}>{selectedEmployee.join_date}</div>
                </div>
              </div>
            </Card>

            <Card title={t('hrm.employee_redesign_page.k37')}>
              <div style={gridTwoCol}>
                <div>
                  <div style={detailLabel}>{t('hrm.employee_redesign_page.k24')}</div>
                  <div className={styles.il20}>{formatSalary(selectedEmployee.salary)}</div>
                </div>
                <div>
                  <div style={detailLabel}>{t('hrm.employee_redesign_page.k38')}</div>
                  <div className={styles.il21}>{formatDateTime(selectedEmployee.created_at)}</div>
                </div>
              </div>
            </Card>
          </div>
        )}
      </Drawer>

      {/* 新建/编辑员工弹窗 */}
      <Modal
        open={createModalOpen}
        onClose={() => setCreateModalOpen(false)}
        title={
          selectedEmployee
            ? t('hrm.employee_redesign_page.k39')
            : t('hrm.employee_redesign_page.k40')
        }
        size='lg'
        footer={
          <>
            <Button
              variant='ghost'
              onClick={() => setCreateModalOpen(false)}
            >
              {t('hrm.employee_redesign_page.k41')}
            </Button>
            <Button
              variant='primary'
              onClick={() => {
                const formData: Partial<Employee> = {
                  name: (document.getElementById('field-1') as HTMLInputElement)?.value || '',
                  emp_no: (document.getElementById('field-2') as HTMLInputElement)?.value || '',
                  department_id:
                    (document.getElementById('field-3') as HTMLSelectElement)?.value || undefined,
                  position: (document.getElementById('field-4') as HTMLInputElement)?.value || '',
                  level:
                    ((document.getElementById('field-5') as HTMLSelectElement)
                      ?.value as Employee['level']) || 'P5',
                  phone: (document.getElementById('field-7') as HTMLInputElement)?.value || '',
                  join_date: (document.getElementById('field-8') as HTMLInputElement)?.value || '',
                  salary: Number(
                    (document.getElementById('field-6') as HTMLInputElement)?.value || 0
                  ),
                };
                if (selectedEmployee) {
                  updateMutation.mutate({ id: selectedEmployee.id, data: formData });
                } else {
                  createMutation.mutate(formData);
                }
              }}
            >
              {selectedEmployee
                ? t('hrm.employee_redesign_page.k42')
                : t('hrm.employee_redesign_page.k43')}
            </Button>
          </>
        }
      >
        <div
          key={selectedEmployee?.id ?? 'create'}
          style={colGap4}
        >
          <div className={styles.il22}>
            <div>
              <label
                htmlFor='field-1'
                style={sectionTitle}
              >
                {t('hrm.employee_redesign_page.k44')}
              </label>
              <Input
                id='field-1'
                placeholder={t('hrm.employee_redesign_page.k45')}
                defaultValue={selectedEmployee?.name}
              />
            </div>
            <div>
              <label
                htmlFor='field-2'
                style={sectionTitle}
              >
                {t('hrm.employee_redesign_page.k46')}
              </label>
              <Input
                id='field-2'
                placeholder={t('hrm.employee_redesign_page.k47')}
                defaultValue={selectedEmployee?.emp_no}
              />
            </div>
            <div>
              <label
                htmlFor='field-3'
                style={sectionTitle}
              >
                {t('hrm.employee_redesign_page.k48')}
              </label>
              <Select
                id='field-3'
                defaultValue={
                  selectedEmployee?.department_id ||
                  departments.find((d) => d.name === selectedEmployee?.department)?.id
                }
                options={departments.map((dept) => ({
                  value: dept.id,
                  label: dept.name,
                }))}
              />
            </div>
            <div>
              <label
                htmlFor='field-4'
                style={sectionTitle}
              >
                {t('hrm.employee_redesign_page.k49')}
              </label>
              <Input
                id='field-4'
                placeholder={t('hrm.employee_redesign_page.k50')}
                defaultValue={selectedEmployee?.position}
              />
            </div>
            <div>
              <label
                htmlFor='field-5'
                style={sectionTitle}
              >
                {t('hrm.employee_redesign_page.k22')}
              </label>
              <Select
                id='field-5'
                // 未维护职级时留空：给 'P5' 兜底会把"保存其他字段"变成一次误设职级
                defaultValue={selectedEmployee?.level || ''}
                options={[
                  { value: '', label: EMPTY_DISPLAY },
                  { value: 'P5', label: 'P5' },
                  { value: 'P6', label: 'P6' },
                  { value: 'P7', label: 'P7' },
                  { value: 'P8', label: 'P8' },
                  { value: 'M1', label: 'M1' },
                  { value: 'M2', label: 'M2' },
                ]}
              />
            </div>
            <div>
              <label
                htmlFor='field-6'
                style={sectionTitle}
              >
                {t('hrm.employee_redesign_page.k52')}
              </label>
              <Input
                id='field-6'
                type='number'
                placeholder={t('hrm.employee_redesign_page.k53')}
                defaultValue={selectedEmployee?.salary ?? undefined}
              />
            </div>
            <div>
              <label
                htmlFor='field-7'
                style={sectionTitle}
              >
                {t('hrm.employee_redesign_page.k54')}
              </label>
              <Input
                id='field-7'
                placeholder={t('hrm.employee_redesign_page.k55')}
                defaultValue={selectedEmployee?.phone}
              />
            </div>
            <div>
              <label
                htmlFor='field-8'
                style={sectionTitle}
              >
                {t('hrm.employee_redesign_page.k56')}
              </label>
              <Input
                id='field-8'
                type='date'
                defaultValue={selectedEmployee?.join_date}
              />
            </div>
          </div>
        </div>
      </Modal>

      {/* 删除确认弹窗 */}
      <Modal
        open={!!deleteTarget}
        onClose={() => setDeleteTarget(null)}
        title={t('hrm.employee_redesign_page.k57')}
        size='sm'
        footer={
          <>
            <Button
              variant='ghost'
              onClick={() => setDeleteTarget(null)}
            >
              {t('hrm.employee_redesign_page.k41')}
            </Button>
            <Button
              variant='danger'
              loading={deleteMutation.isPending}
              onClick={() => deleteTarget && deleteMutation.mutate(deleteTarget.id)}
            >
              {t('hrm.employee_redesign_page.k58')}
            </Button>
          </>
        }
      >
        <p className={styles.il23}>
          {t('hrm.employee_redesign_page.k59', { name: deleteTarget?.name })}
        </p>
      </Modal>

      <ToastContainer
        toasts={toasts}
        onDismiss={(id) => setToasts((prev) => prev.filter((t) => t.id !== id))}
      />
    </>
  );
};

export default HrmEmployeeRedesignPage;
