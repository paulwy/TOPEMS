import type { TenantInstalledPlugin, Plugin } from '../../api/plugin/types';
import { pluginApi, pluginApiAggregated } from '../../api/plugin';
import { pluginAxios } from '../../api/plugin/marketplace';
import { apiLogger } from '../../utils/logger';
import { navigationRegistryV2 } from '../navigation/NavigationRegistryV2';
import { coreModuleNavConfigs } from '../navigation/modules';
import type { ModuleNavConfig, NavItemConfig, ModuleSuite } from '../navigation/types';
import i18n from '@/i18n';

type PluginStatus = 'installing' | 'installed' | 'running' | 'disabled' | 'error' | 'uninstalled';

interface PluginState {
  code: string;
  name: string;
  version: string;
  description?: string;
  category?: string;
  pluginType: 'core' | 'business';
  status: PluginStatus;
  isActive: boolean;
  licenseType?: string;
  icon?: string;
  path?: string;
  lastHeartbeat?: string;
  runtimeUrl?: string;
}

interface PluginManagerEventMap {
  pluginInstalled: [pluginCode: string];
  pluginUninstalled: [pluginCode: string];
  pluginActivated: [pluginCode: string];
  pluginDeactivated: [pluginCode: string];
  pluginStatusChanged: [pluginCode: string, status: PluginStatus];
  pluginsLoaded: [plugins: PluginState[]];
  pluginsUpdated: [plugins: PluginState[]];
  [key: string]: unknown[];
}

class TypedEventEmitter<Events extends Record<string, unknown[]>> {
  private listeners: Map<string, Set<(...args: unknown[]) => void>> = new Map();

  on<K extends keyof Events>(event: K, listener: (...args: Events[K]) => void): void {
    const key = event as string;
    if (!this.listeners.has(key)) {
      this.listeners.set(key, new Set());
    }
    this.listeners.get(key)!.add(listener as (...args: unknown[]) => void);
  }

  off<K extends keyof Events>(event: K, listener: (...args: Events[K]) => void): void {
    const key = event as string;
    this.listeners.get(key)?.delete(listener as (...args: unknown[]) => void);
  }

  emit<K extends keyof Events>(event: K, ...args: Events[K]): void {
    const key = event as string;
    this.listeners.get(key)?.forEach((listener) => {
      try {
        listener(...args);
      } catch (error) {
        apiLogger.error(`Error emitting event ${key}:`, error);
      }
    });
  }

  removeAllListeners<K extends keyof Events>(event?: K): void {
    if (event) {
      this.listeners.delete(event as string);
    } else {
      this.listeners.clear();
    }
  }
}

const CORE_MODULES = [
  'iam',
  'workflow',
  'notification',
  'doc',
  'report',
  'monitor',
  'integration',
  'ai',
  'mobile',
  'hrm',
  'finance',
  'erp',
];

const PLUGIN_ICON_MAP: Record<string, string> = {
  hrm: 'Users',
  crm: 'Users',
  pm: 'Target',
  finance: 'Building2',
  scm: 'Truck',
  qms: 'Shield',
  bi: 'BarChart3',
  mes: 'Factory',
  wms: 'Warehouse',
  pdm: 'Layers',
  srm: 'Handshake',
  lims: 'FlaskConical',
  ehs: 'Leaf',
  rs: 'FlaskRound',
  gis: 'Map',
  portal: 'LayoutDashboard',
  asset: 'Package',
  oa: 'FileText',
  im: 'MessageSquare',
  admin: 'Settings',
  plugin: 'Puzzle',
};

const CACHE_KEY = 'topems_plugins_cache';
const CACHE_TTL = 5 * 60 * 1000;

interface PluginCache {
  plugins: PluginState[];
  timestamp: number;
}

export class PluginManager {
  private static instance: PluginManager;
  private plugins: Map<string, PluginState> = new Map();
  private isInitialized = false;
  private initializationPromise: Promise<void> | null = null;
  public readonly emitter: TypedEventEmitter<PluginManagerEventMap>;
  private navigationConfigCache: Map<string, NavItemConfig[]> = new Map();
  private navConfigLastFetch: number = 0;
  private readonly NAV_CONFIG_TTL = 5 * 60 * 1000; // 5分钟缓存
  // F-32: 服务端导航配置带版本号（内容签名）持久化，刷新页面不清空缓存；
  // 签名变化即视为配置变更，立刻失效并重建导航，避免“菜单点进去和页面不一致”。
  private static readonly NAV_CONFIG_STORAGE_KEY = 'topems:plugin:navigation-config:v1';
  private navConfigSignature = '';
  // N5: 后端尚未提供 /api/plugin/navigation-config 路由，首访 404 后禁用该请求，
  // 避免每个模块同步时重复发起恒 404 请求并刷控制台；走本地硬编码 fallback。
  private navConfigEndpointAvailable = true;
  // inflight 去重：首个请求返回前复用同一 Promise，避免并发挂载 / 多菜单条目重复拉取
  private navConfigFetchPromise: Promise<void> | null = null;

