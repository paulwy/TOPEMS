import React from 'react';
import { describe, expect, it } from 'vitest';
import { render, screen } from '@testing-library/react';
import { MemoryRouter } from 'react-router-dom';
import { WizardPageTemplate, type WizardStep } from '../WizardPageTemplate';

const steps: WizardStep[] = [
  {
    id: 'basic',
    label: '基本信息',
    description: '填写基本信息',
    component: <div>步骤内容</div>,
  },
  {
    id: 'confirm',
    label: '确认',
    description: '确认信息',
    component: <div>确认内容</div>,
  },
];

const renderWizard = (submitting = false, initialStep = 0) =>
  render(
    <MemoryRouter>
      <WizardPageTemplate
        title='新建项目向导'
        subtitle='引导式创建项目'
        steps={steps}
        initialStep={initialStep}
        showProgress
        showNavigation
        submitting={submitting}
      />
    </MemoryRouter>
  );

describe('WizardPageTemplate progress label', () => {
  it('shows progress label instead of submitting text before submission', () => {
    renderWizard();

    expect(screen.getByText('进度')).toBeInTheDocument();
    expect(screen.queryByText('提交中...')).not.toBeInTheDocument();
    expect(screen.getByRole('button', { name: '下一步' })).toBeInTheDocument();
  });

  it('uses submitting text only for the action button while submitting', () => {
    renderWizard(true, 1);

    expect(screen.getByText('进度')).toBeInTheDocument();
    expect(screen.getByRole('button', { name: '提交中...' })).toBeInTheDocument();
  });
});
