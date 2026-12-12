/**
 * TOPEMS 端口单一信源（Single Source of Truth）
 *
 * 数据来源：config/ports.env（后端 80xx + 基础设施）
 *         config/ports.env 末尾 MF_*_PORT 段（前端 Module Federation 30xx）
 *
 * 消费方：
 *  - apps/web/vite.config.ts  -> buildServiceProxies() API 代理（BACKEND_PORTS）
 *  - apps/web/src/microfrontend/config.ts -> REMOTE_MODULES 开发入口（MF_PORTS）
 *  - 任何需要动态端口的前端代码
 *
 * 注意：如需要新增端口，请修改 config/ports.env 后同步更新此文件两处
 */
export declare const BACKEND_PORTS: Record<string, number>;
export declare const MF_PORTS: Record<string, number>;
/**
 * 便捷查找：按 federation 模块名获取 MF Dev Server 端口（找不到时返回 3000）
 */
export declare function getMfPort(name: string, fallback?: number): number;
