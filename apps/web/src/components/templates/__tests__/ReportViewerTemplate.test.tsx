// 全局 setup-mocks 会把所有 *Template 换成 children-only 桩，导致这里无法验证
// 「children 与结构化插槽共存」的真实行为，因此本文件显式解除对模板的 mock。
import React from 'react';
import { describe, it, expect, vi } from 'vitest';
import { renderWithProviders, screen } from '@/__tests__/test-utils';

vi.unmock('@/components/templates/ReportViewerTemplate');

const { ReportViewerTemplate } = await import('@/components/templates/ReportViewerTemplate');

describe('ReportViewerTemplate 插槽与 children 的共存语义', () => {
  it('同时给出 children 与结构化插槽时全部渲染，children 在最前', () => {
    const { container } = renderWithProviders(
      <ReportViewerTemplate
        mode='center'
        statsHeader={<div>STATS</div>}
        filterBar={<div>FILTER</div>}
        tabs={<div>TABS</div>}
        content={<div>CONTENT</div>}
      >
        <div>PAGE-HEADER</div>
      </ReportViewerTemplate>
    );

    // 报表中心的标题/操作按钮走 children，其余插槽走 props：一个都不能丢
    expect(screen.getByText('PAGE-HEADER')).toBeInTheDocument();
    expect(screen.getByText('STATS')).toBeInTheDocument();
    expect(screen.getByText('FILTER')).toBeInTheDocument();
    expect(screen.getByText('TABS')).toBeInTheDocument();
    expect(screen.getByText('CONTENT')).toBeInTheDocument();

    // children 作为页面自定义头部渲染在结构化插槽之前
    const text = container.textContent ?? '';
    expect(text.indexOf('PAGE-HEADER')).toBeLessThan(text.indexOf('STATS'));
    expect(text.indexOf('PAGE-HEADER')).toBeLessThan(text.indexOf('CONTENT'));
  });

  it('只给 children 时等价于仅外壳透传', () => {
    renderWithProviders(
      <ReportViewerTemplate mode='center'>
        <div>ONLY-CHILDREN</div>
      </ReportViewerTemplate>
    );
    expect(screen.getByText('ONLY-CHILDREN')).toBeInTheDocument();
  });

  it('加载中优先展示加载态，插槽与 children 都不渲染', () => {
    renderWithProviders(
      <ReportViewerTemplate
        mode='center'
        loading
        loadingText='加载中'
        content={<div>CONTENT</div>}
      >
        <div>PAGE-HEADER</div>
      </ReportViewerTemplate>
    );
    expect(screen.getByText('加载中')).toBeInTheDocument();
    expect(screen.queryByText('CONTENT')).not.toBeInTheDocument();
    expect(screen.queryByText('PAGE-HEADER')).not.toBeInTheDocument();
  });
});
