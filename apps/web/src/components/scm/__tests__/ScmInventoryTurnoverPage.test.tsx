import React from 'react';
import { describe, it, expect, vi, beforeEach } from 'vitest';
import { render, screen, waitFor } from '@testing-library/react';

import ScmInventoryTurnoverPage from '@/components/scm/ScmInventoryTurnoverPage';

vi.mock('@/components/templates/CrudPage', () => ({
  default: ({ schema, breadcrumbs, headerContent, extraQueryParams }: any) => (
    <div data-testid='crud-page'>
      <div data-testid='schema-name'>{schema?.name}</div>
      <div data-testid='breadcrumbs'>{breadcrumbs?.length}</div>
      <div data-testid='extra-params'>{JSON.stringify(extraQueryParams)}</div>
      <div data-testid='header-content'>
        {typeof headerContent === 'function' ? headerContent([], 0, '') : headerContent}
      </div>
    </div>
  ),
}));

vi.mock('@/schemas/scm', () => ({
  inventoryTurnoverSchema: { name: 'inventoryTurnover' },
}));

const listMock = vi.fn();
const daysMock = vi.fn();
const trendMock = vi.fn();
const abcMock = vi.fn();
const alertsMock = vi.fn();

vi.mock('@/api/scm', () => ({
  scmApi: {
    inventoryTurnover: {
      list: (...args: unknown[]) => listMock(...args),
      days: (...args: unknown[]) => daysMock(...args),
      trend: (...args: unknown[]) => trendMock(...args),
      abcClassification: (...args: unknown[]) => abcMock(...args),
    },
    inventoryAlerts: {
      list: (...args: unknown[]) => alertsMock(...args),
    },
  },
}));

vi.mock('@/store', () => ({
  useNotificationStore: (selector?: any) =>
    selector ? selector({ addNotification: vi.fn() }) : { addNotification: vi.fn() },
}));

vi.mock('@mui/material', () => ({
  Box: ({ children }: any) => <div>{children}</div>,
  Button: ({ children, onClick }: any) => <button onClick={onClick}>{children}</button>,
  Card: ({ children }: any) => <div>{children}</div>,
  CardContent: ({ children }: any) => <div>{children}</div>,
  Stack: ({ children }: any) => <div>{children}</div>,
  TextField: ({ label, value, onChange }: any) => (
    <input
      aria-label={label}
      value={value ?? ''}
      onChange={onChange}
    />
  ),
  Tooltip: ({ children }: any) => <div>{children}</div>,
  Typography: ({ children }: any) => <span>{children}</span>,
  useTheme: () => ({
    palette: {
      primary: { main: 'primary' },
      success: { light: 'success' },
      warning: { main: 'warning' },
    },
  }),
  Alert: ({ children }: any) => <div>{children}</div>,
  Chip: ({ label }: any) => <span>{label}</span>,
  CircularProgress: () => <div>loading</div>,
  Dialog: ({ children, open }: any) => (open ? <div>{children}</div> : null),
  DialogContent: ({ children }: any) => <div>{children}</div>,
  DialogTitle: ({ children }: any) => <div>{children}</div>,
  IconButton: ({ children, onClick }: any) => <button onClick={onClick}>{children}</button>,
  LinearProgress: () => <div>progress</div>,
  MenuItem: ({ children }: any) => <option>{children}</option>,
  Table: ({ children }: any) => <table>{children}</table>,
  TableBody: ({ children }: any) => <tbody>{children}</tbody>,
  TableCell: ({ children }: any) => <td>{children}</td>,
  TableHead: ({ children }: any) => <thead>{children}</thead>,
  TablePagination: () => <div>pager</div>,
  TableRow: ({ children }: any) => <tr>{children}</tr>,
}));

vi.mock('@mui/icons-material', () => ({}));

vi.mock('lucide-react', () => ({
  AlertTriangle: () => <span>alert</span>,
  Download: () => <span>download</span>,
  PieChart: () => <span>pie</span>,
  TrendingUp: () => <span>trend</span>,
  X: () => <span>close</span>,
}));

vi.mock('recharts', () => ({
  ResponsiveContainer: ({ children }: any) => <div>{children}</div>,
  ComposedChart: ({ children }: any) => <div>{children}</div>,
  Bar: () => null,
  Line: () => null,
  XAxis: () => null,
  YAxis: () => null,
  CartesianGrid: () => null,
  Tooltip: () => null,
  Legend: () => null,
}));

vi.mock('react-i18next', () => ({
  useTranslation: () => ({ t: (key: string) => key }),
}));

vi.mock('@/i18n', () => ({
  default: { t: (key: string) => key },
}));

describe('ScmInventoryTurnoverPage', () => {
  beforeEach(() => {
    listMock.mockReset();
    daysMock.mockReset();
    trendMock.mockReset();
    abcMock.mockReset();
    alertsMock.mockReset();
    daysMock.mockResolvedValue({ success: false, data: null, message: 'no data' });
  });

  it('渲染 CrudPage 并传入正确的 schema', () => {
    render(<ScmInventoryTurnoverPage />);
    expect(document.querySelector('[data-testid="schema-name"]')?.textContent).toBe(
      'inventoryTurnover'
    );
  });

  it('渲染 3 个面包屑', () => {
    render(<ScmInventoryTurnoverPage />);
    expect(document.querySelector('[data-testid="breadcrumbs"]')?.textContent).toBe('3');
  });

  it('默认按近 90 天查询，把期间作为列表查询参数', () => {
    render(<ScmInventoryTurnoverPage />);
    const params = JSON.parse(
      document.querySelector('[data-testid="extra-params"]')?.textContent ?? '{}'
    );
    expect(params.start_date).toMatch(/^\d{4}-\d{2}-\d{2}$/);
    expect(params.end_date).toMatch(/^\d{4}-\d{2}-\d{2}$/);
    const span = new Date(params.end_date).getTime() - new Date(params.start_date).getTime();
    expect(Math.round(span / 86400000)).toBe(90);
  });

  it('头部提供趋势、ABC、预警三个入口与导出按钮', () => {
    render(<ScmInventoryTurnoverPage />);
    expect(screen.getByText('scm.scm_inventory_turnover_page.e2')).toBeTruthy();
    expect(screen.getByText('scm.inventory_turnover_page.k52')).toBeTruthy();
    expect(screen.getByText('scm.inventory_turnover_page.k53')).toBeTruthy();
    expect(screen.getByText('scm.scm_inventory_turnover_page.e1')).toBeTruthy();
  });

  it('进入页面即拉取整体周转统计用于概览卡', async () => {
    render(<ScmInventoryTurnoverPage />);
    await waitFor(() => expect(daysMock).toHaveBeenCalledTimes(1));
    expect(daysMock.mock.calls[0][0]).toHaveProperty('start_date');
  });
});
