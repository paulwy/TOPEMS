import React from 'react';
import { describe, it, expect, vi } from 'vitest';
import { render } from '@testing-library/react';

import QmsInspectionDetailPage from '@/components/qms/QmsInspectionDetailPage';

vi.mock('@/components/templates', () => ({
  DetailPageTemplate: (props: any) => (
    <div data-testid='detail-page'>
      <span data-testid='tabs'>{props.tabs?.length ?? 0}</span>
    </div>
  ),
}));

vi.mock('@/api/qms/inspection', () => {
  const makeApi = (): any =>
    new Proxy(function () {}, {
      get: (_t, key) => (key === 'then' ? undefined : makeApi()),
      apply: () => Promise.resolve({ success: true, data: null }),
    });
  return { inspectionApi: makeApi() };
});

vi.mock('react-router-dom', () => ({
  useParams: () => ({ id: 'test-id' }),
  useNavigate: () => vi.fn(),
}));

// FSM 动作要用当前登录用户当 operator（后端 ApprovalRequest 的 operator 必填）
vi.mock('@/hooks/useAuth', () => ({
  useAuth: () => ({ user: { username: 'tester' }, logout: vi.fn() }),
}));

vi.mock('@/store', () => ({ useNotificationStore: () => ({ addNotification: vi.fn() }) }));
vi.mock('@/i18n', () => ({ default: { t: (k: string) => k, exists: () => true } }));
vi.mock('react-i18next', () => ({ useTranslation: () => ({ t: (k: string) => k }) }));

describe('QmsInspectionDetailPage', () => {
  it('空数据下可安全渲染', () => {
    expect(() => render(<QmsInspectionDetailPage />)).not.toThrow();
  });
});
