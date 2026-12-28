import React from 'react';
import ErrorBoundary from '../ErrorBoundary';
import { NotificationProvider } from '../notification/NotificationProvider';
import { ThemeProvider } from '../ThemeProvider';
import { AuthProvider } from '../../hooks/useAuth';
import { PluginProvider } from '../../context/PluginContext';

/**
 * 应用级布局：组合全局 Provider 树
 *
 * 包裹顺序（外 → 内）：
 *   ErrorBoundary → ThemeProvider → NotificationProvider →
 *   AuthProvider → PluginProvider → children
 *
 * 2026-12-27 移除 LoadingProvider：它只提供 context、从未导出 useLoading，
 * 全仓唯一消费点就是这个文件，675 行加载 UI 永远不会被触发（骨架屏同理，
 * 见已删除的 common/SkeletonScreen.tsx）。需要整页骨架时用 SkeletonPrimitives 组合。
 *
 * 任何子节点（如 AppRoutes）均可安全调用 useAuth / usePlugin 等上下文。
 */
const AppLayout: React.FC<{ children: React.ReactNode }> = ({ children }) => (
  <ErrorBoundary>
    <ThemeProvider>
      <NotificationProvider>
        <AuthProvider>
          <PluginProvider>{children}</PluginProvider>
        </AuthProvider>
      </NotificationProvider>
    </ThemeProvider>
  </ErrorBoundary>
);

export default AppLayout;
