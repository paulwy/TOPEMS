/**
 * LIMS PT 计划筛选码值守卫（第 21 批）
 *
 * 后端 PT_PLAN_STATUS_CODES = planning / sample_received / testing / evaluated，
 * 前端筛选曾是 in_progress / completed —— 这两个值后端不认，筛出来永远 0 行。
 */
import { describe, expect, it } from 'vitest';
import { ptPlanSchema } from '../lims/ptPlan';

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
});
