import type { ModuleNavConfig, NavItemConfig, NavItem, ModuleCardConfig, NavGroup } from './types';
import { NAV_GROUPS } from './types';
import { logger } from '@/utils/logger';
import i18n from '@/i18n';
import { resolveNavLabel } from './navLabel';

type EventListener = (...args: unknown[]) => void;

class SimpleEventEmitter {
  private listeners: Map<string, EventListener[]> = new Map();
  private maxListeners = 100;

  setMaxListeners(n: number): void {
    this.maxListeners = n;
  }

  on(event: string, listener: EventListener): void {
    const arr = this.listeners.get(event) || [];
    if (arr.length >= this.maxListeners) {
      logger.warn(
        `MaxListenersExceededWarning: Possible memory leak detected. ${arr.length + 1} ${event} listeners added.`
      );
    }
    arr.push(listener);
    this.listeners.set(event, arr);
  }

  off(event: string, listener: EventListener): void {
    const arr = this.listeners.get(event);
    if (!arr) return;
    const idx = arr.indexOf(listener);
    if (idx !== -1) arr.splice(idx, 1);
  }

  emit(event: string, ...args: unknown[]): void {
    const arr = this.listeners.get(event);
    if (!arr) return;
    for (const listener of [...arr]) {
      try {
        listener(...args);
      } catch (e: unknown) {
        logger.error(`Error in event listener for "${event}":`, e);
      }
    }
  }

  removeAllListeners(event?: string): void {
    if (event) {
      this.listeners.delete(event);
    } else {
      this.listeners.clear();
    }
  }
}

export class NavigationRegistryV2 {
  private static instance: NavigationRegistryV2;
  private modules: Map<string, ModuleNavConfig> = new Map();
  public emitter: SimpleEventEmitter;

  private constructor() {
    this.emitter = new SimpleEventEmitter();
    this.emitter.setMaxListeners(100);
  }

  static getInstance(): NavigationRegistryV2 {
    if (!NavigationRegistryV2.instance) {
      NavigationRegistryV2.instance = new NavigationRegistryV2();
    }
    return NavigationRegistryV2.instance;
  }

  registerModule(config: ModuleNavConfig): void {
    this.modules.set(config.code, config);
    this.emitter.emit('navigationUpdated', config.code);
  }

  unregisterModule(moduleCode: string): void {
    this.modules.delete(moduleCode);
    this.emitter.emit('navigationUpdated', moduleCode);
  }

  getModule(moduleCode: string): ModuleNavConfig | undefined {
    return this.modules.get(moduleCode);
  }

  getAllModules(): ModuleNavConfig[] {
    return Array.from(this.modules.values()).sort((a, b) => (a.order || 0) - (b.order || 0));
  }

  /**
   * F-14：模块级 permission 只作为“总开关”的上限，不当成唯一判据。
   * 若模块门禁权限缺失但至少有一个子菜单可访问，模块仍需展示（否则整组菜单空白，
   * 用户只看到“少了两个模块”却没有任何提示）。只有子菜单也全不可访问时才整组隐藏。
   */
  private isModuleVisible(
    module: ModuleNavConfig,
    hasPermission?: (perm: string) => boolean
  ): boolean {
    if (!hasPermission) return true;
    if (!module.permission || hasPermission(module.permission)) return true;
    return module.navItems.some((item) => !item.permission || hasPermission(item.permission));
  }

  private getModuleFirstPath(
    module: ModuleNavConfig,
    hasPermission?: (perm: string) => boolean
  ): string {
    const candidates = module.navItems.filter((item) => item.path && item.showInSidebar !== false);
    const permitted = hasPermission
      ? candidates.find((item) => !item.permission || hasPermission(item.permission))
      : undefined;
    return permitted?.path || candidates[0]?.path || module.path;
  }

