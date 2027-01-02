import React, { useMemo } from 'react';
import { useQuery } from '@tanstack/react-query';
import { Box, Typography, Paper, Button, Checkbox, Avatar, Badge, IconButton } from '@mui/material';
import { Grid } from '@/components';
import { useNavigate } from 'react-router-dom';
import { MessageSquare, Phone } from 'lucide-react';
import { useAuth } from '@/hooks';
import { getUserDisplayName } from '@topems/shared-types';
import { DASHBOARD_PATHS } from '@/routes/dashboard';
import { HRM_PATHS } from '@/module-configs/hrm/config';
import { designTokens, LINE_HEIGHT } from '@topems/tokens';
import i18n from '@/i18n';
import { taskApi } from '@/api/workflow/task';
import type { Task } from '@/api/workflow/types';
import { employeeApi } from '@/api/hrm/employee';
import type { Employee } from '@/api/hrm/types';
import { getUnreadCount } from '@/api/notification';
import { oaApi } from '@/api/mobile/oa';

// ── Real data types ─────────────────────────────────────────

type Priority = 'urgent' | 'warning' | 'normal';

interface TodoItem {
  id: string;
  title: string;
  time: string;
  priority: Priority;
}

interface TaskBoardResponse {
  items?: Task[];
  list?: Task[];
  total?: number;
}

interface TaskBoardApiResponse {
  data?: TaskBoardResponse;
}

interface ActivityItem {
  name: string;
  initial: string;
  action: string;
  time: string;
  gradient: 'primary' | 'success' | 'warning' | 'info' | 'secondary';
}

interface ContactItem {
  name: string;
  initial: string;
  role: string;
  color: 'primary' | 'success' | 'info' | 'warning';
}

/** 兼容裸数组、{ list }、{ items } 三种分页响应。 */
const extractRows = <T,>(response: unknown): T[] => {
  const res = response as { data?: { list?: T[]; items?: T[] } | T[] } | T[] | null | undefined;
  if (Array.isArray(res)) return res;
  const data = res?.data;
  if (Array.isArray(data)) return data;
  return data?.list || data?.items || [];
};

const formatTime = (value?: string): string => {
  if (!value) return '';
  const date = new Date(value);
  if (Number.isNaN(date.getTime())) return value;
  return date.toLocaleTimeString('zh-CN', { hour: '2-digit', minute: '2-digit' });
};

// ── Helper: get greeting based on time of day ──────────────

const getGreeting = (): string => {
  const hour = new Date().getHours();
  if (hour < 12) return i18n.t('shared.hybrid_dashboard.k32');
  if (hour < 18) return i18n.t('shared.hybrid_dashboard.k33');
  return i18n.t('shared.hybrid_dashboard.k34');
};

// ── Helper: priority color mapping ─────────────────────────

const priorityColor = (priority: 'urgent' | 'warning' | 'normal') => {
  if (priority === 'urgent') return 'error.main';
  if (priority === 'warning') return 'warning.main';
  return 'transparent';
};

// ── Helper: gradient color mapping for avatars ────────────

const gradientMap: Record<string, string> = {
  primary: `linear-gradient(135deg, ${designTokens.colors.primary.main}, ${designTokens.colors.primary.dark})`,
  secondary: `linear-gradient(135deg, ${designTokens.colors.secondary.main}, ${designTokens.colors.primary.dark})`,
  success: `linear-gradient(135deg, ${designTokens.colors.success.main}, ${designTokens.colors.success.dark})`,
  warning: `linear-gradient(135deg, ${designTokens.colors.warning.main}, ${designTokens.colors.warning.dark})`,
  info: `linear-gradient(135deg, ${designTokens.colors.cyan['500']}, ${designTokens.colors.cyan['600']})`,
};

// ── Components ──────────────────────────────────────────────

interface PersonalInfoCardProps {
  todoCount?: number;
  messageCount?: number;
  scheduleCount?: number;
}

