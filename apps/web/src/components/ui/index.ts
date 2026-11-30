/**
 * components/ui —— 设计系统组件唯一入口（2026-11-30 P2-10 收敛）。
 *
 * 原设计系统目录（组件名含 Redesign 前缀的那一层）已整体并入本目录：
 * primitives/layout/data/overlay/feedback/templates 六大类通过下方 `export *`
 * 统一导出，调用方一律从本目录入口导入，不要再引用旧路径。
 */
export * from './primitives';
export * from './layout';
export * from './data';
export * from './overlay';
export * from './feedback';
export * from './templates';

/**
 * 业务域切换用的横向 Tab 组（与 primitives/Tabs 的 Tabs 不同：
 * 导出名 TabGroup，用于顶栏/标签栏；TabItem 同名类型为避免冲突改名为 TabGroupItem，
 * 需要原类型名的调用方请直接从 '@/components/ui/Tabs' 导入）
 */
export { TabGroup } from './Tabs';
export type { TabItem as TabGroupItem } from './Tabs';
