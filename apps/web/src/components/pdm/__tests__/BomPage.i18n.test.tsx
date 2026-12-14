import React from 'react';
import { describe, it, expect, vi } from 'vitest';
import { render, screen } from '@testing-library/react';
import { BrowserRouter } from 'react-router-dom';
import BomPage from '../BomPage';

vi.mock('@/components/templates/CrudPage', () => {
  const MockCrudPage = (props: { headerContent?: React.ReactNode | (() => React.ReactNode) }) => (
    <div data-testid='crud-page'>
      {typeof props.headerContent === 'function' ? props.headerContent() : props.headerContent}
    </div>
  );
  return {
    default: MockCrudPage,
    CrudPage: MockCrudPage,
  };
});

vi.mock('@/api/pdm/bom', () => ({
  bomApi: {
    listVersions: vi.fn().mockResolvedValue({ success: true, data: [] }),
    createVersion: vi.fn(),
    updateVersion: vi.fn(),
    deleteVersion: vi.fn(),
    listItems: vi.fn().mockResolvedValue({ success: true, data: [] }),
    createItem: vi.fn(),
    updateItem: vi.fn(),
    deleteItem: vi.fn(),
    activateVersion: vi.fn(),
    archiveVersion: vi.fn(),
    compareVersions: vi.fn(),
  },
}));

vi.mock('@/store', () => ({
  useNotificationStore: vi.fn((selector?: (state: unknown) => unknown) =>
    selector ? selector({ addNotification: vi.fn() }) : { addNotification: vi.fn() }
  ),
}));

describe('BomPage i18n', () => {
  it('renders the total-version label without unresolved comparison placeholders', async () => {
    render(
      <BrowserRouter>
        <BomPage />
      </BrowserRouter>
    );

    expect(await screen.findByText('BOM 版本总数')).toBeInTheDocument();
    expect(screen.queryByText(/\{\{v1\}\}/)).not.toBeInTheDocument();
    expect(screen.queryByText(/发现差异/)).not.toBeInTheDocument();
  });
});