  private constructor() {
    this.emitter = new TypedEventEmitter();
    this.initCoreModules();
    this.loadFromCache();
  }

  static getInstance(): PluginManager {
    if (!PluginManager.instance) {
      PluginManager.instance = new PluginManager();
    }
    return PluginManager.instance;
  }

  private initCoreModules(): void {
    CORE_MODULES.forEach((code) => {
      const pluginType = 'core';
      const nameKey = this.getPluginNameKey(code);
      const name = i18n.t(nameKey);
      this.plugins.set(code, {
        code,
        name,
        version: '1.0.0',
        description: `${name}${i18n.t('shared.plugin_manager.k0')}`,
        pluginType,
        status: 'running',
        isActive: true,
        icon: PLUGIN_ICON_MAP[code] || 'Settings',
        path: `/${code}`,
      });
    });
  }

  /** Re-translate plugin names after i18n resources are loaded */
  refreshPluginNames(): void {
    for (const [code, state] of this.plugins.entries()) {
      const nameKey = this.getPluginNameKey(code);
      const name = i18n.t(nameKey);
      this.plugins.set(code, {
        ...state,
        name,
        description: `${name}${i18n.t('shared.plugin_manager.k0')}`,
      });
    }
    this.emitter.emit('pluginsUpdated', Array.from(this.plugins.values()));
  }

  private getPluginNameKey(code: string): string {
    const keys: Record<string, string> = {
      iam: 'shared.plugin_manager.k0',
      workflow: 'shared.plugin_manager.k1',
      notification: 'shared.plugin_manager.k2',
      doc: 'shared.plugin_manager.k3',
      report: 'shared.plugin_manager.k4',
      monitor: 'shared.plugin_manager.k5',
      integration: 'shared.plugin_manager.k6',
      ai: 'shared.plugin_manager.ai_1',
      mobile: 'shared.plugin_manager.k7',
      hrm: 'shared.plugin_manager.k8',
      finance: 'shared.plugin_manager.k9',
      crm: 'shared.plugin_manager.k10',
      pm: 'shared.plugin_manager.k11',
      scm: 'shared.plugin_manager.k12',
      qms: 'shared.plugin_manager.k13',
      bi: 'shared.plugin_manager.k14',
      mes: 'shared.plugin_manager.k15',
      wms: 'shared.plugin_manager.k16',
      pdm: 'shared.plugin_manager.k17',
      srm: 'shared.plugin_manager.k18',
      lims: 'shared.plugin_manager.k19',
      ehs: 'shared.plugin_manager.k20',
      rs: 'shared.plugin_manager.k21',
      gis: 'shared.plugin_manager.k22',
      portal: 'shared.plugin_manager.k23',
      erp: '',
      asset: 'shared.plugin_manager.k24',
      oa: 'shared.plugin_manager.k25',
      im: 'shared.plugin_manager.k26',
      admin: 'shared.plugin_manager.k27',
      plugin: 'shared.plugin_manager.k29',
    };
    return keys[code] || '';
  }

  async initialize(): Promise<void> {
    if (this.isInitialized) {
      return;
    }

    if (this.initializationPromise) {
      return this.initializationPromise;
    }

    this.initializationPromise = this.loadPluginsFromServer();
    await this.initializationPromise;
    this.isInitialized = true;
  }

  private async loadPluginsFromServer(): Promise<void> {
    try {
      apiLogger.info('[PluginManager] Loading plugins from server...');
      const response = await pluginApi.listInstalled();

      if (response && response.data) {
        const installedPlugins = response.data as TenantInstalledPlugin[];
        this.processInstalledPlugins(installedPlugins);
        this.emitter.emit('pluginsLoaded', this.getAllPlugins());
        await this.syncNavigationRegistry();
      }
    } catch (error) {
      apiLogger.error('[PluginManager] Failed to load plugins from server:', error);
    }
  }

  private processInstalledPlugins(plugins: TenantInstalledPlugin[]): void {
    plugins.forEach((plugin) => {
      const status = plugin.isactive ? 'running' : 'disabled';

      this.plugins.set(plugin.plugin_code, {
        code: plugin.plugin_code,
        name: plugin.plugin_name,
        version: plugin.installed_version || plugin.plugin_version || '1.0.0',
        description: plugin.plugin_description,
        category: plugin.plugin_category,
        pluginType: CORE_MODULES.includes(plugin.plugin_code) ? 'core' : 'business',
        status,
        isActive: plugin.isactive,
        licenseType: plugin.license_type,
        icon: PLUGIN_ICON_MAP[plugin.plugin_code] || 'Settings',
        path: `/${plugin.plugin_code}`,
        lastHeartbeat: plugin.last_heartbeat,
        runtimeUrl: plugin.runtime_url,
      });
    });
    this.saveToCache();
  }

