/**
 * 列表列字典化 —— 把「存 ID / code」的列渲染成业务名称
 *
 * 背景：schema 里 `dynamicOptions` 只在表单里生效，列表列仍按原值输出，
 * 于是部门、岗位这类外键列会直接显示 UUID（如「部门」列显示
 * `3f2a...-...`）。本工具在列定义阶段接管这些列：
 * - 只处理声明了 `dynamicOptions` 的字段；
 * - 选项还没加载出来（空数组）时回落原值，绝不显示空白占位；
 * - 命中不到某项时回落原值，避免把有效数据抹成 `-`；
 * - 字段自带 `renderCell` 时不接管，尊重显式渲染。
 */

import type { ColumnDef } from '@/components/templates/list/types';

import type { EntitySchema } from './types';

export interface DictionaryOption {
  value: string;
  label: string;
}

/** 字段名 → 选项数组（来自 useDynamicOptions 的结果） */
export type DictionaryOptions = Record<string, DictionaryOption[] | undefined>;

/**
 * 给列定义套上字典标签。
 *
 * @param columns         getColumns/customColumns 产出的列定义
 * @param schema          当前页面的 EntitySchema
 * @param dynamicOptions  useDynamicOptions 的返回值（字段名 → { options })
 */
export function applyDictionaryLabels<T = Record<string, unknown>>(
  columns: ColumnDef<T>[],
  schema: EntitySchema<T>,
  dynamicOptions?: DictionaryOptions
): ColumnDef<T>[] {
  if (columns.length === 0) return columns;

  const configs = schema.dynamicOptions ?? [];
  if (configs.length === 0) return columns;

  const dynamicFields = new Set(configs.map((c) => c.field));
  const explicitRender = new Set(
    schema.fields.filter((f) => typeof f.renderCell === 'function').map((f) => f.name)
  );

  let changed = false;
  const next = columns.map((column) => {
    if (!dynamicFields.has(column.id)) return column;
    if (explicitRender.has(column.id)) return column;

    const options = dynamicOptions?.[column.id];
    if (!options || options.length === 0) return column;

    const labelMap = new Map(options.map((o) => [String(o.value), o.label ?? String(o.value)]));
    changed = true;
    return {
      ...column,
      render: (row: T) => {
        const value = (row as Record<string, unknown> | null)?.[column.id];
        if (value === null || value === undefined || value === '') return '-';
        return labelMap.get(String(value)) ?? String(value);
      },
    };
  });

  // 没有任何列被接管时返回原数组，避免无意义的重渲染
  return changed ? next : columns;
}
