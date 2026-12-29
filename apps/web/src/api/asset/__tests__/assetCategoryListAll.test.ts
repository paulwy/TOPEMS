import { beforeEach, describe, expect, it, vi } from 'vitest';

import apiClient from '../../client';
import {
  assetCategoryApi,
  type AssetCategory,
  type AssetCategoryListParams,
} from '../assetCategory';

vi.mock('../../client', () => ({
  default: {
    erp: {
      get: vi.fn(),
    },
  },
}));

const category = (id: string, code: string, name: string, parentId?: string): AssetCategory => ({
  id,
  code,
  name,
  parentId,
  status: 'active',
  created_at: '2026-12-13T00:00:00Z',
  updated_at: '2026-12-13T00:00:00Z',
});

describe('assetCategoryApi.listAll', () => {
  beforeEach(() => {
    vi.clearAllMocks();
  });

  it('按 total 循环加载全部分类，而不是只取默认首页', async () => {
    const getMock = vi.mocked(apiClient.erp.get);

    getMock.mockImplementation(async (url: string) => {
      const page = Number(new URL(url, 'https://api.test').searchParams.get('page') ?? '1');

      if (page === 1) {
        return {
          data: {
            items: [category('1', '01', '根分类A'), category('2', '02', '根分类B')],
            total: 3,
            page: 1,
            pagesize: 2,
            total_pages: 2,
          },
        } as Awaited<ReturnType<typeof apiClient.erp.get>>;
      }

      return {
        data: {
          items: [category('3', '0101', '子分类A', '1')],
          total: 3,
          page: 2,
          pagesize: 2,
          total_pages: 2,
        },
      } as Awaited<ReturnType<typeof apiClient.erp.get>>;
    });

    const items = await assetCategoryApi.listAll(2);

    expect(items.map((item) => item.id)).toEqual(['1', '2', '3']);
    expect(getMock).toHaveBeenCalledTimes(2);
    expect(getMock.mock.calls[0][0]).toContain('page=1');
    expect(getMock.mock.calls[0][0]).toContain('page_size=2');
    expect(getMock.mock.calls[1][0]).toContain('page=2');
  });

  it('首页为空时不继续翻页', async () => {
    const getMock = vi.mocked(apiClient.erp.get);
    getMock.mockResolvedValue({
      data: {
        items: [],
        total: 0,
        page: 1,
        pagesize: 100,
        total_pages: 0,
      },
    } as Awaited<ReturnType<typeof apiClient.erp.get>>);

    const items = await assetCategoryApi.listAll();

    expect(items).toEqual([]);
    expect(getMock).toHaveBeenCalledTimes(1);
  });
});

describe('assetCategoryApi.list', () => {
  beforeEach(() => {
    vi.clearAllMocks();
  });

  it('parentId 透传为后端 parent_id 子树筛选参数', async () => {
    const getMock = vi.mocked(apiClient.erp.get);
    getMock.mockResolvedValue({
      data: { items: [], total: 0, page: 1, pagesize: 20, total_pages: 0 },
    } as Awaited<ReturnType<typeof apiClient.erp.get>>);

    await assetCategoryApi.list({
      page: 1,
      page_size: 20,
      search: '设备',
      parentId: 'root-1',
    } as AssetCategoryListParams);

    const url = getMock.mock.calls[0][0] as string;
    expect(url).toContain('parent_id=root-1');
    expect(url).toContain('search=');
  });

  it('未传 parentId 时不带 parent_id 参数', async () => {
    const getMock = vi.mocked(apiClient.erp.get);
    getMock.mockResolvedValue({
      data: { items: [], total: 0, page: 1, pagesize: 20, total_pages: 0 },
    } as Awaited<ReturnType<typeof apiClient.erp.get>>);

    await assetCategoryApi.list({ page: 1, page_size: 20 });

    const url = getMock.mock.calls[0][0] as string;
    expect(url).not.toContain('parent_id=');
  });
});