  async refreshPlugins(): Promise<void> {
    try {
      apiLogger.info('[PluginManager] Refreshing plugins...');
      const response = await pluginApi.listInstalled();

      if (response && response.data) {
        const installedPlugins = response.data as TenantInstalledPlugin[];
        const previousPlugins = new Map(this.plugins);

        this.processInstalledPlugins(installedPlugins);

        const updatedPlugins = this.getAllPlugins();
        this.emitter.emit('pluginsUpdated', updatedPlugins);

        this.detectChanges(previousPlugins);
        // B-5：轮询（默认 30s）刷新插件清单时，仅在插件集增删/启停确实变化后才
        // 失效并强拉导航配置；清单未变则复用 5 分钟 TTL 缓存与 inflight 去重，
        // 避免每轮轮询都 force 绕过缓存重复 GET /navigation-config。
        const navChanged = this.pluginSetChanged(previousPlugins);
        if (navChanged) {
          this.invalidateNavigationConfig('plugins-refreshed');
          await this.fetchNavigationConfig(true);
        } else {
          await this.fetchNavigationConfig();
        }
        await this.syncNavigationRegistry();
      }
    } catch (error) {
      apiLogger.error('[PluginManager] Failed to refresh plugins:', error);
    }
  }

  /** 比较刷新前后插件集是否存在增删或启停状态变化。 */
  private pluginSetChanged(previous: Map<string, PluginState>): boolean {
    if (previous.size !== this.plugins.size) return true;
    for (const [code, prev] of previous) {
      const cur = this.plugins.get(code);
      if (!cur || cur.status !== prev.status) return true;
    }
    return false;
  }

  private detectChanges(previousPlugins: Map<string, PluginState>): void {
    this.plugins.forEach((current, code) => {
      const previous = previousPlugins.get(code);
      if (!previous) {
        this.emitter.emit('pluginInstalled', code);
      } else if (previous.status !== current.status) {
        this.emitter.emit('pluginStatusChanged', code, current.status);
        if (current.status === 'running' && previous.status !== 'running') {
          this.emitter.emit('pluginActivated', code);
        } else if (current.status === 'disabled' && previous.status !== 'disabled') {
          this.emitter.emit('pluginDeactivated', code);
        }
      }
    });

    previousPlugins.forEach((_, code) => {
      if (!this.plugins.has(code)) {
        this.emitter.emit('pluginUninstalled', code);
      }
    });
  }

  async installPlugin(pluginCode: string): Promise<PluginState | null> {
    try {
      apiLogger.info(`[PluginManager] Installing plugin: ${pluginCode}`);

      this.plugins.set(pluginCode, {
        code: pluginCode,
        name: i18n.t(this.getPluginNameKey(pluginCode)),
        version: '1.0.0',
        pluginType: CORE_MODULES.includes(pluginCode) ? 'core' : 'business',
        status: 'installing',
        isActive: false,
        icon: PLUGIN_ICON_MAP[pluginCode] || 'Settings',
        path: `/${pluginCode}`,
      });

      const response = await pluginApi.install(pluginCode);

      if (response && response.data) {
        const tenantPlugin = response.data as TenantInstalledPlugin;
        this.plugins.set(pluginCode, {
          code: pluginCode,
          name: tenantPlugin.plugin_name || i18n.t(this.getPluginNameKey(pluginCode)),
          version: tenantPlugin.installed_version || '1.0.0',
          description: tenantPlugin.plugin_description,
          pluginType: CORE_MODULES.includes(pluginCode) ? 'core' : 'business',
          status: 'running',
          isActive: true,
          licenseType: tenantPlugin.license_type,
          icon: PLUGIN_ICON_MAP[pluginCode] || 'Settings',
          path: `/${pluginCode}`,
        });

        this.emitter.emit('pluginInstalled', pluginCode);
        this.emitter.emit('pluginActivated', pluginCode);
        this.emitter.emit('pluginStatusChanged', pluginCode, 'running');

        await this.syncNavigationRegistry();
        return this.plugins.get(pluginCode) || null;
      }

      return null;
    } catch (error) {
      apiLogger.error(`[PluginManager] Failed to install plugin ${pluginCode}:`, error);
      this.plugins.set(pluginCode, {
        ...(this.plugins.get(pluginCode) || {
          code: pluginCode,
          name: i18n.t(this.getPluginNameKey(pluginCode)),
          version: '1.0.0',
          pluginType: CORE_MODULES.includes(pluginCode) ? 'core' : 'business',
          status: 'error',
          isActive: false,
          icon: PLUGIN_ICON_MAP[pluginCode] || 'Settings',
          path: `/${pluginCode}`,
        }),
        status: 'error',
      });
      this.emitter.emit('pluginStatusChanged', pluginCode, 'error');
      return null;
    }
  }

