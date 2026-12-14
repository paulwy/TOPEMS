import React from 'react';
import { describe, expect, it, vi } from 'vitest';
import { render, screen } from '@testing-library/react';
import { BrowserRouter } from 'react-router-dom';
import BomTemplatePage from '../setting/BomTemplatePage';
import CategoryRulePage from '../setting/CategoryRulePage';
import ChangeTemplatePage from '../setting/ChangeTemplatePage';
import DocApprovalFlowPage from '../setting/DocApprovalFlowPage';

vi.mock('@/components/common', () => ({
  PageContainer: ({
    title,
    subtitle,
    children,
  }: {
    title?: string;
    subtitle?: string;
    children?: React.ReactNode;
  }) => (
    <div>
      <h1>{title}</h1>
      <p>{subtitle}</p>
      {children}
    </div>
  ),
}));

vi.mock('@/components/templates', () => ({
  SettingsPageTemplate: ({ title, description }: { title?: string; description?: string }) => (
    <section>
      <h2>{title}</h2>
      <p>{description}</p>
    </section>
  ),
}));

vi.mock('@/api/pdm/settings', () => ({
  pdmSettingsApi: {
    getSettings: vi.fn().mockResolvedValue({ success: true, data: { settings: {} } }),
    updateSettings: vi.fn().mockResolvedValue({ success: true, data: { settings: {} } }),
  },
}));

const pages = [
  {
    Page: BomTemplatePage,
    description: '配置 BOM 默认类型、编号前缀、初始版本、版本控制、替代料和最大层级。',
  },
  {
    Page: CategoryRulePage,
    description: '配置物料/产品分类编码、自动生成规则、层级深度、默认状态和子分类策略。',
  },
  {
    Page: DocApprovalFlowPage,
    description: '配置默认审批层级、审批人角色、并行审批、超时处理和委托规则。',
  },
  {
    Page: ChangeTemplatePage,
    description: '配置变更单默认类型、优先级、编号规则、影响分析和实施周期。',
  },
];

describe('PDM settings copy', () => {
  it.each(pages)(
    'describes the implemented settings instead of a construction placeholder',
    async ({ Page, description }) => {
      render(
        <BrowserRouter>
          <Page />
        </BrowserRouter>
      );

      expect(await screen.findByText(description)).toBeInTheDocument();
      expect(screen.queryByText(/页面建设中/)).not.toBeInTheDocument();
    }
  );
});
