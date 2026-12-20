/**
 * pluginApi 契约回归（第 187 批）
 *
 * 两条判据，都是历史上真实踩过的坑：
 * 1) `listInstalled` 必须打真实接口 `/tenant/my/plugins`。此前它硬编码返回
 *    `{success:true,data:[]}`，导致「已安装」列表恒空、侧边栏永远注册不出插件模块。
 * 2) 共享客户端 `returnData: true`，`pluginAxios.get()` 返回的就是响应体本身。
 *    旧写法 `const response = await pluginAxios.get(...); return response.data;`
 *    会多解一层，调用方拿到的 `success` 恒为 undefined —— 安装/启停全部静默失败。
 */
import { describe, it, expect, vi, beforeEach } from 'vitest';

import { pluginApi } from '../plugin';

const mocks = vi.hoisted(() => ({
  get: vi.fn(),
  post: vi.fn(),
  put: vi.fn(),
  delete: vi.fn(),
}));

vi.mock('../marketplace', () => ({
  pluginAxios: mocks,
}));

describe('pluginApi', () => {
  beforeEach(() => {
    vi.clearAllMocks();
  });

  it('listInstalled 调用真实接口，不再返回假空数组', async () => {
    mocks.get.mockResolvedValue({
      success: true,
      code: 0,
      message: 'ok',
      data: [{ plugin_code: 'erp', plugin_name: 'ERP', isactive: true }],
    });

    const res = await pluginApi.listInstalled();

    expect(mocks.get).toHaveBeenCalledWith('/tenant/my/plugins');
    expect(res.success).toBe(true);
    expect(res.data).toHaveLength(1);
  });

  it('install 不做双层解包，success 透传给调用方', async () => {
    mocks.post.mockResolvedValue({
      success: true,
      code: 0,
      message: 'ok',
      data: { plugin_code: 'erp' },
    });

    const res = await pluginApi.install('erp');

    expect(mocks.post).toHaveBeenCalledWith('/tenant/my/plugins/erp/install');
    expect(res.success).toBe(true);
    expect(res.data).toEqual({ plugin_code: 'erp' });
  });

  it('enable / disable 同样透传响应体', async () => {
    mocks.post.mockResolvedValue({ success: true, code: 0, message: 'ok', data: {} });

    await pluginApi.enable('erp');
    await pluginApi.disable('erp');

    expect(mocks.post).toHaveBeenNthCalledWith(1, '/tenant/my/plugins/erp/activate');
    expect(mocks.post).toHaveBeenNthCalledWith(2, '/tenant/my/plugins/erp/deactivate');
  });
});