  getTopNavItems(hasPermission?: (perm: string) => boolean): NavItem[] {
    const items: NavItem[] = [];
    this.modules.forEach((module) => {
      if (!this.isModuleVisible(module, hasPermission)) {
        return;
      }
      const resolvedName = resolveNavLabel(module.nameKey, module.name);
      items.push({
        code: module.code,
        label: resolvedName,
        labelKey: module.nameKey,
        icon: module.icon,
        path: this.getModuleFirstPath(module, hasPermission),
        permission: module.permission,
        order: module.order,
        moduleCode: module.code,
        moduleName: resolvedName,
        showInSidebar: false,
        showInBreadcrumb: true,
        showInTabs: false,
      });
    });
    return items.sort((a, b) => (a.order || 0) - (b.order || 0));
  }

  getModuleCards(hasPermission?: (perm: string) => boolean): ModuleCardConfig[] {
    return this.getAllModules()
      .filter((m) => this.isModuleVisible(m, hasPermission))
      .map((m) => this.toModuleCard(m, hasPermission));
  }

  private toModuleCard(
    module: ModuleNavConfig,
    hasPermission?: (perm: string) => boolean
  ): ModuleCardConfig {
    const resolvedName = resolveNavLabel(module.nameKey, module.name);
    const resolvedDescription =
      module.description && module.description.includes('.')
        ? i18n.t(module.description, { defaultValue: module.description })
        : module.description;
    return {
      code: module.code,
      name: resolvedName,
      nameKey: module.nameKey,
      icon: module.icon,
      path: this.getModuleFirstPath(module, hasPermission),
      permission: module.permission,
      status: module.status || 'online',
      source: module.source,
      suite: module.suite,
      order: module.order,
      description: resolvedDescription,
    };
  }

  getSidebarNavItems(moduleCode: string, hasPermission?: (perm: string) => boolean): NavItem[] {
    const module = this.modules.get(moduleCode);
    if (!module) return [];

    return module.navItems
      .filter((item) => item.showInSidebar !== false)
      .filter((item) => !item.permission || !hasPermission || hasPermission(item.permission))
      .map((item) => this.enrichNavItem(item, module))
      .sort((a, b) => {
        const groupOrderA = a.group ? NAV_GROUPS[a.group]?.order || 0 : 0;
        const groupOrderB = b.group ? NAV_GROUPS[b.group]?.order || 0 : 0;
        if (groupOrderA !== groupOrderB) return groupOrderA - groupOrderB;
        return (a.order || 0) - (b.order || 0);
      });
  }

  getSidebarNavGrouped(
    moduleCode: string,
    hasPermission?: (perm: string) => boolean
  ): Record<NavGroup | 'other', NavItem[]> {
    const items = this.getSidebarNavItems(moduleCode, hasPermission);
    const grouped: Record<string, NavItem[]> = {};

    items.forEach((item) => {
      const group = item.group || 'other';
      if (!grouped[group]) {
        grouped[group] = [];
      }
      grouped[group].push(item);
    });

    return grouped as Record<NavGroup | 'other', NavItem[]>;
  }

  getModuleTabs(moduleCode: string, hasPermission?: (perm: string) => boolean): NavItem[] {
    const module = this.modules.get(moduleCode);
    if (!module) return [];

    return module.navItems
      .filter((item) => item.showInTabs !== false)
      .filter((item) => !item.permission || !hasPermission || hasPermission(item.permission))
      .map((item) => this.enrichNavItem(item, module))
      .sort((a, b) => (a.order || 0) - (b.order || 0));
  }

  findNavItemByPath(path: string): NavItem | undefined {
    for (const module of this.modules.values()) {
      const found = this.findInTree(path, module.navItems, module);
      if (found) return found;
    }
    return undefined;
  }

  findModuleByPath(path: string): ModuleNavConfig | undefined {
    for (const module of this.modules.values()) {
      if (path === module.path || path.startsWith(`${module.path}/`)) {
        return module;
      }
    }
    return undefined;
  }

