import { describe, it, expect } from 'vitest';
import { imModuleConfig, imNavConfig } from '@/module-configs/im/config';

describe('IM 模块权限口径（普通员工 employee 角色）', () => {
  it('模块与导航基础门使用 im:read，而非邮件叶子码 im:mail:read', () => {
    expect(imModuleConfig.permission).toBe('im:read');
    expect(imNavConfig.permission).toBe('im:read');
  });

  it('聊天/通讯录叶子要求 im:read，邮件叶子保留 im:mail:read', () => {
    const byCode = Object.fromEntries(imModuleConfig.routes.map((route) => [route.code, route]));

    expect(byCode['im-chat'].requiredPermissions).toEqual(['im:read']);
    expect(byCode['im-contacts'].requiredPermissions).toEqual(['im:read']);
    expect(byCode['im-mail'].requiredPermissions).toEqual(['im:mail:read']);
  });

  it('路由 requiredPermissions 不存在重复码', () => {
    for (const route of imModuleConfig.routes) {
      const perms = route.requiredPermissions ?? [];
      expect(new Set(perms).size).toBe(perms.length);
    }
  });

  it('导航项权限与路由叶子一致', () => {
    const navByCode = Object.fromEntries(imNavConfig.navItems.map((item) => [item.code, item]));

    expect(navByCode['im-chat'].permission).toBe('im:read');
    expect(navByCode['im-contacts'].permission).toBe('im:read');
    expect(navByCode['im-mail'].permission).toBe('im:mail:read');
  });
});
