import React from 'react';
import { describe, it, expect, vi, beforeEach } from 'vitest';
import { render, screen, fireEvent } from '@testing-library/react';

import RsDocPage from '../RsDocPage';
import RsReleasePage from '../RsReleasePage';

const { notifications, crudProps } = vi.hoisted(() => ({
  notifications: [] as any[],
  crudProps: { current: null as any },
}));

vi.mock('@/components/templates/CrudPage', () => {
  const CrudPageStub = (props: any) => {
    crudProps.current = props;
    return React.createElement(
      'div',
      null,
      (props.customRowActions ?? []).map((a: any, i: number) =>
        React.createElement(
          'button',
          { key: `${a.key ?? a.label}-${i}`, onClick: () => a.onClick({ id: 1 }) },
          a.label
        )
      )
    );
  };
  return { CrudPage: CrudPageStub, default: CrudPageStub };
});

vi.mock('@/store', () => ({
  useNotificationStore: (selector?: any) => {
    const state = { addNotification: (n: any) => notifications.push(n) };
    return selector ? selector(state) : state;
  },
}));

vi.mock('@/api/rd', () => ({
  rdApi: {
    getStatistics: vi.fn().mockResolvedValue({ success: true, data: {} }),
    listDocuments: vi.fn().mockResolvedValue({ success: true, data: { items: [], total: 0 } }),
  },
  deployApi: {
    listDeploys: vi.fn().mockResolvedValue({ success: true, data: { items: [], total: 0 } }),
    createDeploy: vi.fn(),
  },
}));

vi.mock('@/i18n', () => {
  const map = require('../../../i18n/locales/zh/rd.json');
  return { default: { t: (k: string) => map[k] ?? k, language: 'zh' } };
});

vi.mock('react-i18next', () => {
  const map = require('../../../i18n/locales/zh/rd.json');
  return {
    useTranslation: () => ({ t: (k: string) => map[k] ?? k, i18n: { language: 'zh' } }),
    initReactI18next: { type: '3rdParty', init: () => {} },
  };
});

beforeEach(() => {
  notifications.length = 0;
  crudProps.current = null;
});

describe('RD 空实现动作收口', () => {
  it('document permission action explains the missing backend capability', () => {
    render(<RsDocPage />);

    const rows = crudProps.current?.customRowActions ?? [];
    const permission = rows.find((a: any) => a.key === 'permission');
    expect(permission).toBeTruthy();

    fireEvent.click(screen.getAllByRole('button').at(-1)!);

    expect(notifications.at(-1)?.type).toBe('info');
    expect(notifications.at(-1)?.message).toContain('后端权限端点');
  });

  it('release page relies on built-in detail action instead of a duplicate empty row action', () => {
    render(<RsReleasePage />);

    expect(crudProps.current?.detailContent).toBeTypeOf('function');
    expect(crudProps.current?.customRowActions).toBeUndefined();
  });
});
