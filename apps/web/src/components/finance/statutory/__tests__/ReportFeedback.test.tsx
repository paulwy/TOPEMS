import { render, screen } from '@testing-library/react';
import { describe, expect, it, vi } from 'vitest';

import zhFinance from '@/i18n/locales/zh/finance.json';
import { ChecksAlert } from '../ReportFeedback';

vi.mock('react-i18next', () => ({
  useTranslation: () => ({
    t: (key: string, options?: { defaultValue?: string }) =>
      zhFinance[key as keyof typeof zhFinance] ?? options?.defaultValue ?? key,
  }),
}));

describe('ChecksAlert', () => {
  it('使用可读勾稽名称，不向用户展示技术代码', () => {
    render(
      <ChecksAlert
        checks={[
          {
            code: 'profit_vs_current_year_profit',
            message: '后端中文兜底消息',
            expected: -100,
            actual: 0,
            difference: -100,
          },
        ]}
      />
    );

    expect(
      screen.getByText('净利润与本年利润及利润分配变动不一致（含未结转损益）')
    ).toBeInTheDocument();
    expect(screen.queryByText('profit_vs_current_year_profit')).not.toBeInTheDocument();
    expect(document.querySelector('tbody tr')).toHaveAttribute(
      'data-check-code',
      'profit_vs_current_year_profit'
    );
  });

  it('未知代码优先展示后端消息，消息缺失时使用通用勾稽项', () => {
    const { rerender } = render(
      <ChecksAlert
        checks={[
          {
            code: 'unknown_check',
            message: '后端返回的具体差异说明',
            expected: 1,
            actual: 2,
            difference: -1,
          },
        ]}
      />
    );

    expect(screen.getByText('后端返回的具体差异说明')).toBeInTheDocument();
    expect(screen.queryByText('unknown_check')).not.toBeInTheDocument();

    rerender(
      <ChecksAlert
        checks={[
          {
            code: 'unknown_check_without_message',
            expected: 1,
            actual: 2,
            difference: -1,
          },
        ]}
      />
    );

    expect(screen.getByText('勾稽项')).toBeInTheDocument();
    expect(screen.queryByText('unknown_check_without_message')).not.toBeInTheDocument();
  });
});
