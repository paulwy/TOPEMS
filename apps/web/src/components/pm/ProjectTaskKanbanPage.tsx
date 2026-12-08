import React, { useMemo, useState } from 'react';
import styles from './ProjectTaskKanbanPage.module.css';
import { useQuery, useMutation, useQueryClient } from '@tanstack/react-query';
import {
  Button,
  Dialog,
  DialogActions,
  DialogContent,
  DialogTitle,
  MenuItem,
  TextField,
} from '@mui/material';
import { KanbanPageTemplate, type KanbanColumn } from '@/components/templates/KanbanPageTemplate';
import i18n from '@/i18n';
import { Plus } from 'lucide-react';
import { pmApi, taskApi } from '@/api/pm';
import { useNotificationStore } from '@/store';

const initialColumns: KanbanColumn[] = [
  {
    id: 'backlog',
    title: i18n.t('pm.project_task_kanban_page.k0'),
    status: 'backlog',
    color: 'text.muted',
    cards: [
      {
        id: 'card-1',
        title: i18n.t('pm.project_task_kanban_page.k1'),
        description: i18n.t('pm.project_task_kanban_page.k2'),
        priority: 'high',
        assignee: { id: '1', name: i18n.t('pm.project_task_kanban_page.k3') },
        dueDate: '2026-03-20',
        tags: [{ label: i18n.t('pm.project_task_kanban_page.k4'), color: 'primary.main' }],
        subtasks: { total: 5, completed: 3 },
        comments: 2,
      },
      {
        id: 'card-2',
        title: i18n.t('pm.project_task_kanban_page.k5'),
        description: i18n.t('pm.project_task_kanban_page.k6'),
        priority: 'medium',
        assignee: { id: '2', name: i18n.t('pm.project_task_kanban_page.k7') },
        dueDate: '2026-03-22',
        tags: [{ label: i18n.t('pm.project_task_kanban_page.k8'), color: 'secondary.main' }],
      },
    ],
  },
  {
    id: 'in-progress',
    title: i18n.t('pm.project_task_kanban_page.k9'),
    status: 'in-progress',
    color: 'primary.500',
    cards: [
      {
        id: 'card-3',
        title: i18n.t('pm.project_task_kanban_page.k10'),
        description: i18n.t('pm.project_task_kanban_page.k11'),
        priority: 'high',
        assignee: { id: '3', name: i18n.t('pm.project_task_kanban_page.k12') },
        dueDate: '2026-03-18',
        tags: [{ label: i18n.t('pm.project_task_kanban_page.k13'), color: 'success.700' }],
        subtasks: { total: 8, completed: 5 },
        comments: 5,
        attachments: 3,
      },
    ],
  },
  {
    id: 'review',
    title: i18n.t('pm.project_task_kanban_page.k14'),
    status: 'review',
    color: 'warning.500',
    cards: [
      {
        id: 'card-4',
        title: i18n.t('pages.project_task_kanban_page.api_0'),
        description: i18n.t('pm.project_task_kanban_page.restfulapi_15'),
        priority: 'medium',
        assignee: { id: '4', name: i18n.t('pm.project_task_kanban_page.k16') },
        dueDate: '2026-03-19',
        tags: [{ label: i18n.t('pm.project_task_kanban_page.k17'), color: 'primary.main' }],
      },
    ],
  },
  {
    id: 'completed',
    title: i18n.t('pm.project_task_kanban_page.k18'),
    status: 'completed',
    color: 'success.500',
    collapsible: true,
    cards: [
      {
        id: 'card-5',
        title: i18n.t('pm.project_task_kanban_page.k19'),
        description: i18n.t('pm.project_task_kanban_page.k20'),
        assignee: { id: '1', name: i18n.t('pm.project_task_kanban_page.k21') },
        dueDate: '2026-03-10',
      },
      {
        id: 'card-6',
        title: i18n.t('pm.project_task_kanban_page.k22'),
        description: i18n.t('pm.project_task_kanban_page.k23'),
        assignee: { id: '2', name: i18n.t('pm.project_task_kanban_page.k24') },
        dueDate: '2026-03-12',
      },
    ],
  },
];

