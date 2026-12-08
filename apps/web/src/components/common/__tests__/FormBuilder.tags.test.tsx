import React from 'react';
import { render, screen, fireEvent } from '@testing-library/react';
import { describe, it, expect, vi } from 'vitest';

import FormBuilder from '@/components/common/FormBuilder';

vi.unmock('@/components/common/FormBuilder');

// 检验任务 test_items 是 jsonb 字符串数组（Rust Vec<String>）。
// 旧实现用 4 项静态 checkbox，value 还是 i18n 文案，且词条缺失时界面直接显示 key 串。
// tags 字段要求：值为真正的字符串数组、回车可追加、空数组按"必填未填"拦下。
describe('FormBuilder · tags 字段（字符串数组）', () => {
  const submitSpy = vi.fn();

  const renderForm = (initialValues: Record<string, unknown> = {}) =>
    render(
      <FormBuilder<Record<string, unknown>>
        mode='edit'
        fields={[
          {
            name: 'test_items',
            label: '检验项目',
            type: 'tags',
            required: true,
            placeholder: '输入后按回车添加',
          },
        ]}
        initialValues={initialValues}
        onSubmit={submitSpy}
        showReset={false}
      />
    );

  it('已有数组值渲染成标签', () => {
    renderForm({ test_items: ['水分', '灰分'] });
    expect(screen.getByText('水分')).toBeInTheDocument();
    expect(screen.getByText('灰分')).toBeInTheDocument();
  });

  it('回车追加后提交的是字符串数组', () => {
    submitSpy.mockClear();
    renderForm({ test_items: [] });
    const input = screen.getByPlaceholderText('输入后按回车添加');
    fireEvent.change(input, { target: { value: '重金属' } });
    fireEvent.keyDown(input, { key: 'Enter', code: 'Enter' });
    // 避免中文输入法合成态：真实交互里 isComposing=true 时不应追加
    expect(screen.getByText('重金属')).toBeInTheDocument();

    fireEvent.click(screen.getByRole('button', { name: /提交|保存|submit|save/i }));
    expect(submitSpy).toHaveBeenCalledTimes(1);
    const payload = submitSpy.mock.calls[0][0] as { test_items: string[] };
    expect(Array.isArray(payload.test_items)).toBe(true);
    expect(payload.test_items).toEqual(['重金属']);
  });

  it('空数组按必填未填拦下', () => {
    submitSpy.mockClear();
    renderForm({ test_items: [] });
    fireEvent.click(screen.getByRole('button', { name: /提交|保存|submit|save/i }));
    expect(submitSpy).not.toHaveBeenCalled();
  });
});
