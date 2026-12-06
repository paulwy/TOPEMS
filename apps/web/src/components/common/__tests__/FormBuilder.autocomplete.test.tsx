import React from 'react';
import { render, screen, waitFor } from '@testing-library/react';
import { describe, it, expect, vi } from 'vitest';

import FormBuilder from '@/components/common/FormBuilder';

vi.unmock('@/components/common/FormBuilder');

// BUG-043：optionsAsync 字段编辑回显。此前 value 先在 field.options（空数组）里查找，
// 永远匹配不到异步选项，导致已有客户显示为空。
describe('FormBuilder · 异步 autocomplete 编辑回显', () => {
  it('已有值且异步选项加载后显示选项名称', async () => {
    const optionsAsync = vi.fn(async () => [
      { value: 'cust-1', label: '上海远洋智能装备有限公司' },
    ]);

    render(
      <FormBuilder<Record<string, unknown>>
        mode='edit'
        fields={[
          {
            name: 'customer_id',
            label: '客户',
            type: 'autocomplete',
            required: true,
            optionsAsync,
          },
        ]}
        initialValues={{ customer_id: 'cust-1' }}
        onSubmit={() => undefined}
      />
    );

    await waitFor(() => {
      expect(optionsAsync).toHaveBeenCalledWith('');
    });
    await waitFor(() => {
      expect(screen.getByLabelText(/客户/)).toHaveValue('上海远洋智能装备有限公司');
    });
  });
});
