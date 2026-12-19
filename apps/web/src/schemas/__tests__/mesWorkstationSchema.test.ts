import { describe, expect, it } from 'vitest';
import { workstationSchema } from '../mes/workstation';
import { WORK_STATION_STATUSES } from '@/api/mes/workStation';

/**
 * 工位页与后端契约的同源护栏。
 *
 * 历史上这里错了三处：编码列写 `code`（后端是 `station_no`，列表恒空、新建被丢）、
 * `supervisor`（后端无该列）、状态值域写成 `active/idle/maintenance/offline`
 * （库上 `CHECK (status IN ('available','active','inactive'))`，写入即 500）。
 * 这三处不改代码也能"渲染成功"，只有对账才能发现，所以固化成断言。
 */
describe('mes workstation schema ↔ 后端契约', () => {
  const fieldNames = workstationSchema.fields.map((f) => f.name);

  it('编码字段用 station_no，且不再出现后端起名不同的 code / 不存在的 supervisor', () => {
    expect(fieldNames).toContain('station_no');
    expect(fieldNames).not.toContain('code');
    expect(fieldNames).not.toContain('supervisor');
  });

  it('列表列与搜索字段都指向真实存在的字段', () => {
    const columns = workstationSchema.list?.columns ?? [];
    expect(columns).toContain('station_no');
    expect(columns).not.toContain('code');

    for (const name of [...columns, ...(workstationSchema.list?.searchFields ?? [])]) {
      expect(fieldNames, `列/搜索字段 ${name} 未在 fields 中定义`).toContain(name);
    }
  });

  it('表单分节只引用真实字段（删字段时不会留下悬空引用）', () => {
    for (const section of workstationSchema.formSections ?? []) {
      for (const name of section.fields) {
        expect(fieldNames, `表单分节引用了不存在的字段 ${name}`).toContain(name);
      }
    }
  });

  it('status 选项值域与后端 CHECK 完全一致', () => {
    const statusField = workstationSchema.fields.find((f) => f.name === 'status');
    expect(statusField).toBeDefined();
    const options =
      statusField?.type === 'select' && statusField.options?.type === 'static'
        ? statusField.options.options.map((o) => o.value)
        : [];
    expect([...options].sort()).toEqual([...WORK_STATION_STATUSES].sort());
    expect(statusField?.defaultValue).toBe('active');
  });

  it('列表徽标与筛选器的状态键也在同一值域内', () => {
    const badgeKeys = Object.keys(workstationSchema.list?.statusBadge?.colorMap ?? {});
    const labelKeys = Object.keys(workstationSchema.list?.statusBadge?.labelMap ?? {});
    expect([...badgeKeys].sort()).toEqual([...WORK_STATION_STATUSES].sort());
    expect([...labelKeys].sort()).toEqual([...WORK_STATION_STATUSES].sort());

    const filter = (workstationSchema.list?.filters ?? []).find((f) => f.id === 'status');
    const filterValues = (filter?.options ?? [])
      .map((o) => o.value)
      .filter((v) => v !== '');
    expect([...filterValues].sort()).toEqual([...WORK_STATION_STATUSES].sort());
  });
});
