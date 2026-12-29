import type { ComponentType } from 'react';

import { createSafeLazy } from '../utils/createSafeLazy';

/**
 * 演示页只在开发环境存在。
 *
 * `/template-demo`（模板演示，1400+ 行、内置 mockTemplates 与 setTimeout 假加载）与
 * `/redesign-demo`（设计系统组件演示）是给开发和设计走查用的，不是业务页面：
 * 它们没有导航入口、没有真实数据源，却在此之前被无条件注册进了生产路由表
 * （只要登录后手敲 URL 就能打开一个「假数据 + 假加载」的页面）。
 *
 * 本文件是这两条路由的**唯一**声明处（门禁 scripts/ci/check-dev-only-demo-routes.mjs
 * 会拦「在别的路由文件里写字面量演示路径」）：`import.meta.env.DEV` 为 false 时
 * `DEMO_ROUTES` 是空数组，两处 `import()` 也因条件表达式被 Vite 当死代码摇掉，
 * 演示页不进生产包、不进生产路由表。
 */
const isDevOnlyDemoEnabled = import.meta.env.DEV;

const TemplateDemoPage = isDevOnlyDemoEnabled
  ? createSafeLazy(
      () => import('../components/templates/index').then((m) => ({ default: m.TemplateDemoPage })),
      { moduleName: 'TemplateDemoPage' }
    )
  : null;

const RedesignDemoPage = isDevOnlyDemoEnabled
  ? createSafeLazy(() => import('../components/ui/RedesignDemo'), {
      moduleName: 'RedesignDemoPage',
    })
  : null;

export interface DemoRoute {
  path: string;
  /** 页面组件（小写字段名以符合命名约定，使用处再提到 Page） */
  page: ComponentType;
}

export const DEMO_ROUTES: DemoRoute[] =
  TemplateDemoPage && RedesignDemoPage
    ? [
        { path: '/template-demo', page: TemplateDemoPage },
        { path: '/redesign-demo', page: RedesignDemoPage },
      ]
    : [];
