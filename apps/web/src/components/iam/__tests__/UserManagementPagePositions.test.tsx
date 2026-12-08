import React from 'react';
import { describe, it, expect, vi, beforeEach } from 'vitest';
import { renderWithProviders, screen, fireEvent, waitFor } from '@/__tests__/test-utils';

import UserManagementPage from '../UserManagementPage';

vi.mock('react-i18next', () => {
  const merge = (...objs: Record<string, string>[]) => Object.assign({}, ...objs);
  const i18nMap = merge(
    require('../../../i18n/locales/zh/iam.json'),
    require('../../../i18n/locales/zh/common.json'),
    require('../../../i18n/locales/zh/components.json'),
    require('../../../i18n/locales/zh/pages.json'),
    require('../../../i18n/locales/zh/templates.json'),
    require('../../../i18n/locales/zh/schemas.json'),
    require('../../../i18n/locales/zh/routes.json'),
    require('../../../i18n/locales/zh/api.json')
  );
  return {
    useTranslation: () => ({
      t: (key: string) => i18nMap[key] ?? key,
      i18n: { language: 'zh' },
    }),
    initReactI18next: { type: '3rdParty', init: () => {} },
    Trans: ({ i18nKey, children }: { i18nKey?: string; children?: unknown }) =>
      i18nKey ? (i18nMap[i18nKey] ?? i18nKey) : children,
  };
});

vi.mock('@/i18n', () => {
  const merge = (...objs: Record<string, string>[]) => Object.assign({}, ...objs);
  const i18nMap = merge(
    require('../../../i18n/locales/zh/iam.json'),
    require('../../../i18n/locales/zh/common.json'),
    require('../../../i18n/locales/zh/components.json'),
    require('../../../i18n/locales/zh/pages.json'),
    require('../../../i18n/locales/zh/templates.json'),
    require('../../../i18n/locales/zh/schemas.json'),
    require('../../../i18n/locales/zh/routes.json'),
    require('../../../i18n/locales/zh/api.json')
  );
  return {
    default: {
      t: (key: string) => i18nMap[key] ?? key,
      language: 'zh',
      on: () => {},
      use: () => ({ init: () => {} }),
      init: () => {},
    },
  };
});

const { authApiMock, userApiMock, positionApiMock, addNotificationMock } = vi.hoisted(() => ({
  authApiMock: {
    listUsers: vi.fn(),
    createUser: vi.fn(),
    updateUser: vi.fn(),
    deleteUser: vi.fn(),
  },
  userApiMock: {
    disableUser: vi.fn(),
    enableUser: vi.fn(),
  },
  positionApiMock: {
    list: vi.fn(),
    userPositions: vi.fn(),
    assign: vi.fn(),
    batchAssign: vi.fn(),
  },
  addNotificationMock: vi.fn(),
}));

vi.mock('@/api/iam', () => ({
  authApi: authApiMock,
  userApi: userApiMock,
}));

vi.mock('@/api/iam/positions', () => ({ positionApi: positionApiMock }));

vi.mock('@/store', () => ({
  useNotificationStore: (selector?: any) =>
    selector
      ? selector({ addNotification: addNotificationMock })
      : { addNotification: addNotificationMock },
}));

vi.mock('@/module-configs/iam/config', async (importOriginal) => {
  const actual = await importOriginal<typeof import('@/module-configs/iam/config')>();
  return {
    ...actual,
    IAM_PATHS: { root: '/admin/iam', users: '/admin/iam/users' },
  };
});

const USERS = [
  { id: 'u-1', username: 'alice', email: 'alice@example.com', full_name: 'Alice', isactive: true },
];

beforeEach(() => {
  authApiMock.listUsers.mockReset().mockResolvedValue({
    success: true,
    data: { users: USERS, total: USERS.length },
  });
  userApiMock.disableUser.mockReset().mockResolvedValue({ success: true });
  userApiMock.enableUser.mockReset().mockResolvedValue({ success: true });
  positionApiMock.list
    .mockReset()
    .mockResolvedValue([{ id: 'p-1', code: 'P01', name: '车间主任' }]);
  positionApiMock.userPositions.mockReset().mockResolvedValue([]);
});

describe('UserManagementPage — IAM 岗位与启停', () => {
  it('renders position and enable/disable row actions', async () => {
    renderWithProviders(<UserManagementPage />);

    expect(await screen.findByLabelText('岗位')).toBeInTheDocument();
    expect(screen.getByLabelText('停用')).toBeInTheDocument();
  });

  it('opens position dialog from row action', async () => {
    renderWithProviders(<UserManagementPage />);

    fireEvent.click(await screen.findByLabelText('岗位'));

    await waitFor(() => {
      expect(screen.getByText(/岗位分配/)).toBeInTheDocument();
    });
  });

  it('opens batch position dialog from toolbar', async () => {
    renderWithProviders(<UserManagementPage />);

    fireEvent.click(await screen.findByText('批量分配岗位'));

    await waitFor(() => {
      expect(screen.getByLabelText('用户 ID 列表')).toBeInTheDocument();
    });
  });

  it('asks for confirmation before disabling a user', async () => {
    renderWithProviders(<UserManagementPage />);

    fireEvent.click(await screen.findByLabelText('停用'));

    await waitFor(() => {
      expect(screen.getByText('停用用户')).toBeInTheDocument();
    });
  });
});
