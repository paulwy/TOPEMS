import { describe, expect, it } from 'vitest';

import { applyDictionaryLabels } from '../dictionaryColumns';
import { getColumns } from '../types';
import type { EntitySchema } from '../types';

function makeSchema(): EntitySchema {
  return {
    entity: 'test_recruitment',
    title: '招聘',
    api: { module: 'hrm', resource: 'jobOpenings' },
    fields: [
      { name: 'title', label: '职位', type: 'text' },
      { name: 'department_id', label: '部门', type: 'select' },
      {
        name: 'status',
        label: '状态',
        type: 'select',
        // A-15 契约：arity=1 时入参是单元格值（不是整行），这里按值语义写
        renderCell: (value: unknown) => `自定义-${String(value)}`,
      },
    ],
    list: { columns: ['title', 'department_id', 'status'] },
    dynamicOptions: [
      {
        field: 'department_id',
        queryKey: ['hrm', 'departments', 'options'],
        loader: async () => [],
      },
      {
        field: 'status',
        queryKey: ['hrm', 'status', 'options'],
        loader: async () => [],
      },
    ],
  } as EntitySchema;
}

describe('applyDictionaryLabels', () => {
  it('把动态选项字段的原始值渲染成标签', () => {
    const schema = makeSchema();
    const columns = applyDictionaryLabels(getColumns(schema), schema, {
      department_id: [{ value: 'dept-uuid-1', label: '研发部' }],
    });
    const deptColumn = columns.find((c) => c.id === 'department_id');
    expect(deptColumn?.render).toBeTypeOf('function');
    expect(deptColumn?.render?.({ department_id: 'dept-uuid-1' } as never, 0)).toBe('研发部');
  });

  it('命中不到时回落原值，而不是显示占位符', () => {
    const schema = makeSchema();
    const columns = applyDictionaryLabels(getColumns(schema), schema, {
      department_id: [{ value: 'dept-uuid-1', label: '研发部' }],
    });
    const deptColumn = columns.find((c) => c.id === 'department_id');
    expect(deptColumn?.render?.({ department_id: 'dept-uuid-9' } as never, 0)).toBe('dept-uuid-9');
  });

  it('空值渲染为 -，空选项列表保持原列', () => {
    const schema = makeSchema();
    const withOptions = applyDictionaryLabels(getColumns(schema), schema, {
      department_id: [{ value: 'dept-uuid-1', label: '研发部' }],
    });
    const deptColumn = withOptions.find((c) => c.id === 'department_id');
    expect(deptColumn?.render?.({ department_id: null } as never, 0)).toBe('-');

    const withoutOptions = applyDictionaryLabels(getColumns(schema), schema, { department_id: [] });
    const untouched = withoutOptions.find((c) => c.id === 'department_id');
    const original = getColumns(schema).find((c) => c.id === 'department_id');
    expect(untouched).toEqual(original);
  });

  it('字段自带 renderCell 时不接管', () => {
    const schema = makeSchema();
    const columns = applyDictionaryLabels(getColumns(schema), schema, {
      status: [{ value: 'open', label: '招聘中' }],
    });
    const statusColumn = columns.find((c) => c.id === 'status');
    expect(statusColumn?.render?.({ status: 'open' } as never, 0)).toBe('自定义-open');
  });

  it('未声明 dynamicOptions 的 schema 原样返回', () => {
    const schema = makeSchema();
    const plain = { ...schema, dynamicOptions: undefined } as EntitySchema;
    const columns = getColumns(plain);
    expect(applyDictionaryLabels(columns, plain, {})).toBe(columns);
  });
});