  async uninstallPlugin(
    pluginCode: string,
    tier: 'disable' | 'uninstall' | 'delete' = 'disable'
  ): Promise<boolean> {
    try {
      apiLogger.info(`[PluginManager] Uninstalling plugin: ${pluginCode} (tier: ${tier})`);

      const plugin = this.plugins.get(pluginCode);
      if (!plugin) {
        return false;
      }

      if (plugin.pluginType === 'core') {
        if (tier === 'delete') {
          apiLogger.warn(`[PluginManager] Cannot delete core plugin: ${pluginCode}`);
          return false;
        }
        this.plugins.set(pluginCode, { ...plugin, status: 'disabled', isActive: false });
        this.emitter.emit('pluginDeactivated', pluginCode);
        this.emitter.emit('pluginStatusChanged', pluginCode, 'disabled');
      } else {
        await pluginApi.uninstall(pluginCode);
        this.plugins.delete(pluginCode);
        this.emitter.emit('pluginUninstalled', pluginCode);
      }

      await this.syncNavigationRegistry();
      return true;
    } catch (error) {
      apiLogger.error(`[PluginManager] Failed to uninstall plugin ${pluginCode}:`, error);
      return false;
    }
  }

  async enablePlugin(pluginCode: string): Promise<boolean> {
    try {
      apiLogger.info(`[PluginManager] Enabling plugin: ${pluginCode}`);

      const plugin = this.plugins.get(pluginCode);
      if (!plugin) {
        return false;
      }

      await pluginApi.enable(pluginCode);

      this.plugins.set(pluginCode, { ...plugin, status: 'running', isActive: true });
      this.emitter.emit('pluginActivated', pluginCode);
      this.emitter.emit('pluginStatusChanged', pluginCode, 'running');

      await this.syncNavigationRegistry();
      return true;
    } catch (error) {
      apiLogger.error(`[PluginManager] Failed to enable plugin ${pluginCode}:`, error);
      return false;
    }
  }

  async disablePlugin(pluginCode: string): Promise<boolean> {
    try {
      apiLogger.info(`[PluginManager] Disabling plugin: ${pluginCode}`);

      const plugin = this.plugins.get(pluginCode);
      if (!plugin) {
        return false;
      }

      await pluginApi.disable(pluginCode);

      this.plugins.set(pluginCode, { ...plugin, status: 'disabled', isActive: false });
      this.emitter.emit('pluginDeactivated', pluginCode);
      this.emitter.emit('pluginStatusChanged', pluginCode, 'disabled');

      await this.syncNavigationRegistry();
      return true;
    } catch (error) {
      apiLogger.error(`[PluginManager] Failed to disable plugin ${pluginCode}:`, error);
      return false;
    }
  }

  getPlugin(pluginCode: string): PluginState | undefined {
    return this.plugins.get(pluginCode);
  }

  getAllPlugins(): PluginState[] {
    return Array.from(this.plugins.values()).sort((a, b) => {
      if (a.pluginType !== b.pluginType) {
        return a.pluginType === 'core' ? -1 : 1;
      }
      return a.name.localeCompare(b.name);
    });
  }

  getActivePlugins(): PluginState[] {
    return this.getAllPlugins().filter((p) => p.isActive && p.status === 'running');
  }

  getCorePlugins(): PluginState[] {
    return this.getAllPlugins().filter((p) => p.pluginType === 'core');
  }

  getBusinessPlugins(): PluginState[] {
    return this.getAllPlugins().filter((p) => p.pluginType === 'business');
  }

  isPluginActive(pluginCode: string): boolean {
    return this.plugins.get(pluginCode)?.isActive ?? false;
  }

  isPluginInstalled(pluginCode: string): boolean {
    return this.plugins.has(pluginCode);
  }