const ProjectTaskKanbanPage: React.FC = () => {
  const { data: backendData, isLoading: isBackendLoading } = useQuery({
    queryKey: ['pm-task-kanban'],
    queryFn: async () => {
      try {
        return await pmApi.projects.getKanbanBoard();
      } catch {
        return null;
      }
    },
  });

  const [columns, setColumns] = useState<KanbanColumn[]>(initialColumns);
  const [searchTerm, setSearchTerm] = useState('');
  const [filters, setFilters] = useState<Record<string, unknown>>({});
  const [addOpen, setAddOpen] = useState(false);
  const [newTask, setNewTask] = useState({
    project_id: '',
    title: '',
    description: '',
    priority: 'medium',
    assignee: '',
  });
  const { addNotification } = useNotificationStore();
  const queryClient = useQueryClient();

  const { data: projectOptions = [] } = useQuery<Array<{ id: string; name: string }>>({
    queryKey: ['pm-task-projects'],
    queryFn: async () => {
      const res = await pmApi.projects.list({ page: 1, page_size: 100 });
      const rows =
        (res.data as { data?: { projects?: Array<{ id: string; name: string }> } }).data
          ?.projects ?? [];
      return rows.map((p) => ({ id: p.id, name: p.name }));
    },
  });

  const createTaskMutation = useMutation({
    mutationFn: async () => {
      if (!newTask.project_id || !newTask.title.trim()) {
        throw new Error(i18n.t('pm.project_task_kanban_page.create_missing'));
      }
      const res = await taskApi.create({
        project_id: newTask.project_id,
        title: newTask.title.trim(),
        description: newTask.description.trim() || undefined,
        priority: newTask.priority,
        assignee: newTask.assignee.trim() || undefined,
      });
      if (!res.success)
        throw new Error(res.message || i18n.t('pm.project_task_kanban_page.create_failed'));
      return res;
    },
    onSuccess: () => {
      queryClient.invalidateQueries({ queryKey: ['pm-task-kanban'] });
      addNotification({
        type: 'success',
        message: i18n.t('pm.project_task_kanban_page.create_success'),
      });
      setAddOpen(false);
      setNewTask({ project_id: '', title: '', description: '', priority: 'medium', assignee: '' });
    },
    onError: (error: unknown) => {
      addNotification({
        type: 'error',
        message:
          error instanceof Error
            ? error.message
            : i18n.t('pm.project_task_kanban_page.create_failed'),
      });
    },
  });

  const boardColumns = useMemo<KanbanColumn[]>(() => {
    const data = backendData as unknown as { columns?: KanbanColumn[] } | null;
    if (data && Array.isArray(data.columns)) {
      // 后端 pm_tasks.assignee 是 varchar，Kanban 组件需要 {id,name}，这里统一归一化
      return data.columns.map((column) => ({
        ...column,
        cards: (column.cards || []).map((card) => {
          const assignee = card.assignee as unknown;
          if (typeof assignee === 'string') {
            return { ...card, assignee: { id: assignee, name: assignee } };
          }
          return card;
        }),
      }));
    }
    return columns;
  }, [backendData, columns]);

  const allCards = useMemo(
    () => boardColumns.flatMap((col) => col.cards.map((card) => ({ ...card, columnId: col.id }))),
    [boardColumns]
  );

  const filterConfig = useMemo(() => {
    const priorities = Array.from(
      new Set(allCards.map((c) => c.priority).filter((p) => p !== undefined))
    ) as string[];
    const assignees = Array.from(
      new Map(
        allCards
          .filter((c) => c.assignee)
          .map((c) => [c.assignee!.id, { id: c.assignee!.id, name: c.assignee!.name }])
      ).values()
    );
    const tags = Array.from(new Set(allCards.flatMap((c) => c.tags?.map((t) => t.label) ?? [])));
    return { priorities, assignees, tags };
  }, [allCards]);

  const filteredColumns = useMemo<KanbanColumn[]>(() => {
    const term = searchTerm.toLowerCase();
    const priorityFilter = filters.priority as string | undefined;
    const assigneeFilter = filters.assignee as string | undefined;
    const tagFilter = filters.tag as string | undefined;

    return boardColumns.map((col) => ({
      ...col,
      cards: col.cards.filter((card) => {
        if (term) {
          const text = [card.title, card.description].filter(Boolean).join(' ').toLowerCase();
          if (!text.includes(term)) return false;
        }
        if (priorityFilter && card.priority !== priorityFilter) return false;
        if (assigneeFilter && card.assignee?.id !== assigneeFilter) return false;
        if (tagFilter && !card.tags?.some((t) => t.label === tagFilter)) return false;
        return true;
      }),
    }));
  }, [boardColumns, searchTerm, filters]);

  const handleCardMove = (
    cardId: string,
    sourceColumn: string,
    targetColumn: string,
    _targetIndex: number
  ) => {
    setColumns((prev) => {
      const sourceCol = prev.find((col) => col.id === sourceColumn);
      if (!sourceCol || !prev.some((col) => col.id === targetColumn)) return prev;
      const cardIndex = sourceCol.cards.findIndex((card) => card.id === cardId);
      if (cardIndex === -1) return prev;
      const card = sourceCol.cards[cardIndex];
      return prev.map((col) => {
        if (col.id === sourceColumn) {
          return { ...col, cards: col.cards.filter((c) => c.id !== cardId) };
        }
        if (col.id === targetColumn) {
          return { ...col, cards: [...col.cards, card] };
        }
        return col;
      });
    });
  };

  const handleCardDelete = (cardId: string) => {
    setColumns((prev) =>
      prev.map((col) => ({ ...col, cards: col.cards.filter((c) => c.id !== cardId) }))
    );
  };

  const handleCardEdit = (_cardId: string) => {
    // Placeholder for edit navigation or dialog
  };

  const handleCardArchive = (cardId: string) => {
    handleCardDelete(cardId);
  };

  return (
    <>
      <KanbanPageTemplate
        title={i18n.t('pm.project_task_kanban_page.k25')}
        subtitle={i18n.t('pm.project_task_kanban_page.k26')}
        breadcrumbs={[
          { label: i18n.t('common.home'), href: '/' },
          { label: i18n.t('pm.project_task_kanban_page.k25') },
        ]}
        columns={filteredColumns}
        loading={isBackendLoading}
        onCardMove={handleCardMove}
        onCardDelete={handleCardDelete}
        onCardEdit={handleCardEdit}
        onCardArchive={handleCardArchive}
        searchValue={searchTerm}
        onSearch={setSearchTerm}
        filterConfig={filterConfig}
        filters={filters}
        onFilterChange={setFilters}
        showStats
        showSearch
        showFilter
        showAddColumn
        actions={[
          {
            label: i18n.t('pm.project_task_kanban_page.k27'),
            icon: <Plus className={styles.il1} />,
            onClick: () => setAddOpen(true),
          },
        ]}
      />
      <Dialog
        open={addOpen}
        onClose={() => setAddOpen(false)}
        maxWidth='sm'
        fullWidth
      >
        <DialogTitle>{i18n.t('pm.project_task_kanban_page.create_title')}</DialogTitle>
        <DialogContent>
          <TextField
            select
            fullWidth
            margin='normal'
            required
            label={i18n.t('pm.project_task_kanban_page.field_project')}
            value={newTask.project_id}
            onChange={(e) => setNewTask((p) => ({ ...p, project_id: e.target.value }))}
          >
            {projectOptions.map((p) => (
              <MenuItem
                key={p.id}
                value={p.id}
              >
                {p.name}
              </MenuItem>
            ))}
          </TextField>
          <TextField
            fullWidth
            margin='normal'
            required
            label={i18n.t('pm.project_task_kanban_page.field_title')}
            value={newTask.title}
            onChange={(e) => setNewTask((p) => ({ ...p, title: e.target.value }))}
          />
          <TextField
            fullWidth
            margin='normal'
            multiline
            minRows={2}
            label={i18n.t('pm.project_task_kanban_page.field_description')}
            value={newTask.description}
            onChange={(e) => setNewTask((p) => ({ ...p, description: e.target.value }))}
          />
          <TextField
            select
            fullWidth
            margin='normal'
            label={i18n.t('pm.project_task_kanban_page.field_priority')}
            value={newTask.priority}
            onChange={(e) => setNewTask((p) => ({ ...p, priority: e.target.value }))}
          >
            {['high', 'medium', 'low'].map((v) => (
              <MenuItem
                key={v}
                value={v}
              >
                {v}
              </MenuItem>
            ))}
          </TextField>
          <TextField
            fullWidth
            margin='normal'
            label={i18n.t('pm.project_task_kanban_page.field_assignee')}
            value={newTask.assignee}
            onChange={(e) => setNewTask((p) => ({ ...p, assignee: e.target.value }))}
          />
        </DialogContent>
        <DialogActions>
          <Button onClick={() => setAddOpen(false)}>
            {i18n.t('pm.project_task_kanban_page.cancel')}
          </Button>
          <Button
            variant='contained'
            disabled={createTaskMutation.isPending}
            onClick={() => createTaskMutation.mutate()}
          >
            {i18n.t('pm.project_task_kanban_page.submit')}
          </Button>
        </DialogActions>
      </Dialog>
    </>
  );
};

export default ProjectTaskKanbanPage;