/** Personal Info Card */
const PersonalInfoCard: React.FC<PersonalInfoCardProps> = ({
  todoCount = 0,
  messageCount = 0,
  scheduleCount = 0,
}) => {
  const { user } = useAuth();
  const name = getUserDisplayName(user) || i18n.t('shared.hybrid_dashboard.k35');
  const greeting = getGreeting();

  const stats = [
    {
      key: 'todo',
      count: todoCount,
      labelKey: 'components.hybrid_dashboard.todo_count',
    },
    {
      key: 'message',
      count: messageCount,
      labelKey: 'components.hybrid_dashboard.message_count',
    },
    {
      key: 'schedule',
      count: scheduleCount,
      labelKey: 'components.hybrid_dashboard.schedule_count',
    },
  ];

  return (
    <Box
      sx={{
        bgcolor: 'var(--surface-2)',
        borderRadius: 'var(--radius-lg, 12px)',
        p: 2.5,
        display: 'flex',
        alignItems: 'center',
        justifyContent: 'space-between',
        flexWrap: 'wrap',
        gap: 2,
      }}
    >
      {/* Left: avatar + info */}
      <Box sx={{ display: 'flex', alignItems: 'center', gap: 2 }}>
        <Avatar
          sx={{
            width: 48,
            height: 48,
            background: `linear-gradient(135deg, ${designTokens.colors.primary.main}, ${designTokens.colors.secondary.main})`,
            color: 'common.white',
            fontWeight: 600,
            fontSize: designTokens.typography.fontSize.scale['1.1rem'],
            flexShrink: 0,
          }}
        >
          {name.charAt(0)}
        </Avatar>
        <Box>
          <Typography
            variant='h6'
            sx={{ fontWeight: 600, lineHeight: LINE_HEIGHT.heading }}
          >
            {greeting}，{name}
          </Typography>
          <Typography
            variant='body2'
            color='text.secondary'
          >
            {i18n.t('components.hybrid_dashboard.k0')}
          </Typography>
        </Box>
      </Box>

      {/* Right: mini stats */}
      <Box sx={{ display: 'flex', gap: 1 }}>
        {stats.map((stat) => (
          <Box
            key={stat.key}
            sx={{
              px: 2,
              py: 1,
              bgcolor: 'var(--surface-2)',
              borderRadius: 'var(--radius-sm, 4px)',
              display: 'flex',
              alignItems: 'center',
            }}
          >
            <Typography
              variant='caption'
              color='text.secondary'
            >
              {i18n.t(stat.labelKey, { count: stat.count })}
            </Typography>
          </Box>
        ))}
      </Box>
    </Box>
  );
};

/** Compact Hero Banner */
const CompactHero: React.FC = () => {
  const navigate = useNavigate();

  return (
    <Box
      className='dashboard-hero'
      sx={{
        position: 'relative',
        background: `linear-gradient(135deg, ${designTokens.colors.primary.main} 0%, ${designTokens.colors.primary.dark} 50%, ${designTokens.colors.secondary.main} 100%)`,
        borderRadius: 'var(--radius-lg, 12px)',
        p: 2.5,
        color: 'common.white',
        overflow: 'hidden',
      }}
    >
      {/* Decorative circle */}
      <Box
        sx={{
          position: 'absolute',
          top: -20,
          right: -20,
          width: 100,
          height: 100,
          borderRadius: '50%',
          bgcolor: 'background.paper',
          opacity: 0.08,
        }}
      />

      {/* Content */}
      <Box sx={{ position: 'relative', zIndex: (theme) => theme.zIndex.raised }}>
        <Typography
          variant='subtitle1'
          sx={{ fontWeight: 700, mb: 0.5 }}
        >
          {i18n.t('components.hybrid_dashboard.topems_1')}
        </Typography>
        <Typography
          variant='body2'
          sx={{ opacity: 0.85, mb: 2 }}
        >
          {i18n.t('components.hybrid_dashboard.k2')}
        </Typography>
        <Button
          size='small'
          sx={{
            bgcolor: 'background.paper',
            color: 'primary.main',
            fontWeight: 600,
            textTransform: 'none',
            px: 2,
            '&:hover': { bgcolor: 'var(--surface-2)' },
          }}
          onClick={() => navigate(DASHBOARD_PATHS.dashboard)}
        >
          {i18n.t('components.hybrid_dashboard.k3')}
        </Button>
      </Box>
    </Box>
  );
};