  private async syncNavigationRegistry(): Promise<void> {
    // B-5：注册表同步不强制绕过导航缓存；首次缓存为空时会自然拉取，
    // 后续走 TTL/inflight 复用。插件集真正变化时由 refreshPlugins 先 invalidate + force。
    await this.fetchNavigationConfig();

    // MONO 内建模式：全部内建模块（含 source='plugin' 的专业模块，如 bi/crm/finance）
    // 已由 lib/navigation/index.ts 统一注册进 navigationRegistryV2。插件市场模式下
    // pluginApi.listInstalled 返回的才是“真正安装的插件”，listInstalled 为空（插件市场
    // 暂未上线）时，不能把内建模块误判为“未安装”而注销——否则 /bi/data-analysis 等
    // 页面级路径无法命中注册表，面包屑落入 URL 段 fallback 输出英文 PascalCase。
    const builtInCodes = new Set(coreModuleNavConfigs.map((config) => config.code));

    const activePlugins = this.getActivePlugins();
    const registeredModules = navigationRegistryV2.getAllModuleCodes();

    for (const plugin of activePlugins) {
      if (!registeredModules.includes(plugin.code)) {
        await this.registerPluginInNavigation(plugin);
      }
    }

    registeredModules.forEach((moduleCode) => {
      if (builtInCodes.has(moduleCode)) return;
      if (!this.isPluginActive(moduleCode)) {
        navigationRegistryV2.unregisterModule(moduleCode);
      }
    });

    apiLogger.info('[PluginManager] Navigation registry synchronized');
  }

  private async registerPluginInNavigation(plugin: PluginState): Promise<void> {
    const navItems = await this.generateNavItems(plugin.code);

    const config: ModuleNavConfig = {
      code: plugin.code,
      name: plugin.name,
      icon: plugin.icon || 'Settings',
      path: plugin.path || `/${plugin.code}`,
      source: plugin.pluginType === 'core' ? 'core' : 'plugin',
      suite: this.getSuiteForPlugin(plugin.code) as ModuleSuite | undefined,
      status: 'online',
      order: this.getModuleOrder(plugin.code),
      description: plugin.description,
      navItems,
    };

    navigationRegistryV2.registerModule(config);
    apiLogger.info(`[PluginManager] Registered module: ${plugin.code}`);
  }

  /** F-32：导航配置内容签名，模块或 path 任一变化都会得到不同值 */
  private static computeNavSignature(
    modules: Array<{ code?: string; navigation?: NavItemConfig[] }>
  ): string {
    const seed = modules
      .map(
        (m) =>
          `${m.code || ''}:${(m.navigation || []).map((n) => `${n.code}>${n.path || ''}`).join('|')}`
      )
      .sort()
      .join('||');
    let hash = 0;
    for (let i = 0; i < seed.length; i += 1) {
      hash = (hash * 31 + seed.charCodeAt(i)) % 0xffffffff;
    }
    return `v1-${hash.toString(36)}-${seed.length}`;
  }

  /** F-32：从 localStorage 恢复导航配置（刷新页面不再白跑一次请求，签名仍按 TTL 校验） */
  private hydrateNavConfigFromStorage(): void {
    try {
      const raw = localStorage.getItem(PluginManager.NAV_CONFIG_STORAGE_KEY);
      if (!raw) return;
      const parsed = JSON.parse(raw) as {
        fetchedAt?: number;
        signature?: string;
        modules?: Array<[string, NavItemConfig[]]>;
      };
      if (!parsed?.fetchedAt || !Array.isArray(parsed?.modules)) return;
      if (Date.now() - parsed.fetchedAt >= this.NAV_CONFIG_TTL) return;
      this.navigationConfigCache.clear();
      parsed.modules.forEach(([code, items]) => {
        if (code && Array.isArray(items) && items.length > 0) {
          this.navigationConfigCache.set(code, items);
        }
      });
      this.navConfigLastFetch = parsed.fetchedAt;
      this.navConfigSignature = parsed.signature || '';
    } catch (error) {
      apiLogger.debug('[PluginManager] hydrate navigation config failed, ignoring cache', error);
    }
  }

  private persistNavConfigToStorage(): void {
    try {
      localStorage.setItem(
        PluginManager.NAV_CONFIG_STORAGE_KEY,
        JSON.stringify({
          fetchedAt: this.navConfigLastFetch,
          signature: this.navConfigSignature,
          modules: Array.from(this.navigationConfigCache.entries()),
        })
      );
    } catch (error) {
      apiLogger.debug('[PluginManager] persist navigation config failed, ignored', error);
    }
  }

  /**
   * F-32：手动失效导航配置缓存（插件安装/卸载、租户切换、后端配置发布后调用）。
   * 清内存 + 清持久化，下次 getNavigation 会重新拉取。
   */
  public invalidateNavigationConfig(reason = 'manual'): void {
    this.navigationConfigCache.clear();
    this.navConfigLastFetch = 0;
    this.navConfigSignature = '';
    try {
      localStorage.removeItem(PluginManager.NAV_CONFIG_STORAGE_KEY);
    } catch {
      // localStorage 不可用时忽略
    }
    apiLogger.info('[PluginManager] navigation config cache invalidated:', reason);
  }

