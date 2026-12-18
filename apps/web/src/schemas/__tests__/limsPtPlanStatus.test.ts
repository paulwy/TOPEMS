/**
 * LIMS PT 计划筛选码值守卫（第 21 批）
 *
 * 后端 PT_PLAN_STATUS_CODES = planning / sample_received / testing / evaluated，
 * 前端筛选曾是 in_progress / completed —— 这两个值后端不认，筛出来永远 0 行。
 */
import React from 'react';
import { describe, expect, it } from 'vitest';
import { toColumnDef } from '@/schema-dsl';
import i18n from '@/i18n';
import { getPtPlanStatusLabel, ptPlanSchema } from '../lims/ptPlan';

describe('lims PT 计划', () => {
  it('状态筛选项除 all 外必须等于后端四码值', () => {
    const filter = (ptPlanSchema.list?.filters ?? []).find((f) => f.id === 'status');
    expect(filter).toBeDefined();
    const opts = (filter as { options: Array<{ value: string }> }).options;
    const values = opts.map((o) => o.value).filter((v) => v !== 'all');
    expect(values).toEqual(['planning', 'sample_received', 'testing', 'evaluated']);
  });

  it('表单状态下拉与筛选用同一组码值', () => {
    const f = ptPlanSchema.fields.find((x) => x.name === 'status');
    expect(f).toBeDefined();
    const opts = (f!.options as { options: Array<{ value: string }> }).options;
    expect(opts.map((o) => o.value)).toEqual([
      'planning',
      'sample_received',
      'testing',
      'evaluated',
    ]);
  });

  it('状态标签覆盖真实状态机并原样回显未知码', () => {
    expect(getPtPlanStatusLabel('planning')).toBe(i18n.t('lims.pt_plan.k0'));
    expect(getPtPlanStatusLabel('sample_received')).toBe(i18n.t('lims.pt_plan.k1'));
    expect(getPtPlanStatusLabel('testing')).toBe(i18n.t('lims.pt_plan.k2'));
    expect(getPtPlanStatusLabel('evaluated')).toBe(i18n.t('lims.pt_plan.k3'));
    expect(getPtPlanStatusLabel('legacy_failed')).toBe('legacy_failed');
  });

  it('状态列按单元格值渲染，而不是把整行误当成 status', () => {
    const field = ptPlanSchema.fields.find((x) => x.name === 'status');
    expect(field).toBeDefined();
    const column = toColumnDef(field!);
    expect(column?.render).toBeDefined();

    const element = column!.render!({ status: 'sample_received' }, 0);
    expect(React.isValidElement(element)).toBe(true);
    expect((element.props as { label: string }).label).toBe(i18n.t('lims.pt_plan.k1'));

    const unknownElement = column!.render!({ status: 'legacy_failed' }, 1);
    expect((unknownElement.props as { label: string }).label).toBe('legacy_failed');

    expect(column!.render!({ status: null }, 2)).toBe('-');
  });
});
