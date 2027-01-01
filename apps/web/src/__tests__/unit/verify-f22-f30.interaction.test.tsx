/**
 * F-22 / F-30 交互级验证（不是静态检查，是真的点按钮 / 真的往输入框里打字）
 *
 * - F-22：FormBuilder 的 number 字段必须带 step="any"，输入 1.5 后 value 保持、不再 stepMismatch；
 * - F-30：考勤页点“补录”按钮后，Modal(role=dialog) 必须出现，且浮层层级为 --z-modal(700)。
 *
 * 放在 __tests__/unit 下：走 unit project（不加载 setup-mocks），因此能渲染真实的
 * FormBuilder / HrmAttendanceRedesignPage，而不是全局 mock 桩。
 */
import React from 'react';
import { describe, it, expect, vi, afterEach } from 'vitest';
import { render, screen, fireEvent, cleanup, waitFor } from '@testing-library/react';
import { MemoryRouter } from 'react-router-dom';
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { ThemeProvider, createTheme } from '@mui/material/styles';
import i18n from '@/i18n';
import FormBuilder from '@/components/common/FormBuilder';

vi.mock('@/api/hrm/attendance', () => ({
  attendanceApi: {
    list: vi.fn(async () => ({ success: true, data: { items: [], total: 0 } })),
    create: vi.fn(async () => ({ success: true, data: {} })),
    update: vi.fn(async () => ({ success: true, data: {} })),
    delete: vi.fn(async () => ({ success: true })),
  },
}));

import HrmAttendancePage from '@/components/hrm/HrmAttendanceRedesignPage';

const renderWithProviders = (ui: React.ReactElement) => {
  const qc = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  return render(
    <ThemeProvider theme={createTheme()}>
      <QueryClientProvider client={qc}>
        <MemoryRouter initialEntries={['/hrm/attendance']}>{ui}</MemoryRouter>
      </QueryClientProvider>
    </ThemeProvider>
  );
};

describe('F-22 / F-30 交互验证', () => {
  afterEach(() => cleanup());

  it('F-22：number 字段 step=any，输入 1.5 不被浏览器校验拦下', async () => {
    renderWithProviders(
      <FormBuilder
        fields={[{ name: 'amount', label: '金额', type: 'number' as const }]}
        onSubmit={() => undefined}
      />
    );

    const input = document.querySelector('input[type="number"]') as HTMLInputElement;
    expect(input, '应渲染出 number 输入框').toBeTruthy();
    expect(input.getAttribute('step'), 'step 必须是 any').toBe('any');

    fireEvent.change(input, { target: { value: '1.5' } });
    expect(input.value, '小数应被保留').toBe('1.5');

    const form = input.closest('form');
    expect(form, 'number 字段应位于 form 内').toBeTruthy();
    expect(form!.checkValidity(), '1.5 不应触发 stepMismatch').toBe(true);
  });

  it('F-30：考勤页点“补录”按钮，弹窗（role=dialog）必须出现', async () => {
    const { container } = renderWithProviders(<HrmAttendancePage />);

    const label = i18n.t('hrm.attendance_redesign_page.k7');
    let target: HTMLElement | undefined;
    await waitFor(() => {
      const buttons = Array.from(container.querySelectorAll('button'));
      target =
        buttons.find((b) => (b.textContent || '').includes(label)) ||
        buttons.find((b) => /补录/.test(b.textContent || ''));
      expect(target, `找不到“补录”按钮（label=${label}）`).toBeTruthy();
    });

    fireEvent.click(target!);
    await waitFor(() => {
      expect(screen.getByRole('dialog')).toBeTruthy();
    });

    const dialog = screen.getByRole('dialog');
    const overlay = dialog.closest('[role="presentation"]') as HTMLElement | null;
    expect(overlay, '弹窗应有 role=presentation 的遮罩层').toBeTruthy();
    expect(overlay!.style.zIndex, '浮层层级应为 --z-modal(1500)').toBe('var(--z-modal, 1500)');
  });
});