  /**
   * 从后端获取所有插件的导航配置
   * @param force 是否强制刷新，忽略缓存
   */
  async fetchNavigationConfig(force = false): Promise<void> {
    if (!force && this.navigationConfigCache.size === 0) {
      this.hydrateNavConfigFromStorage();
    }

    if (
      !force &&
      Date.now() - this.navConfigLastFetch < this.NAV_CONFIG_TTL &&
      this.navigationConfigCache.size > 0
    ) {
      return;
    }

    if (!this.navConfigEndpointAvailable) {
      // N5: 已知后端未实现该端点（首访 404），直接走本地 fallback，不再发请求
      return;
    }

    // inflight 去重：首个请求返回前复用同一 Promise，避免并发挂载 / 多菜单条目重复发起 GET
    if (!force && this.navConfigFetchPromise) {
      return this.navConfigFetchPromise;
    }

    const run = async (): Promise<void> => {
      try {
        // 必须用带认证拦截器的 pluginAxios（fetch 无 Authorization 头会 401）
        // P0/A2：pluginAxios 已是 apiClient.pluginRegistry（baseURL=/api/plugin），
        // 因此这里写相对路径；共享客户端 returnData:true，返回的即响应体，不再取 .data
        const result = await pluginAxios.get('/navigation-config');

        if (result?.success && result?.data?.modules) {
          const nextSignature = PluginManager.computeNavSignature(result.data.modules);
          const configChanged =
            !!this.navConfigSignature && this.navConfigSignature !== nextSignature;

          this.navigationConfigCache.clear();

          for (const module of result.data.modules) {
            if (module.navigation && Array.isArray(module.navigation)) {
              this.navigationConfigCache.set(module.code, module.navigation);
            }
          }

          this.navConfigLastFetch = Date.now();
          this.navConfigSignature = nextSignature;
          this.persistNavConfigToStorage();
          apiLogger.info(
            '[PluginManager] Navigation config fetched from server:',
            this.navigationConfigCache.size,
            'modules',
            configChanged
              ? `(signature changed -> ${nextSignature})`
              : `(signature ${nextSignature})`
          );
        }
      } catch (error) {
        const err = error as { response?: { status?: number } };
        if (err?.response?.status === 404) {
          // N5: 端点不存在，禁用后续请求并静默降级到本地硬编码导航，避免恒 404 控制台噪音
          this.navConfigEndpointAvailable = false;
          apiLogger.debug(
            '[PluginManager] navigation-config endpoint unavailable (404), using local fallback'
          );
          return;
        }
        apiLogger.warn('[PluginManager] Failed to fetch navigation config, using fallback:', error);
      }
    };

    const promise = run().finally(() => {
      this.navConfigFetchPromise = null;
    });
    if (!force) {
      this.navConfigFetchPromise = promise;
    }
    return promise;
  }

