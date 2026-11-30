import { describe, it, expect } from 'vitest';
import runtime from '../runtime';

const GROUP1_SERVICES: Record<string, string> = {
  iam: '/api/core/iam',
  workflow: '/api/core/flow',
  flow: '/api/core/flow',
  file: '/api/core/file',
  // V514-2: 后端实际注册 /api/core/api/migrations/*，已对齐
  migration: '/api/core/api',
  // doc 仍由 unified-core 承载（虚拟服务），路径含 /api/core 前缀
  doc: '/api/core/doc',
  // automation 初期落地 unified-core，路径 /api/core/automation
  automation: '/api/core/automation',
  core: '/api/core',
};

const GROUP2_SERVICES = [
  'mail',
  'im',
  'notification',
  'erp',
  'finance',
  'ai',
  'hrm',
  'pm',
  'crm',
  'mes',
  'pdm',
  'scm',
  'wms',
  'tms',
  'srm',
  'qms',
  'lims',
  'ehs',
  'rd',
  'bi',
  // analytics 是 bi 的历史别名，路径完全一致
  'analytics',
  // monitor 已从 unified-core 外迁为独立服务
  'monitor',
  'portal',
  'mobile',
  'gis',
  'integration',
  'search',
  // V68.1 拆分服务
  'plugin-registry',
  'ticket',
  // [V2026.08 已合并] feedback 已合并至 ticket（customer_feedback 类型）
  // master-data 已从 unified-core 外迁，路径 /api/master-data（无 /core 前缀）
  // 2026-11-30：master / aps 客户端别名已移除，只保留标准名
  'master-data',
];

const EXTERNAL_SERVICES = ['jaeger'];

describe('runtime.ts services 路由契约', () => {
  it('所有服务路径均不包含 /v1', () => {
    Object.entries(runtime.services).forEach(([key, value]) => {
      if (EXTERNAL_SERVICES.includes(key)) return;
      expect(String(value)).not.toContain('/v1');
    });
  });

  it('Group1 核心虚拟服务前缀正确', () => {
    Object.entries(GROUP1_SERVICES).forEach(([key, expected]) => {
      const val = (runtime.services as unknown as Record<string, unknown>)[key] as string;
      expect(val).toBeDefined();
      if (key === 'core') {
        expect(val).toBe('/api/core');
      } else {
        expect(val.startsWith('/api/core/')).toBe(true);
      }
      expect(val).toBe(expected);
    });
  });

  it('Group2 独立进程服务无 /core 前缀', () => {
    GROUP2_SERVICES.forEach((key) => {
      const val = (runtime.services as unknown as Record<string, unknown>)[key] as string;
      expect(val).toBeDefined();
      expect(val.startsWith('/api/core')).toBe(false);
      expect(val.startsWith('/api/')).toBe(true);
    });
  });

  it('jaeger 是独立 HTTP URL（不在 /api 体系内）', () => {
    const val = (runtime.services as unknown as Record<string, unknown>).jaeger as string;
    expect(val.startsWith('http')).toBe(true);
  });

  it('services 总数与预期一致（防止有人新增遗漏分类）', () => {
    const defined = Object.keys(runtime.services).length;
    const expected =
      Object.keys(GROUP1_SERVICES).length + GROUP2_SERVICES.length + EXTERNAL_SERVICES.length;
    expect(defined).toBe(expected);
  });
});