  getNavHierarchy(path: string): NavItem[] {
    const module = this.findModuleByPath(path);
    if (!module) return [];

    const resolvedName = resolveNavLabel(module.nameKey, module.name);
    const baseItem: NavItem = {
      code: module.code,
      label: resolvedName,
      labelKey: module.nameKey,
      icon: module.icon,
      path: module.path,
      permission: module.permission,
      order: module.order,
      moduleCode: module.code,
      moduleName: resolvedName,
      showInSidebar: false,
      showInBreadcrumb: true,
      showInTabs: false,
    };

    const findInTree = (items: NavItemConfig[], currentPath: NavItem[]): NavItem[] | null => {
      for (const item of items) {
        let enriched = this.enrichNavItem(item, module);

        if (this.matchDynamicRoute(item.path, path)) {
          enriched = {
            ...enriched,
            path: this.getActualPath(item.path, path),
          };
        }

        const newPath = [...currentPath, enriched];

        if (item.path === path || this.matchDynamicRoute(item.path, path)) {
          return newPath;
        }

        if (path.startsWith(`${item.path}/`)) {
          if (item.children) {
            const found = findInTree(item.children, newPath);
            if (found) return found;
          }
          return newPath;
        }

        if (item.children) {
          const found = findInTree(item.children, currentPath);
          if (found) return found;
        }
      }
      return null;
    };

    const foundPath = findInTree(module.navItems, [baseItem]);
    return foundPath || [baseItem];
  }

  private findInTree(
    path: string,
    items: NavItemConfig[],
    module: ModuleNavConfig
  ): NavItem | undefined {
    for (const item of items) {
      if (item.path === path) {
        return this.enrichNavItem(item, module);
      }

      if (item.path.includes(':') && this.matchDynamicRoute(item.path, path)) {
        return this.enrichNavItem(item, module);
      }

      if (item.children) {
        const found = this.findInTree(path, item.children, module);
        if (found) return found;
      }
    }
    return undefined;
  }

  private matchDynamicRoute(routePath: string, currentPath: string): boolean {
    const routeSegments = routePath.split('/').filter(Boolean);
    const pathSegments = currentPath.split('/').filter(Boolean);

    if (routeSegments.length !== pathSegments.length) {
      return false;
    }

    for (let i = 0; i < routeSegments.length; i++) {
      const routeSegment = routeSegments[i];
      const pathSegment = pathSegments[i];

      if (!routeSegment.startsWith(':') && routeSegment !== pathSegment) {
        return false;
      }
    }

    return true;
  }

  private getActualPath(routePath: string, currentPath: string): string {
    const routeSegments = routePath.split('/').filter(Boolean);
    const pathSegments = currentPath.split('/').filter(Boolean);

    if (routeSegments.length !== pathSegments.length) {
      return routePath;
    }

    const actualSegments: string[] = [];
    for (let i = 0; i < routeSegments.length; i++) {
      const routeSegment = routeSegments[i];
      const pathSegment = pathSegments[i];

      if (routeSegment.startsWith(':')) {
        actualSegments.push(pathSegment);
      } else {
        actualSegments.push(routeSegment);
      }
    }

    return `/${actualSegments.join('/')}`;
  }

  private enrichNavItem(item: NavItemConfig, module: ModuleNavConfig): NavItem {
    const resolvedLabel = resolveNavLabel(item.labelKey, item.label);
    return {
      ...item,
      label: resolvedLabel,
      moduleCode: module.code,
      moduleName: resolveNavLabel(module.nameKey, module.name),
      showInSidebar: item.showInSidebar !== false,
      showInBreadcrumb: item.showInBreadcrumb !== false,
      showInTabs: item.showInTabs !== false,
    };
  }

  getNavItemsGroupedByBusinessDomain(
    hasPermission?: (perm: string) => boolean
  ): Record<string, ModuleCardConfig[]> {
    const grouped: Record<string, ModuleCardConfig[]> = {};
    const allCards = this.getModuleCards(hasPermission);

    for (const card of allCards) {
      const domain = card.suite || 'other';
      if (!grouped[domain]) {
        grouped[domain] = [];
      }
      grouped[domain].push(card);
    }

    return grouped;
  }

  getAllModuleCodes(): string[] {
    return Array.from(this.modules.keys());
  }
}

export const navigationRegistryV2 = NavigationRegistryV2.getInstance();