/** Todo List Column */
const TodoList: React.FC<{ items: TodoItem[]; isLoading: boolean }> = ({ items, isLoading }) => {
  const navigate = useNavigate();

  return (
    <Paper sx={{ borderRadius: 'var(--radius-lg, 12px)', p: 2 }}>
      <Box sx={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', mb: 1 }}>
        <Typography
          variant='subtitle2'
          sx={{ fontWeight: 600 }}
        >
          {i18n.t('components.hybrid_dashboard.k4')}
        </Typography>
        <Box sx={{ display: 'flex', alignItems: 'center', gap: 1 }}>
          <Badge
            badgeContent={items.length}
            color='primary'
            sx={{
              '& .MuiBadge-badge': {
                fontSize: 'var(--type-xs)',
                height: 18,
                minWidth: 18,
              },
            }}
          >
            <span />
          </Badge>
          <Typography
            sx={{
              fontSize: designTokens.typography.fontSize.scale['0.8125rem'],
              color: 'primary.main',
              cursor: 'pointer',
            }}
            onClick={() => navigate(DASHBOARD_PATHS.dashboard)}
          >
            {i18n.t('components.hybrid_dashboard.k5')}
          </Typography>
        </Box>
      </Box>
      {isLoading ? (
        <Typography
          variant='body2'
          color='text.secondary'
        >
          {i18n.t('common.loading')}
        </Typography>
      ) : items.length === 0 ? (
        <Typography
          variant='body2'
          color='text.secondary'
        >
          {i18n.t('shared.hybrid_dashboard.no_items')}
        </Typography>
      ) : (
        items.map((item, index) => (
          <Box
            key={item.id}
            sx={{
              display: 'flex',
              alignItems: 'center',
              gap: 1.5,
              py: 1.25,
              borderBottom: index < items.length - 1 ? '1px solid' : 'none',
              borderColor: 'divider',
            }}
          >
            <Checkbox size='small' />
            <Box sx={{ flex: 1 }}>
              <Typography variant='body2'>{item.title}</Typography>
              <Typography
                variant='caption'
                color='text.secondary'
                sx={{ ml: 1 }}
              >
                {item.time}
              </Typography>
            </Box>
            <Box
              sx={{
                width: 6,
                height: 6,
                borderRadius: '50%',
                bgcolor: priorityColor(item.priority),
                ml: 'auto',
                flexShrink: 0,
              }}
            />
          </Box>
        ))
      )}
    </Paper>
  );
};

/** Recent Activities Column */
const RecentActivities: React.FC<{ items: ActivityItem[]; isLoading: boolean }> = ({
  items,
  isLoading,
}) => {
  const navigate = useNavigate();

  return (
    <Paper
      className='recent-activities'
      sx={{ borderRadius: 'var(--radius-lg, 12px)', p: 2 }}
    >
      <Box sx={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', mb: 1 }}>
        <Typography
          variant='subtitle2'
          sx={{ fontWeight: 600 }}
        >
          {i18n.t('components.hybrid_dashboard.k6')}
        </Typography>
        <Typography
          sx={{
            fontSize: designTokens.typography.fontSize.scale['0.8125rem'],
            color: 'primary.main',
            cursor: 'pointer',
          }}
          onClick={() => navigate(DASHBOARD_PATHS.dashboard)}
        >
          {i18n.t('components.hybrid_dashboard.k7')}
        </Typography>
      </Box>
      {isLoading ? (
        <Typography
          variant='body2'
          color='text.secondary'
        >
          {i18n.t('common.loading')}
        </Typography>
      ) : items.length === 0 ? (
        <Typography
          variant='body2'
          color='text.secondary'
        >
          {i18n.t('shared.hybrid_dashboard.no_items')}
        </Typography>
      ) : (
        items.map((item, index) => (
          <Box
            key={index}
            sx={{
              display: 'flex',
              alignItems: 'center',
              gap: 1.5,
              py: 1.25,
              borderBottom: index < items.length - 1 ? '1px solid' : 'none',
              borderColor: 'divider',
            }}
          >
            <Avatar
              sx={{
                width: 32,
                height: 32,
                background: gradientMap[item.gradient] || gradientMap.primary,
                color: 'common.white',
                fontWeight: 600,
                fontSize: designTokens.typography.fontSize.scale['0.8rem'],
                flexShrink: 0,
              }}
            >
              {item.initial}
            </Avatar>
            <Box sx={{ flex: 1 }}>
              <Typography variant='body2'>
                <Box
                  component='span'
                  sx={{ fontWeight: 600 }}
                >
                  {item.name}
                </Box>{' '}
                {item.action}
              </Typography>
              <Typography
                variant='caption'
                color='text.secondary'
              >
                {item.time}
              </Typography>
            </Box>
          </Box>
        ))
      )}
    </Paper>
  );
};

/** Frequent Contacts Column */
const FrequentContacts: React.FC<{ items: ContactItem[]; isLoading: boolean }> = ({
  items,
  isLoading,
}) => {
  const navigate = useNavigate();

  return (
    <Paper sx={{ borderRadius: 'var(--radius-lg, 12px)', p: 2 }}>
      <Box sx={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', mb: 1 }}>
        <Typography
          variant='subtitle2'
          sx={{ fontWeight: 600 }}
        >
          {i18n.t('components.hybrid_dashboard.k8')}
        </Typography>
        <Typography
          sx={{
            fontSize: designTokens.typography.fontSize.scale['0.8125rem'],
            color: 'primary.main',
            cursor: 'pointer',
          }}
          // ERP 通讯录前端未建设（/addressbook 无路由，点了是死链），
          // 这里跳员工花名册，数据本身也来自 HRM 员工库
          onClick={() => navigate(HRM_PATHS.employees)}
        >
          {i18n.t('components.hybrid_dashboard.k9')}
        </Typography>
      </Box>
      {isLoading ? (
        <Typography
          variant='body2'
          color='text.secondary'
        >
          {i18n.t('common.loading')}
        </Typography>
      ) : items.length === 0 ? (
        <Typography
          variant='body2'
          color='text.secondary'
        >
          {i18n.t('shared.hybrid_dashboard.no_items')}
        </Typography>
      ) : (
        items.map((item, index) => (
          <Box
            key={index}
            sx={{
              display: 'flex',
              alignItems: 'center',
              gap: 1.5,
              py: 1.25,
              borderBottom: index < items.length - 1 ? '1px solid' : 'none',
              borderColor: 'divider',
            }}
          >
            <Avatar
              sx={{
                width: 36,
                height: 36,
                bgcolor: `${item.color}.15`,
                color: `${item.color}.main`,
                fontWeight: 600,
                fontSize: designTokens.typography.fontSize.scale['0.9rem'],
                flexShrink: 0,
              }}
            >
              {item.initial}
            </Avatar>
            <Box sx={{ flex: 1 }}>
              <Typography
                variant='body2'
                sx={{ fontWeight: 500 }}
              >
                {item.name}
              </Typography>
              <Typography
                variant='caption'
                color='text.secondary'
              >
                {item.role}
              </Typography>
            </Box>
            <Box sx={{ display: 'flex', gap: 0.5 }}>
              <IconButton
                size='small'
                sx={{ color: 'text.secondary' }}
                aria-label={i18n.t('shared.hybrid_dashboard.k36')}
              >
                <MessageSquare size={16} />
              </IconButton>
              <IconButton
                size='small'
                sx={{ color: 'text.secondary' }}
                aria-label={i18n.t('shared.hybrid_dashboard.k37')}
              >
                <Phone size={16} />
              </IconButton>
            </Box>
          </Box>
        ))
      )}
    </Paper>
  );
};

// ── Main Dashboard ───────────────────────────────────────────

const safeCount = (value: unknown): number => {
  const count = Number(value);
  return Number.isFinite(count) && count >= 0 ? Math.floor(count) : 0;
};

export const HybridDashboard: React.FC = () => {
  const todosQuery = useQuery<TaskBoardApiResponse | null>({
    queryKey: ['dashboard', 'hybrid', 'pending-tasks'],
    queryFn: async () =>
      (await taskApi.myPending({ page: 1, page_size: 10 })) as TaskBoardApiResponse,
    staleTime: 60 * 1000,
    retry: 1,
  });

  const completedQuery = useQuery<Task[]>({
    queryKey: ['dashboard', 'hybrid', 'completed-tasks'],
    queryFn: async () => extractRows<Task>(await taskApi.myCompleted({ page: 1, page_size: 5 })),
    staleTime: 60 * 1000,
    retry: 1,
  });

  const employeesQuery = useQuery<Employee[]>({
    queryKey: ['dashboard', 'hybrid', 'employees'],
    queryFn: async () => extractRows<Employee>(await employeeApi.list({ page: 1, page_size: 8 })),
    staleTime: 5 * 60 * 1000,
    retry: 1,
  });

  const messagesQuery = useQuery<number>({
    queryKey: ['dashboard', 'hybrid', 'unread-messages'],
    queryFn: async () => (await getUnreadCount()).data ?? 0,
    staleTime: 60 * 1000,
    retry: 1,
  });

  const oaStatsQuery = useQuery({
    queryKey: ['dashboard', 'hybrid', 'oa-stats'],
    queryFn: async () => (await oaApi.getOaStats()).data,
    staleTime: 5 * 60 * 1000,
    retry: 1,
  });

  const pendingTasks = useMemo(() => extractRows<Task>(todosQuery.data), [todosQuery.data]);
  const todoCount = safeCount(todosQuery.data?.data?.total ?? pendingTasks.length);
  const messageCount = safeCount(messagesQuery.data ?? 0);
  const scheduleCount = safeCount(oaStatsQuery.data?.calendar_events_today ?? 0);

  const todoItems = useMemo<TodoItem[]>(
    () =>
      pendingTasks.map((task) => ({
        id: task.id,
        title:
          task.name ||
          task.instance_name ||
          task.process_definition_name ||
          task.description ||
          '-',
        time: formatTime(task.due_time || task.create_time || task.created_at),
        priority: task.priority === 1 ? 'urgent' : task.priority === 2 ? 'warning' : 'normal',
      })),
    [pendingTasks]
  );

  const activityItems = useMemo<ActivityItem[]>(() => {
    const gradients: ActivityItem['gradient'][] = [
      'primary',
      'success',
      'warning',
      'info',
      'secondary',
    ];
    return (completedQuery.data || []).map((task, index) => {
      const title =
        task.name || task.instance_name || task.process_definition_name || task.description || '-';
      const name = task.assignee_name || task.start_user_name || task.initiator_name || '-';
      return {
        name,
        initial: name.charAt(0),
        action: i18n.t('shared.hybrid_dashboard.activity_completed', { title }),
        time: formatTime(task.end_time || task.updated_at || task.created_at),
        gradient: gradients[index % gradients.length],
      };
    });
  }, [completedQuery.data]);

  const contactItems = useMemo<ContactItem[]>(() => {
    const colors: ContactItem['color'][] = ['primary', 'success', 'info', 'warning'];
    return (employeesQuery.data || []).slice(0, 4).map((employee, index) => ({
      name: employee.name,
      initial: employee.name.charAt(0),
      role: employee.position || employee.department_name || employee.employee_no || '-',
      color: colors[index % colors.length],
    }));
  }, [employeesQuery.data]);

  return (
    <Box sx={{ display: 'flex', flexDirection: 'column', minHeight: '100%' }}>
      {/* 1. Personal Info Card + Compact Hero (combined row) */}
      <Grid
        container
        spacing={2}
      >
        <Grid size={{ xs: 12, md: 6 }}>
          <PersonalInfoCard
            todoCount={todoCount}
            messageCount={messageCount}
            scheduleCount={scheduleCount}
          />
        </Grid>
        <Grid size={{ xs: 12, md: 6 }}>
          <CompactHero />
        </Grid>
      </Grid>

      {/* 3. Todo + Activities + Contacts (3-column layout) */}
      <Box sx={{ mt: 3 }}>
        <Grid
          container
          spacing={2}
        >
          <Grid size={{ xs: 12, md: 4 }}>
            <TodoList
              items={todoItems}
              isLoading={todosQuery.isLoading}
            />
          </Grid>
          <Grid size={{ xs: 12, md: 4 }}>
            <RecentActivities
              items={activityItems}
              isLoading={completedQuery.isLoading}
            />
          </Grid>
          <Grid size={{ xs: 12, md: 4 }}>
            <FrequentContacts
              items={contactItems}
              isLoading={employeesQuery.isLoading}
            />
          </Grid>
        </Grid>
      </Box>
    </Box>
  );
};
