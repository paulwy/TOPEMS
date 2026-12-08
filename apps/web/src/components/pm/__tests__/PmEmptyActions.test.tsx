import React from 'react';
import { describe, it, expect, vi, beforeEach } from 'vitest';
import { render, screen, fireEvent, waitFor } from '@testing-library/react';

import { ProjectMasterDetailPage } from '../ProjectMasterDetailPage';
import ProjectTaskKanbanPage from '../ProjectTaskKanbanPage';
import { ProjectTimelinePage } from '../ProjectTimelinePage';

const h = vi.hoisted(() => ({
  navigate: vi.fn(),
  created: [] as any[],
  taskCreate: vi.fn().mockResolvedValue({ success: true, data: { id: 't-new' } }),
  milestoneCreate: vi.fn().mockResolvedValue({ success: true, data: { id: 'm-new' } }),
  projects: [{ id: 'p-1', name: '阿尔法项目' }],
}));

vi.mock('react-router-dom', () => ({
  useNavigate: () => h.navigate,
  Link: (props: any) => React.createElement('a', props),
}));

vi.mock('@/api/pm', () => ({
  pmApi: {
    projects: {
      list: vi.fn().mockResolvedValue({ success: true, data: { data: { projects: h.projects } } }),
    },
  },
  taskApi: { create: h.taskCreate },
}));

vi.mock('@/api/pm/project', () => ({
  projectApi: {
    list: vi.fn().mockResolvedValue({ success: true, data: { data: { projects: h.projects } } }),
  },
  milestoneApi: {
    getTimeline: vi.fn().mockResolvedValue({ success: true, data: { data: [] } }),
    create: h.milestoneCreate,
  },
}));

vi.mock('@tanstack/react-query', () => ({
  useQuery: ({ queryFn }: any) => {
    const [data, setData] = React.useState<any>(undefined);
    React.useEffect(() => {
      Promise.resolve(queryFn())
        .then(setData)
        .catch(() => setData(undefined));
    }, []);
    return { data, isLoading: false };
  },
  useMutation: (opts: any) => ({
    isPending: false,
    mutate: () => {
      Promise.resolve(opts.mutationFn())
        .then((res: any) => opts.onSuccess?.(res))
        .catch((e: any) => opts.onError?.(e));
    },
  }),
  useQueryClient: () => ({ invalidateQueries: vi.fn() }),
}));

vi.mock('@/store', () => ({
  useNotificationStore: (selector?: any) => {
    const state = { addNotification: (n: any) => h.created.push(n) };
    return selector ? selector(state) : state;
  },
}));

vi.mock('@/i18n', () => {
  const map = require('../../../i18n/locales/zh/pm.json');
  return { default: { t: (k: string) => map[k] ?? k, language: 'zh' } };
});

vi.mock('react-i18next', () => ({
  useTranslation: () => ({ t: (k: string) => require('../../../i18n/locales/zh/pm.json')[k] ?? k }),
  initReactI18next: { type: '3rdParty', init: () => {} },
}));

vi.mock('@/components/templates/KanbanPageTemplate', () => ({
  KanbanPageTemplate: ({ actions }: any) =>
    React.createElement(
      'div',
      null,
      (actions ?? []).map((a: any, i: number) =>
        React.createElement('button', { key: i, onClick: a.onClick }, a.label)
      )
    ),
}));

vi.mock('../../templates/TimelinePageTemplate', () => ({
  TimelinePageTemplate: ({ actions }: any) =>
    React.createElement(
      'div',
      null,
      (actions ?? []).map((a: any, i: number) =>
        React.createElement('button', { key: i, onClick: a.onClick }, a.label)
      )
    ),
}));

vi.mock('../../templates/MasterDetailPageTemplate', () => ({
  MasterDetailPageTemplate: ({ onAdd, addButtonText }: any) =>
    React.createElement('button', { onClick: onAdd }, addButtonText),
}));

beforeEach(() => {
  h.navigate.mockClear();
  h.taskCreate.mockClear();
  h.milestoneCreate.mockClear();
  h.created.length = 0;
});

describe('PM 空实现动作收口', () => {
  it('master-detail add button navigates to project create', async () => {
    render(<ProjectMasterDetailPage />);

    const add = await screen.findByRole('button');
    fireEvent.click(add);

    expect(h.navigate).toHaveBeenCalledWith('/pm/projects/create');
  });

  it('kanban new-task dialog posts a real task to /tasks', async () => {
    render(<ProjectTaskKanbanPage />);

    // 打开弹窗
    const openBtn = await screen.findByRole('button');
    fireEvent.click(openBtn);

    await waitFor(() => expect(screen.getByLabelText(/任务标题/)).toBeInTheDocument());

    const titleInput = screen.getByLabelText(/任务标题/);
    fireEvent.change(titleInput, { target: { value: '联调新任务' } });

    // 项目下拉：MUI select 在测试环境下用按钮 + 选项
    fireEvent.mouseDown(screen.getByLabelText(/所属项目/));
    const option = await screen.findByText('阿尔法项目');
    fireEvent.click(option);

    fireEvent.click(screen.getByRole('button', { name: '创建' }));

    await waitFor(() =>
      expect(h.taskCreate).toHaveBeenCalledWith(
        expect.objectContaining({ project_id: 'p-1', title: '联调新任务' })
      )
    );
    expect(h.created.at(-1)?.type).toBe('success');
  });

  it('timeline new-milestone dialog posts to the project milestone endpoint', async () => {
    render(<ProjectTimelinePage />);

    fireEvent.click(await screen.findByRole('button'));

    await waitFor(() => expect(screen.getByLabelText(/里程碑名称/)).toBeInTheDocument());

    fireEvent.change(screen.getByLabelText(/里程碑名称/), { target: { value: '上线评审' } });
    fireEvent.change(screen.getByLabelText(/日期/), { target: { value: '2026-12-31' } });

    fireEvent.mouseDown(screen.getByLabelText(/所属项目/));
    const option = await screen.findByText('阿尔法项目');
    fireEvent.click(option);

    fireEvent.click(screen.getByRole('button', { name: '创建' }));

    await waitFor(() =>
      expect(h.milestoneCreate).toHaveBeenCalledWith(
        'p-1',
        expect.objectContaining({ name: '上线评审' })
      )
    );
  });
});
