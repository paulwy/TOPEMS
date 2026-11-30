/**
 * 尺寸 token 兼容层。
 *
 * 唯一源码在 `packages/tokens/src/tokens.ts` 的 `designTokens.size`；
 * 本文件只做转发，勿在此新增取值（P2-11：设计源 4 → 1）。
 */
import { semanticTokens } from '@topems/tokens';

// 注：尺寸类 token 在 semanticTokens 命名空间（designTokens 只放基础色/间距/圆角）
export const sizeTokens = semanticTokens.size;
