import { designTokens } from '@topems/tokens';
import React, { useEffect, useMemo, useState } from 'react';
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { useTranslation } from 'react-i18next';
import {
  Plus,
  Search,
  RefreshCw,
  Eye,
  Edit2,
  Trash2,
  UserPlus,
  CheckCircle2,
  GraduationCap,
} from 'lucide-react';

import {
  Badge,
  Button,
  Card,
  Drawer,
  Input,
  Modal,
  Pagination,
  Select,
  Tabs,
  ToastContainer,
} from '@/components/ui';
import type { DataTableColumn, Toast } from '@/components/ui';
import { DataTable } from '@/components/ui/data';

import { trainingCourseApi, trainingRecordApi, trainingPlanApi } from '@/api/hrm/training';
import { employeeApi } from '@/api/hrm/employee';
import type { TrainingCourse, TrainingRecord, TrainingPlan, Employee } from '@/api/hrm/types';

const QUERY_KEY = ['hrm', 'training'];

// ---------------------------------------------------------------------------
// 响应解包：后端分页返回 { items, total, page, page_size }，兼容 list 别名
// ---------------------------------------------------------------------------
function unwrapItems<T>(res: unknown): T[] {
  const r = res as { data?: { items?: T[]; list?: T[] } | T[] } | undefined;
  if (!r) return [];
  if (Array.isArray(r)) return r;
  const data = r.data;
  if (Array.isArray(data)) return data;
  return data?.items ?? data?.list ?? [];
}

function unwrapTotal(res: unknown, fallback: number): number {
  const r = res as { data?: { total?: number } } | undefined;
  const total = r?.data?.total;
  return typeof total === 'number' ? total : fallback;
}

type CourseRow = TrainingCourse & { plan_name?: string };

type RecordRow = TrainingRecord & {
  course_name?: string;
  employee_name?: string;
  employee_no?: string;
};

const categoryOptions = [
  { value: 'onboarding', label: 'Onboarding' },
  { value: 'technical', label: 'Technical' },
  { value: 'management', label: 'Management' },
  { value: 'compliance', label: 'Compliance' },
  { value: 'other', label: 'Other' },
];

const levelOptions = [
  { value: 'basic', label: 'Basic' },
  { value: 'intermediate', label: 'Intermediate' },
  { value: 'advanced', label: 'Advanced' },
];

const completionConfig: Record<
  string,
  { label: string; variant: 'warning' | 'success' | 'default' | 'info' }
> = {
  in_progress: { label: 'In progress', variant: 'warning' },
  completed: { label: 'Completed', variant: 'success' },
  failed: { label: 'Failed', variant: 'default' },
};

const attendanceConfig: Record<string, { label: string; variant: 'info' | 'success' }> = {
  registered: { label: 'Registered', variant: 'info' },
  attended: { label: 'Attended', variant: 'success' },
};

const formatDate = (value?: string) => {
  if (!value) return '-';
  return value.slice(0, 10);
};

