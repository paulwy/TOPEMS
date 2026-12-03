import { describe, it, expect } from 'vitest';
import { render, screen } from '@testing-library/react';
import '@testing-library/jest-dom';
import { Building2 } from 'lucide-react';

import { StatTile } from '../StatTile';

describe('StatTile', () => {
  it('renders with label and value', () => {
    render(
      <StatTile
        label='总客户数'
        value={1234}
      />
    );

    expect(screen.getByText('总客户数')).toBeInTheDocument();
    expect(screen.getByText('1234')).toBeInTheDocument();
  });

  it('renders with icon', () => {
    render(
      <StatTile
        label='总客户数'
        value={1234}
        icon={Building2}
      />
    );

    // 图标应该渲染
    const iconElement = document.querySelector('.lucide-building-2');
    expect(iconElement).toBeInTheDocument();
  });

  it('renders with trend', () => {
    render(
      <StatTile
        label='总客户数'
        value={1234}
        trend='up'
        trendValue='+12.5%'
      />
    );

    expect(screen.getByText('+12.5%')).toBeInTheDocument();
  });

  it('shows placeholder and hides unit for null/undefined/empty value', () => {
    const { rerender } = render(
      <StatTile
        label='OEE'
        value={null}
        unit='%'
      />
    );
    expect(screen.getByText('-')).toBeInTheDocument();
    expect(screen.queryByText('%')).not.toBeInTheDocument();

    rerender(
      <StatTile
        label='OEE'
        value={undefined}
        unit='%'
      />
    );
    expect(screen.getByText('-')).toBeInTheDocument();

    rerender(
      <StatTile
        label='OEE'
        value=''
        unit='%'
      />
    );
    expect(screen.getByText('-')).toBeInTheDocument();
  });

  it('shows placeholder when empty prop is true', () => {
    render(
      <StatTile
        label='产量'
        value={1234}
        empty
        unit='件'
      />
    );
    expect(screen.getByText('-')).toBeInTheDocument();
    expect(screen.queryByText('件')).not.toBeInTheDocument();
  });

  it('renders skeleton while loading and hides value', () => {
    render(
      <StatTile
        label='产量'
        value={1234}
        loading
      />
    );
    expect(screen.queryByText('1234')).not.toBeInTheDocument();
    expect(document.querySelector('.skeleton')).toBeInTheDocument();
  });
});
