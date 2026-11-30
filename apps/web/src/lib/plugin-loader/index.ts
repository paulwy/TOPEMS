export { ModuleLoader, ModuleLoadingFallback } from './ModuleLoader';
export { PluginLoader, pluginLoader } from './PluginLoader';
export type { PluginManifest } from './PluginLoader';
export {
  DynamicRouter,
  preloadRemoteModules,
  loadRemotePage,
  loadPluginFromManifest,
} from './DynamicRouter';
export { eventBus, ModuleEvents } from './eventBus';
export { useModuleLoadingStore } from '@/store/moduleLoadingStore';
export type { ModuleStatus } from '@/store/moduleLoadingStore';
export { moduleRegistry, CORE_MODULES } from './registry';
export type { ModuleConfig, ModuleRoute } from './registry';