const HrmTrainingRedesignPage: React.FC = () => {
  const { t } = useTranslation('hrm');
  const queryClient = useQueryClient();

  const [activeTab, setActiveTab] = useState<'courses' | 'records'>('courses');
  const [searchQuery, setSearchQuery] = useState('');
  const [debouncedSearch, setDebouncedSearch] = useState('');
  const [currentPage, setCurrentPage] = useState(1);
  const [pageSize, setPageSize] = useState(10);

  // 课程新建/编辑
  const [courseModalOpen, setCourseModalOpen] = useState(false);
  const [editingCourse, setEditingCourse] = useState<CourseRow | null>(null);
  const [courseForm, setCourseForm] = useState({
    plan_id: '',
    name: '',
    category: 'onboarding',
    level: 'basic',
    duration_hours: '',
    instructor_name: '',
    location: '',
    max_participants: '',
    description: '',
  });

  // 报名
  const [enrollModalOpen, setEnrollModalOpen] = useState(false);
  const [enrollCourseId, setEnrollCourseId] = useState('');
  const [enrollEmployeeId, setEnrollEmployeeId] = useState('');

  // 详情 / 删除确认
  const [detailCourse, setDetailCourse] = useState<CourseRow | null>(null);
  const [detailOpen, setDetailOpen] = useState(false);
  const [deleteCourseTarget, setDeleteCourseTarget] = useState<CourseRow | null>(null);
  const [deleteRecordTarget, setDeleteRecordTarget] = useState<RecordRow | null>(null);

  // 记录事后补录 / 编辑
  const [recordEditOpen, setRecordEditOpen] = useState(false);
  const [editingRecord, setEditingRecord] = useState<RecordRow | null>(null);
  const [recordForm, setRecordForm] = useState({
    attendance_status: 'registered',
    completion_status: 'in_progress',
    score: '',
    certificate_no: '',
    completed_at: '',
    feedback: '',
  });

  const [toasts, setToasts] = useState<Toast[]>([]);

  useEffect(() => {
    const timer = setTimeout(() => setDebouncedSearch(searchQuery.trim()), 300);
    return () => clearTimeout(timer);
  }, [searchQuery]);

  useEffect(() => {
    setCurrentPage(1);
  }, [activeTab, debouncedSearch]);

  const pushToast = (variant: Toast['variant'], message: string) => {
    const id = Date.now().toString();
    setToasts((prev) => [...prev, { id, variant, message }]);
    setTimeout(() => setToasts((prev) => prev.filter((x) => x.id !== id)), 3000);
  };

  // ---- 字典：员工 / 计划 ----
  const { data: employeeDict } = useQuery({
    queryKey: [...QUERY_KEY, 'employees'],
    queryFn: async () => {
      const res = await employeeApi.list({ page: 1, pageSize: 100 });
      return unwrapItems<Employee>(res);
    },
  });

  const { data: planDict } = useQuery({
    queryKey: [...QUERY_KEY, 'plans'],
    queryFn: async () => {
      const res = await trainingPlanApi.list({ page: 1, pageSize: 100 });
      return unwrapItems<TrainingPlan>(res);
    },
  });

  const employeeMap = useMemo(() => {
    const map = new Map<string, { name: string; employee_no: string }>();
    (employeeDict ?? []).forEach((e) => {
      map.set(e.id, {
        name: e.name || '-',
        employee_no: e.employee_no || '',
      });
    });
    return map;
  }, [employeeDict]);

  const planMap = useMemo(() => {
    const map = new Map<string, string>();
    (planDict ?? []).forEach((p) => map.set(p.id, p.name));
    return map;
  }, [planDict]);

  // ---- 课程列表 ----
  const coursesQuery = useQuery({
    queryKey: [...QUERY_KEY, 'courses', currentPage, pageSize],
    queryFn: async () => {
      const res = await trainingCourseApi.list({ page: currentPage, pageSize });
      const items = unwrapItems<TrainingCourse>(res);
      const total = unwrapTotal(res, items.length);
      return { items, total };
    },
  });

  const courses: CourseRow[] = useMemo(() => {
    const rows = coursesQuery.data?.items ?? [];
    return rows.map((c) => ({ ...c, plan_name: c.plan_id ? planMap.get(c.plan_id) : undefined }));
  }, [coursesQuery.data, planMap]);

  const filteredCourses = useMemo(() => {
    if (!debouncedSearch) return courses;
    const kw = debouncedSearch.toLowerCase();
    return courses.filter(
      (c) =>
        c.name.toLowerCase().includes(kw) ||
        (c.code ?? '').toLowerCase().includes(kw) ||
        (c.instructor_name ?? '').toLowerCase().includes(kw)
    );
  }, [courses, debouncedSearch]);

  // ---- 学员记录列表 ----
  const recordsQuery = useQuery({
    queryKey: [...QUERY_KEY, 'records', currentPage, pageSize],
    queryFn: async () => {
      const res = await trainingRecordApi.list({ page: currentPage, pageSize });
      const items = unwrapItems<TrainingRecord>(res);
      const total = unwrapTotal(res, items.length);
      return { items, total };
    },
  });

  const courseNameMap = useMemo(() => {
    const map = new Map<string, string>();
    courses.forEach((c) => map.set(c.id, c.name));
    return map;
  }, [courses]);

  const records: RecordRow[] = useMemo(() => {
    const rows = recordsQuery.data?.items ?? [];
    return rows.map((r) => {
      const emp = employeeMap.get(r.employee_id);
      return {
        ...r,
        course_name: courseNameMap.get(r.course_id),
        employee_name: emp?.name,
        employee_no: emp?.employee_no,
      };
    });
  }, [recordsQuery.data, employeeMap, courseNameMap]);

  // ---- 变更 ----
  const invalidate = () => {
    queryClient.invalidateQueries({ queryKey: QUERY_KEY });
  };

  const saveCourseMutation = useMutation({
    mutationFn: async () => {
      const payload = {
        ...(courseForm.plan_id ? { plan_id: courseForm.plan_id } : {}),
        name: courseForm.name.trim(),
        category: courseForm.category,
        level: courseForm.level,
        description: courseForm.description.trim() || undefined,
        duration_hours: courseForm.duration_hours ? Number(courseForm.duration_hours) : undefined,
        instructor_name: courseForm.instructor_name.trim() || undefined,
        location: courseForm.location.trim() || undefined,
        max_participants: courseForm.max_participants
          ? Number(courseForm.max_participants)
          : undefined,
      };
      if (editingCourse) {
        await trainingCourseApi.update(editingCourse.id, payload);
      } else {
        await trainingCourseApi.create(payload);
      }
    },
    onSuccess: () => {
      invalidate();
      setCourseModalOpen(false);
      setEditingCourse(null);
      pushToast('success', t('hrm.training_redesign_page.course_saved', '课程已保存'));
    },
    onError: () => {
      pushToast('error', t('hrm.training_redesign_page.course_save_failed', '课程保存失败'));
    },
  });

  const deleteCourseMutation = useMutation({
    mutationFn: async (id: string) => {
      await trainingCourseApi.delete(id);
    },
    onSuccess: () => {
      invalidate();
      setDeleteCourseTarget(null);
      pushToast('success', t('hrm.training_redesign_page.course_deleted', '课程已删除'));
    },
    onError: () => {
      pushToast('error', t('hrm.training_redesign_page.delete_failed', '删除失败'));
    },
  });

  const enrollMutation = useMutation({
    mutationFn: async () => {
      await trainingRecordApi.enroll(enrollCourseId, enrollEmployeeId);
    },
    onSuccess: () => {
      invalidate();
      setEnrollModalOpen(false);
      setEnrollCourseId('');
      setEnrollEmployeeId('');
      pushToast('success', t('hrm.training_redesign_page.enrolled', '报名成功'));
    },
    onError: () => {
      pushToast('error', t('hrm.training_redesign_page.enroll_failed', '报名失败'));
    },
  });

  const completeMutation = useMutation({
    mutationFn: async (id: string) => {
      await trainingRecordApi.complete(id, {});
    },
    onSuccess: () => {
      invalidate();
      pushToast('success', t('hrm.training_redesign_page.completed', '已标记完成'));
    },
    onError: () => {
      pushToast('error', t('hrm.training_redesign_page.complete_failed', '标记完成失败'));
    },
  });

  const deleteRecordMutation = useMutation({
    mutationFn: async (id: string) => {
      await trainingRecordApi.delete(id);
    },
    onSuccess: () => {
      invalidate();
      setDeleteRecordTarget(null);
      pushToast('success', t('hrm.training_redesign_page.record_deleted', '记录已删除'));
    },
    onError: () => {
      pushToast('error', t('hrm.training_redesign_page.delete_failed', '删除失败'));
    },
  });

  const saveRecordMutation = useMutation({
    mutationFn: async () => {
      if (!editingRecord) return;
      const scoreVal = recordForm.score.trim();
      const completedAt = recordForm.completed_at.trim();
      const payload: Partial<TrainingRecord> = {
        attendance_status: recordForm.attendance_status,
        completion_status: recordForm.completion_status,
        ...(scoreVal !== '' ? { score: Number(scoreVal) } : {}),
        ...(recordForm.certificate_no.trim()
          ? { certificate_no: recordForm.certificate_no.trim() }
          : {}),
        ...(completedAt ? { completed_at: `${completedAt}T00:00:00Z` } : {}),
        ...(recordForm.feedback.trim() ? { feedback: recordForm.feedback.trim() } : {}),
      };
      await trainingRecordApi.update(editingRecord.id, payload);
    },
    onSuccess: () => {
      invalidate();
      setRecordEditOpen(false);
      setEditingRecord(null);
      pushToast('success', t('hrm.training_redesign_page.record_saved', '记录已保存'));
    },
    onError: () => {
      pushToast('error', t('hrm.training_redesign_page.record_save_failed', '记录保存失败'));
    },
  });

  const openCreateCourse = () => {
    setEditingCourse(null);
    setCourseForm({
      plan_id: '',
      name: '',
      category: 'onboarding',
      level: 'basic',
      duration_hours: '',
      instructor_name: '',
      location: '',
      max_participants: '',
      description: '',
    });
    setCourseModalOpen(true);
  };

  const openEnroll = (courseId?: string) => {
    setEnrollCourseId(courseId ?? '');
    setEnrollEmployeeId('');
    setEnrollModalOpen(true);
  };

  const openEditCourse = (row: CourseRow) => {
    setEditingCourse(row);
    setCourseForm({
      plan_id: row.plan_id ?? '',
      name: row.name,
      category: row.category || 'onboarding',
      level: row.level || 'basic',
      duration_hours: row.duration_hours != null ? String(row.duration_hours) : '',
      instructor_name: row.instructor_name || '',
      location: row.location || '',
      max_participants: row.max_participants != null ? String(row.max_participants) : '',
      description: row.description || '',
    });
    setCourseModalOpen(true);
  };

  const openEditRecord = (row: RecordRow) => {
    setEditingRecord(row);
    setRecordForm({
      attendance_status: row.attendance_status || 'registered',
      completion_status: row.completion_status || 'in_progress',
      score: row.score != null ? String(row.score) : '',
      certificate_no: row.certificate_no || '',
      completed_at: row.completed_at ? row.completed_at.slice(0, 10) : '',
      feedback: row.feedback || '',
    });
    setRecordEditOpen(true);
  };

  // ---- 表格列 ----
  const courseColumns: DataTableColumn<CourseRow>[] = useMemo(
    () => [
      {
        key: 'name',
        header: t('hrm.training_redesign_page.col_course', '课程'),
        render: (row) => (
          <div>
            <div style={{ fontWeight: 500 }}>{row.name}</div>
            <div
              style={{
                fontSize: designTokens.typography.fontSize.xs,
                color: 'var(--text-secondary)',
              }}
            >
              {row.code || '-'}
              {row.plan_name ? ` · ${row.plan_name}` : ''}
            </div>
          </div>
        ),
      },
      {
        key: 'category',
        header: t('hrm.training_redesign_page.col_category', '类别'),
        render: (row) => <Badge variant='info'>{row.category || '-'}</Badge>,
      },
      {
        key: 'level',
        header: t('hrm.training_redesign_page.col_level', '级别'),
        render: (row) => row.level || '-',
      },
      {
        key: 'instructor_name',
        header: t('hrm.training_redesign_page.col_instructor', '讲师'),
        render: (row) => row.instructor_name || '-',
      },
      {
        key: 'location',
        header: t('hrm.training_redesign_page.col_location', '地点'),
        render: (row) => row.location || '-',
      },
      {
        key: 'duration_hours',
        header: t('hrm.training_redesign_page.col_hours', '时长(h)'),
        align: 'right',
        render: (row) => (row.duration_hours != null ? row.duration_hours : '-'),
      },
      {
        key: 'max_participants',
        header: t('hrm.training_redesign_page.col_capacity', '人数上限'),
        align: 'right',
        render: (row) => (row.max_participants != null ? row.max_participants : '-'),
      },
      {
        key: 'status',
        header: t('hrm.training_redesign_page.col_status', '状态'),
        align: 'center',
        render: (row) => (
          <Badge variant={row.status === 'active' ? 'success' : 'default'}>
            {row.status === 'active'
              ? t('hrm.training_redesign_page.status_active', '进行中')
              : t('hrm.training_redesign_page.status_inactive', '已停用')}
          </Badge>
        ),
      },
      {
        key: 'actions',
        header: t('hrm.training_redesign_page.col_actions', '操作'),
        align: 'right',
        writeOnly: true,
        render: (row) => (
          <div style={{ display: 'flex', gap: 'var(--space-2)', justifyContent: 'flex-end' }}>
            <Button
              variant='ghost'
              size='sm'
              leftIcon={<Eye size={14} />}
              onClick={() => {
                setDetailCourse(row);
                setDetailOpen(true);
              }}
            >
              {t('hrm.training_redesign_page.view', '查看')}
            </Button>
            <Button
              variant='ghost'
              size='sm'
              leftIcon={<Edit2 size={14} />}
              onClick={() => openEditCourse(row)}
            >
              {t('hrm.training_redesign_page.edit', '编辑')}
            </Button>
            <Button
              variant='ghost'
              size='sm'
              leftIcon={<UserPlus size={14} />}
              onClick={() => openEnroll(row.id)}
            >
              {t('hrm.training_redesign_page.enroll', '报名')}
            </Button>
            <Button
              variant='ghost'
              size='sm'
              leftIcon={<Trash2 size={14} />}
              onClick={() => setDeleteCourseTarget(row)}
            >
              {t('hrm.training_redesign_page.delete', '删除')}
            </Button>
          </div>
        ),
      },
    ],
    [t]
  );

  const recordColumns: DataTableColumn<RecordRow>[] = useMemo(
    () => [
      {
        key: 'course_name',
        header: t('hrm.training_redesign_page.col_course', '课程'),
        render: (row) => row.course_name || row.course_id.slice(0, 8),
      },
      {
        key: 'employee_name',
        header: t('hrm.training_redesign_page.col_employee', '员工'),
        render: (row) => (
          <div>
            <div style={{ fontWeight: 500 }}>{row.employee_name || '-'}</div>
            <div
              style={{
                fontSize: designTokens.typography.fontSize.xs,
                color: 'var(--text-secondary)',
              }}
            >
              {row.employee_no || row.employee_id.slice(0, 8)}
            </div>
          </div>
        ),
      },
      {
        key: 'enrollment_date',
        header: t('hrm.training_redesign_page.col_enroll_date', '报名日期'),
        render: (row) => formatDate(row.enrollment_date),
      },
      {
        key: 'attendance_status',
        header: t('hrm.training_redesign_page.col_attendance', '出勤'),
        align: 'center',
        render: (row) => {
          const cfg = attendanceConfig[row.attendance_status];
          return cfg ? (
            <Badge variant={cfg.variant}>{cfg.label}</Badge>
          ) : (
            row.attendance_status || '-'
          );
        },
      },
      {
        key: 'completion_status',
        header: t('hrm.training_redesign_page.col_completion', '完成状态'),
        align: 'center',
        render: (row) => {
          const cfg = completionConfig[row.completion_status];
          return cfg ? (
            <Badge variant={cfg.variant}>{cfg.label}</Badge>
          ) : (
            row.completion_status || '-'
          );
        },
      },
      {
        key: 'score',
        header: t('hrm.training_redesign_page.col_score', '分数'),
        align: 'right',
        render: (row) => (row.score != null ? row.score : '-'),
      },
      {
        key: 'actions',
        header: t('hrm.training_redesign_page.col_actions', '操作'),
        align: 'right',
        writeOnly: true,
        render: (row) => (
          <div style={{ display: 'flex', gap: 'var(--space-2)', justifyContent: 'flex-end' }}>
            {row.completion_status === 'in_progress' && (
              <Button
                variant='ghost'
                size='sm'
                leftIcon={<CheckCircle2 size={14} />}
                onClick={() => completeMutation.mutate(row.id)}
              >
                {t('hrm.training_redesign_page.mark_complete', '完成')}
              </Button>
            )}
            <Button
              variant='ghost'
              size='sm'
              leftIcon={<Edit2 size={14} />}
              onClick={() => openEditRecord(row)}
            >
              {t('hrm.training_redesign_page.edit', '编辑')}
            </Button>
            <Button
              variant='ghost'
              size='sm'
              leftIcon={<Trash2 size={14} />}
              onClick={() => setDeleteRecordTarget(row)}
            >
              {t('hrm.training_redesign_page.delete', '删除')}
            </Button>
          </div>
        ),
      },
    ],
    [t, completeMutation]
  );

  const totalItems =
    activeTab === 'courses' ? (coursesQuery.data?.total ?? 0) : (recordsQuery.data?.total ?? 0);
  const totalPages = Math.max(1, Math.ceil(totalItems / pageSize));

  const employeeOptions = useMemo(
    () =>
      (employeeDict ?? []).map((e) => ({
        value: e.id,
        label: `${e.name || '-'}${e.employee_no ? ` (${e.employee_no})` : ''}`,
      })),
    [employeeDict]
  );

  const planOptions = useMemo(
    () => [
      { value: '', label: t('hrm.training_redesign_page.no_plan', '不关联计划') },
      ...(planDict ?? []).map((p) => ({ value: p.id, label: p.name })),
    ],
    [planDict, t]
  );

  const courseOptions = useMemo(
    () =>
      courses.map((c) => ({
        value: c.id,
        label: `${c.name}${c.code ? ` (${c.code})` : ''}`,
      })),
    [courses]
  );

  return (
    <>
      <div style={{ display: 'flex', flexDirection: 'column', gap: 'var(--space-4)' }}>
        <div>
          <h2 style={{ margin: 0, fontSize: 'var(--type-xl)', fontWeight: 600 }}>
            <GraduationCap
              size={20}
              style={{ verticalAlign: '-3px', marginRight: 'var(--space-2)' }}
            />
            {t('hrm.training_redesign_page.title', '培训管理')}
          </h2>
          <p
            style={{
              margin: 'var(--space-1) 0 0',
              color: 'var(--text-secondary)',
              fontSize: designTokens.typography.fontSize.scale['0.8125rem'],
            }}
          >
            {t('hrm.training_redesign_page.subtitle', '维护培训课程与学员报名记录')}
          </p>
        </div>

        <div
          style={{
            display: 'flex',
            gap: 'var(--space-2)',
            justifyContent: 'space-between',
            flexWrap: 'wrap',
          }}
        >
          <div style={{ display: 'flex', gap: 'var(--space-2)' }}>
            <Input
              placeholder={t('hrm.training_redesign_page.search', '搜索课程 / 讲师')}
              value={searchQuery}
              onChange={(e) => setSearchQuery(e.target.value)}
              leftIcon={<Search size={16} />}
            />
            <Button
              variant='ghost'
              leftIcon={<RefreshCw size={16} />}
              onClick={() => {
                coursesQuery.refetch();
                recordsQuery.refetch();
              }}
            >
              {t('hrm.training_redesign_page.refresh', '刷新')}
            </Button>
          </div>
          <Button
            variant='primary'
            leftIcon={<Plus size={16} />}
            onClick={openCreateCourse}
          >
            {t('hrm.training_redesign_page.new_course', '新建课程')}
          </Button>
        </div>

        <Tabs
          tabs={[
            {
              id: 'courses',
              label: t('hrm.training_redesign_page.tab_courses', '课程'),
              badge: courses.length,
            },
            {
              id: 'records',
              label: t('hrm.training_redesign_page.tab_records', '学员记录'),
              badge: records.length,
            },
          ]}
          activeTab={activeTab}
          onChange={(id) => setActiveTab(id as 'courses' | 'records')}
        />

        {activeTab === 'courses' ? (
          <DataTable<CourseRow>
            columns={courseColumns}
            data={filteredCourses}
            rowKey='id'
            loading={coursesQuery.isLoading}
            emptyTitle={t('hrm.training_redesign_page.no_course', '暂无培训课程')}
            emptyDescription={t(
              'hrm.training_redesign_page.no_course_desc',
              'Click "New course" to create the first course'
            )}
          />
        ) : (
          <DataTable<RecordRow>
            columns={recordColumns}
            data={records}
            rowKey='id'
            loading={recordsQuery.isLoading}
            emptyTitle={t('hrm.training_redesign_page.no_record', '暂无学员记录')}
            emptyDescription={t(
              'hrm.training_redesign_page.no_record_desc',
              'Enroll from the course list to generate records'
            )}
          />
        )}

        {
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
        }
      </div>

      {/* 课程详情抽屉 */}
      <Drawer
        open={detailOpen}
        onClose={() => {
          setDetailOpen(false);
          setDetailCourse(null);
        }}
        title={t('hrm.training_redesign_page.course_detail', '课程详情')}
        size='lg'
      >
        {detailCourse && (
          <div style={{ display: 'flex', flexDirection: 'column', gap: 'var(--space-4)' }}>
            <Card>
              <div
                style={{
                  display: 'flex',
                  justifyContent: 'space-between',
                  alignItems: 'flex-start',
                }}
              >
                <div>
                  <div style={{ fontWeight: 600, fontSize: designTokens.typography.fontSize.base }}>
                    {detailCourse.name}
                  </div>
                  <div
                    style={{
                      color: 'var(--text-secondary)',
                      fontSize: designTokens.typography.fontSize.scale['0.8125rem'],
                    }}
                  >
                    {detailCourse.code || '-'}
                  </div>
                </div>
                <Badge variant={detailCourse.status === 'active' ? 'success' : 'default'}>
                  {detailCourse.status === 'active'
                    ? t('hrm.training_redesign_page.status_active', '进行中')
                    : t('hrm.training_redesign_page.status_inactive', '已停用')}
                </Badge>
              </div>
            </Card>
            <Card title={t('hrm.training_redesign_page.basic_info', '基本信息')}>
              <div
                style={{ display: 'grid', gridTemplateColumns: '1fr 1fr', gap: 'var(--space-3)' }}
              >
                <div>
                  <div
                    style={{
                      fontSize: designTokens.typography.fontSize.xs,
                      color: 'var(--text-secondary)',
                    }}
                  >
                    {t('hrm.training_redesign_page.col_category', '类别')}
                  </div>
                  <div>{detailCourse.category || '-'}</div>
                </div>
                <div>
                  <div
                    style={{
                      fontSize: designTokens.typography.fontSize.xs,
                      color: 'var(--text-secondary)',
                    }}
                  >
                    {t('hrm.training_redesign_page.col_level', '级别')}
                  </div>
                  <div>{detailCourse.level || '-'}</div>
                </div>
                <div>
                  <div
                    style={{
                      fontSize: designTokens.typography.fontSize.xs,
                      color: 'var(--text-secondary)',
                    }}
                  >
                    {t('hrm.training_redesign_page.col_instructor', '讲师')}
                  </div>
                  <div>{detailCourse.instructor_name || '-'}</div>
                </div>
                <div>
                  <div
                    style={{
                      fontSize: designTokens.typography.fontSize.xs,
                      color: 'var(--text-secondary)',
                    }}
                  >
                    {t('hrm.training_redesign_page.col_location', '地点')}
                  </div>
                  <div>{detailCourse.location || '-'}</div>
                </div>
                <div>
                  <div
                    style={{
                      fontSize: designTokens.typography.fontSize.xs,
                      color: 'var(--text-secondary)',
                    }}
                  >
                    {t('hrm.training_redesign_page.col_hours', '时长(h)')}
                  </div>
                  <div>{detailCourse.duration_hours ?? '-'}</div>
                </div>
                <div>
                  <div
                    style={{
                      fontSize: designTokens.typography.fontSize.xs,
                      color: 'var(--text-secondary)',
                    }}
                  >
                    {t('hrm.training_redesign_page.col_capacity', '人数上限')}
                  </div>
                  <div>{detailCourse.max_participants ?? '-'}</div>
                </div>
              </div>
            </Card>
            {detailCourse.description && (
              <Card title={t('hrm.training_redesign_page.description', '描述')}>
                <p style={{ margin: 0 }}>{detailCourse.description}</p>
              </Card>
            )}
          </div>
        )}
      </Drawer>

      {/* 新建/编辑课程弹窗 */}
      <Modal
        open={courseModalOpen}
        onClose={() => setCourseModalOpen(false)}
        title={
          editingCourse
            ? t('hrm.training_redesign_page.edit_course', '编辑课程')
            : t('hrm.training_redesign_page.new_course', '新建课程')
        }
        size='lg'
        footer={
          <>
            <Button
              variant='ghost'
              onClick={() => setCourseModalOpen(false)}
            >
              {t('hrm.training_redesign_page.cancel', '取消')}
            </Button>
            <Button
              variant='primary'
              loading={saveCourseMutation.isPending}
              disabled={!courseForm.name.trim()}
              onClick={() => saveCourseMutation.mutate()}
            >
              {t('hrm.training_redesign_page.save', '保存')}
            </Button>
          </>
        }
      >
        <div style={{ display: 'flex', flexDirection: 'column', gap: 'var(--space-4)' }}>
          <div style={{ display: 'grid', gridTemplateColumns: '1fr 1fr', gap: 'var(--space-3)' }}>
            <div>
              <label
                style={{
                  display: 'block',
                  marginBottom: 'var(--space-1)',
                  fontSize: designTokens.typography.fontSize.scale['0.8125rem'],
                }}
              >
                {t('hrm.training_redesign_page.field_name', '课程名称')} *
              </label>
              <Input
                value={courseForm.name}
                onChange={(e) => setCourseForm({ ...courseForm, name: e.target.value })}
                placeholder={t('hrm.training_redesign_page.field_name_ph', '请输入课程名称')}
              />
            </div>
            <div>
              <label
                style={{
                  display: 'block',
                  marginBottom: 'var(--space-1)',
                  fontSize: designTokens.typography.fontSize.scale['0.8125rem'],
                }}
              >
                {t('hrm.training_redesign_page.field_plan', '所属计划')}
              </label>
              <Select
                value={courseForm.plan_id}
                onChange={(e) => setCourseForm({ ...courseForm, plan_id: e.target.value })}
                options={planOptions}
              />
            </div>
            <div>
              <label
                style={{
                  display: 'block',
                  marginBottom: 'var(--space-1)',
                  fontSize: designTokens.typography.fontSize.scale['0.8125rem'],
                }}
              >
                {t('hrm.training_redesign_page.col_category', '类别')}
              </label>
              <Select
                value={courseForm.category}
                onChange={(e) => setCourseForm({ ...courseForm, category: e.target.value })}
                options={categoryOptions}
              />
            </div>
            <div>
              <label
                style={{
                  display: 'block',
                  marginBottom: 'var(--space-1)',
                  fontSize: designTokens.typography.fontSize.scale['0.8125rem'],
                }}
              >
                {t('hrm.training_redesign_page.col_level', '级别')}
              </label>
              <Select
                value={courseForm.level}
                onChange={(e) => setCourseForm({ ...courseForm, level: e.target.value })}
                options={levelOptions}
              />
            </div>
            <div>
              <label
                style={{
                  display: 'block',
                  marginBottom: 'var(--space-1)',
                  fontSize: designTokens.typography.fontSize.scale['0.8125rem'],
                }}
              >
                {t('hrm.training_redesign_page.col_hours', '时长(h)')}
              </label>
              <Input
                type='number'
                min={0}
                value={courseForm.duration_hours}
                onChange={(e) => setCourseForm({ ...courseForm, duration_hours: e.target.value })}
              />
            </div>
            <div>
              <label
                style={{
                  display: 'block',
                  marginBottom: 'var(--space-1)',
                  fontSize: designTokens.typography.fontSize.scale['0.8125rem'],
                }}
              >
                {t('hrm.training_redesign_page.col_instructor', '讲师')}
              </label>
              <Input
                value={courseForm.instructor_name}
                onChange={(e) => setCourseForm({ ...courseForm, instructor_name: e.target.value })}
              />
            </div>
            <div>
              <label
                style={{
                  display: 'block',
                  marginBottom: 'var(--space-1)',
                  fontSize: designTokens.typography.fontSize.scale['0.8125rem'],
                }}
              >
                {t('hrm.training_redesign_page.col_location', '地点')}
              </label>
              <Input
                value={courseForm.location}
                onChange={(e) => setCourseForm({ ...courseForm, location: e.target.value })}
              />
            </div>
            <div>
              <label
                style={{
                  display: 'block',
                  marginBottom: 'var(--space-1)',
                  fontSize: designTokens.typography.fontSize.scale['0.8125rem'],
                }}
              >
                {t('hrm.training_redesign_page.col_capacity', '人数上限')}
              </label>
              <Input
                type='number'
                min={0}
                value={courseForm.max_participants}
                onChange={(e) => setCourseForm({ ...courseForm, max_participants: e.target.value })}
              />
            </div>
          </div>
          <div>
            <label
              style={{
                display: 'block',
                marginBottom: 'var(--space-1)',
                fontSize: designTokens.typography.fontSize.scale['0.8125rem'],
              }}
            >
              {t('hrm.training_redesign_page.description', '描述')}
            </label>
            <Input
              value={courseForm.description}
              onChange={(e) => setCourseForm({ ...courseForm, description: e.target.value })}
            />
          </div>
        </div>
      </Modal>

      {/* 报名弹窗 */}
      <Modal
        open={enrollModalOpen}
        onClose={() => setEnrollModalOpen(false)}
        title={t('hrm.training_redesign_page.enroll_title', '课程报名')}
        size='md'
        footer={
          <>
            <Button
              variant='ghost'
              onClick={() => setEnrollModalOpen(false)}
            >
              {t('hrm.training_redesign_page.cancel', '取消')}
            </Button>
            <Button
              variant='primary'
              loading={enrollMutation.isPending}
              disabled={!enrollCourseId || !enrollEmployeeId}
              onClick={() => enrollMutation.mutate()}
            >
              {t('hrm.training_redesign_page.confirm_enroll', '确认报名')}
            </Button>
          </>
        }
      >
        <div style={{ display: 'flex', flexDirection: 'column', gap: 'var(--space-4)' }}>
          <div>
            <label
              style={{
                display: 'block',
                marginBottom: 'var(--space-1)',
                fontSize: designTokens.typography.fontSize.scale['0.8125rem'],
              }}
            >
              {t('hrm.training_redesign_page.col_course', '课程')} *
            </label>
            <Select
              value={enrollCourseId}
              onChange={(e) => setEnrollCourseId(e.target.value)}
              options={[
                { value: '', label: t('hrm.training_redesign_page.select_course', '请选择课程') },
                ...courseOptions,
              ]}
            />
          </div>
          <div>
            <label
              style={{
                display: 'block',
                marginBottom: 'var(--space-1)',
                fontSize: designTokens.typography.fontSize.scale['0.8125rem'],
              }}
            >
              {t('hrm.training_redesign_page.col_employee', '员工')} *
            </label>
            <Select
              value={enrollEmployeeId}
              onChange={(e) => setEnrollEmployeeId(e.target.value)}
              options={[
                { value: '', label: t('hrm.training_redesign_page.select_employee', '请选择员工') },
                ...employeeOptions,
              ]}
            />
          </div>
        </div>
      </Modal>

      {/* 记录事后补录 / 编辑弹窗 */}
      <Modal
        open={recordEditOpen}
        onClose={() => setRecordEditOpen(false)}
        title={t('hrm.training_redesign_page.record_edit_title', '补录培训记录')}
        size='lg'
        footer={
          <>
            <Button
              variant='ghost'
              onClick={() => setRecordEditOpen(false)}
            >
              {t('hrm.training_redesign_page.cancel', '取消')}
            </Button>
            <Button
              variant='primary'
              loading={saveRecordMutation.isPending}
              onClick={() => saveRecordMutation.mutate()}
            >
              {t('hrm.training_redesign_page.save', '保存')}
            </Button>
          </>
        }
      >
        <div style={{ display: 'flex', flexDirection: 'column', gap: 'var(--space-4)' }}>
          <div style={{ display: 'grid', gridTemplateColumns: '1fr 1fr', gap: 'var(--space-3)' }}>
            <div>
              <label
                style={{
                  display: 'block',
                  marginBottom: 'var(--space-1)',
                  fontSize: designTokens.typography.fontSize.scale['0.8125rem'],
                }}
              >
                {t('hrm.training_redesign_page.col_attendance', '出勤')}
              </label>
              <Select
                value={recordForm.attendance_status}
                onChange={(e) =>
                  setRecordForm({ ...recordForm, attendance_status: e.target.value })
                }
                options={[
                  { value: 'registered', label: attendanceConfig.registered.label },
                  { value: 'attended', label: attendanceConfig.attended.label },
                ]}
              />
            </div>
            <div>
              <label
                style={{
                  display: 'block',
                  marginBottom: 'var(--space-1)',
                  fontSize: designTokens.typography.fontSize.scale['0.8125rem'],
                }}
              >
                {t('hrm.training_redesign_page.col_completion', '完成状态')}
              </label>
              <Select
                value={recordForm.completion_status}
                onChange={(e) =>
                  setRecordForm({ ...recordForm, completion_status: e.target.value })
                }
                options={[
                  { value: 'in_progress', label: completionConfig.in_progress.label },
                  { value: 'completed', label: completionConfig.completed.label },
                  { value: 'failed', label: completionConfig.failed.label },
                ]}
              />
            </div>
            <div>
              <label
                style={{
                  display: 'block',
                  marginBottom: 'var(--space-1)',
                  fontSize: designTokens.typography.fontSize.scale['0.8125rem'],
                }}
              >
                {t('hrm.training_redesign_page.col_score', '分数')}
              </label>
              <Input
                type='number'
                min={0}
                max={100}
                value={recordForm.score}
                onChange={(e) => setRecordForm({ ...recordForm, score: e.target.value })}
                placeholder={t('hrm.training_redesign_page.score_ph', '0-100')}
              />
            </div>
            <div>
              <label
                style={{
                  display: 'block',
                  marginBottom: 'var(--space-1)',
                  fontSize: designTokens.typography.fontSize.scale['0.8125rem'],
                }}
              >
                {t('hrm.training_redesign_page.col_certificate', '证书编号')}
              </label>
              <Input
                value={recordForm.certificate_no}
                onChange={(e) => setRecordForm({ ...recordForm, certificate_no: e.target.value })}
              />
            </div>
            <div>
              <label
                style={{
                  display: 'block',
                  marginBottom: 'var(--space-1)',
                  fontSize: designTokens.typography.fontSize.scale['0.8125rem'],
                }}
              >
                {t('hrm.training_redesign_page.col_completed_at', '完成日期')}
              </label>
              <Input
                type='date'
                value={recordForm.completed_at}
                onChange={(e) => setRecordForm({ ...recordForm, completed_at: e.target.value })}
              />
            </div>
          </div>
          <div>
            <label
              style={{
                display: 'block',
                marginBottom: 'var(--space-1)',
                fontSize: designTokens.typography.fontSize.scale['0.8125rem'],
              }}
            >
              {t('hrm.training_redesign_page.col_feedback', '培训反馈')}
            </label>
            <Input
              value={recordForm.feedback}
              onChange={(e) => setRecordForm({ ...recordForm, feedback: e.target.value })}
            />
          </div>
        </div>
      </Modal>

      {/* 删除课程确认 */}
      <Modal
        open={!!deleteCourseTarget}
        onClose={() => setDeleteCourseTarget(null)}
        title={t('hrm.training_redesign_page.delete_course_title', '删除课程')}
        size='sm'
        footer={
          <>
            <Button
              variant='ghost'
              onClick={() => setDeleteCourseTarget(null)}
            >
              {t('hrm.training_redesign_page.cancel', '取消')}
            </Button>
            <Button
              variant='danger'
              loading={deleteCourseMutation.isPending}
              onClick={() =>
                deleteCourseTarget && deleteCourseMutation.mutate(deleteCourseTarget.id)
              }
            >
              {t('hrm.training_redesign_page.delete', '删除')}
            </Button>
          </>
        }
      >
        <p style={{ margin: 0 }}>
          {t('hrm.training_redesign_page.delete_course_confirm', {
            name: deleteCourseTarget?.name,
            defaultValue: `Delete course "${deleteCourseTarget?.name ?? ''}"?`,
          })}
        </p>
      </Modal>

      {/* 删除记录确认 */}
      <Modal
        open={!!deleteRecordTarget}
        onClose={() => setDeleteRecordTarget(null)}
        title={t('hrm.training_redesign_page.delete_record_title', '删除学员记录')}
        size='sm'
        footer={
          <>
            <Button
              variant='ghost'
              onClick={() => setDeleteRecordTarget(null)}
            >
              {t('hrm.training_redesign_page.cancel', '取消')}
            </Button>
            <Button
              variant='danger'
              loading={deleteRecordMutation.isPending}
              onClick={() =>
                deleteRecordTarget && deleteRecordMutation.mutate(deleteRecordTarget.id)
              }
            >
              {t('hrm.training_redesign_page.delete', '删除')}
            </Button>
          </>
        }
      >
        <p style={{ margin: 0 }}>
          {t('hrm.training_redesign_page.delete_record_confirm', '确认删除该学员报名记录？')}
        </p>
      </Modal>

      <ToastContainer
        toasts={toasts}
        onDismiss={(id) => setToasts((prev) => prev.filter((x) => x.id !== id))}
      />
    </>
  );
};

export default HrmTrainingRedesignPage;