  private async generateNavItems(pluginCode: string): Promise<NavItemConfig[]> {
    // 1. 优先从后端配置获取
    await this.fetchNavigationConfig();
    const cached = this.navigationConfigCache.get(pluginCode);
    if (cached && cached.length > 0) {
      return cached;
    }

    // 2. 回退到硬编码配置（保留现有的 navItemMap 作为 fallback）
    const navItemMap: Record<string, NavItemConfig[]> = {
      hrm: [
        {
          code: 'hrm-employees',
          label: i18n.t('shared.plugin_manager.k30'),
          path: '/hrm/employees',
          icon: 'Users',
          order: 10,
          group: 'business',
        },
        {
          code: 'hrm-departments',
          label: i18n.t('shared.plugin_manager.k31'),
          path: '/hrm/departments',
          icon: 'Building2',
          order: 20,
          group: 'business',
        },
        {
          code: 'hrm-attendance',
          label: i18n.t('shared.plugin_manager.k32'),
          path: '/hrm/attendance',
          icon: 'Calendar',
          order: 30,
          group: 'process',
        },
        {
          code: 'hrm-recruitment',
          label: i18n.t('shared.plugin_manager.k33'),
          path: '/hrm/recruitment',
          icon: 'Users',
          order: 40,
          group: 'business',
        },
        {
          code: 'hrm-settings',
          label: i18n.t('shared.plugin_manager.k34'),
          path: '/hrm/settings',
          icon: 'Settings',
          order: 50,
          group: 'setting',
        },
      ],
      crm: [
        {
          code: 'crm-customers',
          label: i18n.t('shared.plugin_manager.k35'),
          path: '/crm/customers',
          icon: 'Users',
          order: 10,
          group: 'business',
        },
        {
          code: 'crm-leads',
          label: i18n.t('shared.plugin_manager.k36'),
          path: '/crm/leads',
          icon: 'Target',
          order: 20,
          group: 'business',
        },
        {
          code: 'crm-opportunities',
          label: i18n.t('shared.plugin_manager.k37'),
          path: '/crm/opportunities',
          icon: 'TrendingUp',
          order: 30,
          group: 'business',
        },
        {
          code: 'crm-contacts',
          label: i18n.t('shared.plugin_manager.k38'),
          path: '/crm/contacts',
          icon: 'User',
          order: 40,
          group: 'business',
        },
      ],
      pm: [
        {
          code: 'pm-projects',
          label: i18n.t('shared.plugin_manager.k39'),
          path: '/pm/projects',
          icon: 'FolderKanban',
          order: 10,
          group: 'business',
        },
        {
          code: 'pm-tasks',
          label: i18n.t('shared.plugin_manager.k40'),
          path: '/pm/tasks',
          icon: 'CheckSquare',
          order: 20,
          group: 'business',
        },
        {
          code: 'pm-timelines',
          label: i18n.t('shared.plugin_manager.k41'),
          path: '/pm/timelines',
          icon: 'Calendar',
          order: 30,
          group: 'business',
        },
      ],
      mes: [
        {
          code: 'mes-orders',
          label: i18n.t('shared.plugin_manager.k42'),
          path: '/mes/orders',
          icon: 'ClipboardList',
          order: 10,
          group: 'business',
        },
        {
          code: 'mes-workstations',
          label: i18n.t('shared.plugin_manager.k43'),
          path: '/mes/workstations',
          icon: 'Factory',
          order: 20,
          group: 'business',
        },
        {
          code: 'mes-equipment',
          label: i18n.t('shared.plugin_manager.k44'),
          path: '/mes/equipment',
          icon: 'Wrench',
          order: 30,
          group: 'business',
        },
      ],
      wms: [
        {
          code: 'wms-inventory',
          label: i18n.t('shared.plugin_manager.k45'),
          path: '/wms/inventory',
          icon: 'Warehouse',
          order: 10,
          group: 'business',
        },
        {
          code: 'wms-inbound',
          label: i18n.t('shared.plugin_manager.k46'),
          path: '/wms/inbound',
          icon: 'ArrowDownCircle',
          order: 20,
          group: 'business',
        },
        {
          code: 'wms-outbound',
          label: i18n.t('shared.plugin_manager.k47'),
          path: '/wms/outbound',
          icon: 'ArrowUpCircle',
          order: 30,
          group: 'business',
        },
      ],
      qms: [
        {
          code: 'qms-inspections',
          label: i18n.t('shared.plugin_manager.k48'),
          path: '/qms/inspections',
          icon: 'CheckCircle',
          order: 10,
          group: 'business',
        },
        {
          code: 'qms-spc',
          label: i18n.t('shared.plugin_manager.k49'),
          path: '/qms/spc',
          icon: 'Activity',
          order: 20,
          group: 'analytics',
        },
        {
          code: 'qms-fmea',
          label: i18n.t('shared.plugin_manager.fmea_2'),
          path: '/qms/fmea',
          icon: 'AlertTriangle',
          order: 30,
          group: 'business',
        },
      ],
      erp: [
        {
          code: 'erp-finance',
          label: i18n.t('shared.plugin_manager.k50'),
          path: '/erp/finance',
          icon: 'DollarSign',
          order: 10,
          group: 'business',
        },
        {
          code: 'erp-assets',
          label: i18n.t('shared.plugin_manager.k51'),
          path: '/erp/assets',
          icon: 'Package',
          order: 20,
          group: 'business',
        },
        {
          code: 'erp-sales',
          label: i18n.t('shared.plugin_manager.k52'),
          path: '/erp/sales',
          icon: 'ShoppingCart',
          order: 30,
          group: 'business',
        },
      ],
      scm: [
        {
          code: 'scm-purchase',
          label: i18n.t('shared.plugin_manager.k53'),
          path: '/scm/purchase',
          icon: 'ShoppingBag',
          order: 10,
          group: 'business',
        },
        {
          code: 'scm-suppliers',
          label: i18n.t('shared.plugin_manager.k54'),
          path: '/scm/suppliers',
          icon: 'Handshake',
          order: 20,
          group: 'business',
        },
        {
          code: 'scm-mrp',
          label: i18n.t('shared.plugin_manager.k55'),
          path: '/scm/mrp',
          icon: 'Layers',
          order: 30,
          group: 'business',
        },
      ],
    };

    return (
      navItemMap[pluginCode] || [
        {
          code: `${pluginCode}-overview`,
          label: i18n.t('shared.plugin_manager.k56'),
          path: `/${pluginCode}`,
          icon: PLUGIN_ICON_MAP[pluginCode] || 'LayoutDashboard',
          order: 10,
          group: 'overview',
        },
      ]
    );
  }

