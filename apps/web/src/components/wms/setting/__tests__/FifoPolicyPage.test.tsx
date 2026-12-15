import { render, screen } from '@testing-library/react';
import { beforeAll, describe, expect, it, vi } from 'vitest';

import i18n, { ensureLanguageLoaded } from '@/i18n';
import { FifoPolicyPage } from '../FifoPolicyPage';

vi.mock('../WmsPolicySettings', () => ({
  WmsPolicySettings: (props: { title: string; subtitle?: string; description?: string }) => (
    <div data-testid='policy-settings'>
      {props.title}|{props.subtitle}|{props.description}
    </div>
  ),
}));

describe('FifoPolicyPage 中文文案', () => {
  beforeAll(async () => {
    await ensureLanguageLoaded('zh');
    if (i18n.language !== 'zh') {
      await i18n.changeLanguage('zh');
    }
  });

  it('标题和描述使用中文，不再显示英文 Strategy', () => {
    render(<FifoPolicyPage />);

    const content = screen.getByTestId('policy-settings').textContent || '';
    expect(content).toContain('出库批次顺序');
    expect(content).toContain('出库批次顺序策略');
    expect(content).not.toContain('Strategy');
  });
});
