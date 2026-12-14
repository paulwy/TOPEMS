import React from 'react';
import { describe, it, expect, vi } from 'vitest';
import { render } from '@testing-library/react';

import ProjectTimelinePage from '@/components/pm/ProjectTimelinePage';

vi.mock('@/components/templates/TimelinePageTemplate', () => ({
  TimelinePageTemplate: ({ children }: any) => <div>{children}</div>,
}));

vi.mock('@/components/common', () => ({
  PageContainer: ({ children }: any) => <div>{children}</div>,
}));

vi.mock('@/api/pm/project', () => ({
  milestoneApi: { list: vi.fn() },
}));

// 组件用到 useQuery / useMutation / useQueryClient 三个 hook，
// 桩必须三个都给，否则 vitest 报 "No xxx export is defined on the mock"
vi.mock('@tanstack/react-query', () => ({
  useQuery: vi.fn(() => ({ data: [], isLoading: false })),
  useQueryClient: () => ({ invalidateQueries: vi.fn(), setQueryData: vi.fn() }),
  useMutation: () => ({
    mutate: vi.fn(),
    mutateAsync: vi.fn(),
    isPending: false,
    isLoading: false,
  }),
}));

vi.mock('lucide-react', () => ({
  Plus: () => <div>icon</div>,
  Rocket: () => <div>icon</div>,
}));

vi.mock('@/i18n', () => ({
  default: { t: (key: string) => key },
}));

vi.mock('./ProjectTimelinePage.module.css', () => ({}));

describe('ProjectTimelinePage', () => {
  it('渲染页面不报错', () => {
    render(<ProjectTimelinePage />);
    expect(document.body).toBeTruthy();
  });
});
