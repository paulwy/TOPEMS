import React from 'react';
import { describe, expect, it, vi } from 'vitest';
import { renderWithProviders, screen } from '@/__tests__/test-utils';
import { MetricCard } from '../MetricCard';

vi.mock('@/i18n', () => ({
  default: {
    t: (key: string) => key,
  },
}));

describe('MetricCard i18n', () => {
  it('does not render a hardcoded English comparison label', () => {
    renderWithProviders(
      <MetricCard
        title='Samples'
        value={1}
        trend='up'
        animate={false}
      />
    );

    expect(screen.getByText('components.metric_card.vs_last_period')).toBeInTheDocument();
    expect(screen.queryByText('vs last period')).not.toBeInTheDocument();
  });
});
