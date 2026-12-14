/**
 * chunk 加载失败自动强刷单测
 *
 * 背景：发布换版会覆盖 /assets，浏览器里跑着上一版页面的会话再懒加载旧 chunk 就 404
 * （2026-12-13 生产 /oa/vehicles、/oa/meetings 实测），重试无意义，只能整页刷新换新版资源图。
 * 这里覆盖错误文案识别与「同一模块只刷一次」的冷却控制。
 */
import { describe, it, expect, vi, beforeEach, afterEach } from 'vitest';
import { isChunkLoadError, reloadOnceForChunkError } from '@/routes/utils';
import { deriveChunkIdentity } from '@/utils/chunkReload';

const CHUNK_RELOAD_KEY_PREFIX = 'topems:chunk-reload:';

describe('isChunkLoadError', () => {
  it('识别各浏览器/打包器的 chunk 加载失败文案', () => {
    expect(
      isChunkLoadError(
        new TypeError('Failed to fetch dynamically imported module: /assets/a-B1.js')
      )
    ).toBe(true);
    expect(isChunkLoadError(new Error('error loading dynamically imported module'))).toBe(true);
    expect(isChunkLoadError(new Error('Importing a module script failed.'))).toBe(true);
    expect(isChunkLoadError(new Error('Loading chunk 42 failed.'))).toBe(true);
    expect(isChunkLoadError({ message: 'ChunkLoadError: Loading chunk vendor failed' })).toBe(true);
  });

  it('普通业务异常不误判', () => {
    expect(isChunkLoadError(new Error('Request failed with status code 500'))).toBe(false);
    expect(isChunkLoadError(new Error('新能源车辆不存在'))).toBe(false);
    expect(isChunkLoadError(undefined)).toBe(false);
    expect(isChunkLoadError(null)).toBe(false);
  });
});

describe('reloadOnceForChunkError', () => {
  beforeEach(() => {
    window.sessionStorage.clear();
  });

  afterEach(() => {
    window.sessionStorage.clear();
  });

  it('首次失败触发一次整页刷新', () => {
    const reload = vi.fn();
    expect(reloadOnceForChunkError('VehicleManagementPage', reload)).toBe(true);
    expect(reload).toHaveBeenCalledTimes(1);
  });

  it('冷却期内同一模块不重复刷新', () => {
    const reload = vi.fn();
    expect(reloadOnceForChunkError('MeetingManagementPage', reload)).toBe(true);
    expect(reloadOnceForChunkError('MeetingManagementPage', reload)).toBe(false);
    expect(reload).toHaveBeenCalledTimes(1);
  });

  it('不同模块各自独立计数', () => {
    const reload = vi.fn();
    expect(reloadOnceForChunkError('AnnouncementPage', reload)).toBe(true);
    expect(reloadOnceForChunkError('DocumentPage', reload)).toBe(true);
    expect(reload).toHaveBeenCalledTimes(2);
  });

  it('加载成功清掉标记后，下一个版本还能再救一次', () => {
    const reload = vi.fn();
    expect(reloadOnceForChunkError('FaqPage', reload)).toBe(true);
    window.sessionStorage.removeItem(`${CHUNK_RELOAD_KEY_PREFIX}FaqPage`);
    expect(reloadOnceForChunkError('FaqPage', reload)).toBe(true);
    expect(reload).toHaveBeenCalledTimes(2);
  });
});

describe('deriveChunkIdentity', () => {
  it('从 Chrome/Firefox 错误文案的 chunk URL 取文件名并去掉内容 hash', () => {
    expect(
      deriveChunkIdentity(
        new Error('Failed to fetch dynamically imported module: /assets/VehiclePage-B1a2b3c4.js')
      )
    ).toBe('VehiclePage.js');
    expect(
      deriveChunkIdentity(
        'error loading dynamically imported module: https://h/assets/MeetingPage-c0ffee12.css'
      )
    ).toBe('MeetingPage.css');
  });

  it('webpack 数字 chunk id 退化为 chunk:N', () => {
    expect(deriveChunkIdentity(new Error('Loading chunk 42 failed.'))).toBe('chunk:42');
  });

  it('没有可用标识时返回 undefined（交给调用方归到 unknown 桶）', () => {
    expect(deriveChunkIdentity(new Error('Importing a module script failed.'))).toBeUndefined();
    expect(deriveChunkIdentity(undefined)).toBeUndefined();
  });
});