  private getSuiteForPlugin(pluginCode: string): string | undefined {
    const suiteMap: Record<string, string> = {
      hrm: 'hr',
      finance: 'finance',
      mes: 'manufacturing',
      pdm: 'manufacturing',
      wms: 'manufacturing',
      qms: 'quality',
      lims: 'quality',
      ehs: 'quality',
      scm: 'supply',
      srm: 'supply',
      crm: 'crm',
      bi: 'crm',
      pm: 'project',
      rs: 'project',
      gis: 'gis',
    };
    return suiteMap[pluginCode];
  }

  private getModuleOrder(pluginCode: string): number {
    const orderMap: Record<string, number> = {
      iam: 1,
      workflow: 2,
      hrm: 10,
      crm: 11,
      pm: 12,
      erp: 13,
      finance: 14,
      mes: 20,
      wms: 21,
      pdm: 22,
      qms: 30,
      lims: 31,
      ehs: 32,
      scm: 40,
      srm: 41,
      rs: 50,
      bi: 60,
      gis: 70,
      mobile: 80,
      portal: 81,
      report: 90,
      monitor: 91,
      integration: 92,
      notification: 93,
      doc: 94,
      ai: 95,
      admin: 99,
      plugin: 100,
    };
    return orderMap[pluginCode] || 50;
  }

  async getAvailablePlugins(): Promise<Plugin[] | null> {
    try {
      const response = await pluginApiAggregated.listMarketplace();
      return response?.data || null;
    } catch (error) {
      apiLogger.error('[PluginManager] Failed to get available plugins:', error);
      return null;
    }
  }

  async getPluginDetails(
    pluginCode: string
  ): Promise<{ plugin: Plugin; permissions: unknown[] } | null> {
    try {
      const response = await pluginApi.getDetails(pluginCode);
      return response?.data || null;
    } catch (error) {
      apiLogger.error(`[PluginManager] Failed to get details for plugin ${pluginCode}:`, error);
      return null;
    }
  }

  async upgradePlugin(pluginCode: string, version?: string): Promise<boolean> {
    try {
      await pluginApi.upgrade(pluginCode, version);
      await this.refreshPlugins();
      return true;
    } catch (error) {
      apiLogger.error(`[PluginManager] Failed to upgrade plugin ${pluginCode}:`, error);
      return false;
    }
  }

  dispose(): void {
    this.emitter.removeAllListeners();
    this.plugins.clear();
    this.isInitialized = false;
    this.initializationPromise = null;
    this.clearCache();
    PluginManager.instance = null as unknown as PluginManager;
  }

  private loadFromCache(): void {
    try {
      const cached = localStorage.getItem(CACHE_KEY);
      if (cached) {
        const cache: PluginCache = JSON.parse(cached);
        if (Date.now() - cache.timestamp < CACHE_TTL) {
          cache.plugins.forEach((plugin) => {
            this.plugins.set(plugin.code, plugin);
          });
          apiLogger.info('[PluginManager] Loaded plugins from cache');
        } else {
          localStorage.removeItem(CACHE_KEY);
        }
      }
    } catch (error) {
      apiLogger.error('[PluginManager] Failed to load plugins from cache:', error);
    }
  }

  private saveToCache(): void {
    try {
      const cache: PluginCache = {
        plugins: this.getAllPlugins(),
        timestamp: Date.now(),
      };
      localStorage.setItem(CACHE_KEY, JSON.stringify(cache));
      apiLogger.info('[PluginManager] Saved plugins to cache');
    } catch (error) {
      apiLogger.error('[PluginManager] Failed to save plugins to cache:', error);
    }
  }

  private clearCache(): void {
    try {
      localStorage.removeItem(CACHE_KEY);
    } catch (error) {
      apiLogger.error('[PluginManager] Failed to clear plugins cache:', error);
    }
  }

  getCacheAge(): number {
    try {
      const cached = localStorage.getItem(CACHE_KEY);
      if (cached) {
        const cache: PluginCache = JSON.parse(cached);
        return Date.now() - cache.timestamp;
      }
    } catch (error) {
      apiLogger.error('[PluginManager] Failed to get cache age:', error);
    }
    return -1;
  }

  useCachedPlugins(): boolean {
    return this.getCacheAge() >= 0 && this.getCacheAge() < CACHE_TTL;
  }
}

export const pluginManager = PluginManager.getInstance();
