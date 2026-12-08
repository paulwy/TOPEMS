import { useEffect } from 'react';

/**
 * 计算指定页码基数下的最后一页。
 *
 * @param total 总条数（不是总页数）
 * @param pageSize 每页条数
 * @param pageBase 页码基数：0 表示从 0 开始，1 表示从 1 开始
 */
export function getLastPage(total: number, pageSize: number, pageBase: 0 | 1 = 1): number {
  const safePageSize = Math.max(1, pageSize || 1);
  const pageCount = Math.max(1, Math.ceil(Math.max(0, total) / safePageSize));
  return pageBase === 0 ? pageCount - 1 : pageCount;
}

export interface PaginationClampOptions {
  /** 当前页码 */
  page: number;
  /** 总条数（不是总页数） */
  total: number;
  /** 每页条数 */
  pageSize: number;
  /** 页码基数，默认 1 */
  pageBase?: 0 | 1;
  /** 页码需要收敛时调用 */
  onChange: (page: number) => void;
  /**
   * 是否允许收敛。数据请求中应传 false，避免把「新页码尚未返回」误判为越界。
   * 默认为 true。
   */
  enabled?: boolean;
}

/**
 * 分页页码越界收敛。
 *
 * 使用场景：删除数据、切换每页条数、筛选后总条数变少时，把当前页拉回到最后一页，
 * 避免停在空页。total 为 0 时不做处理（空库/请求中不应把用户强行重置到第一页）。
 */
export function usePaginationClamp({
  page,
  total,
  pageSize,
  pageBase = 1,
  onChange,
  enabled = true,
}: PaginationClampOptions): void {
  useEffect(() => {
    if (!enabled || total <= 0 || pageSize <= 0) return;
    const lastPage = getLastPage(total, pageSize, pageBase);
    if (page > lastPage) {
      onChange(lastPage);
    } else if (page < pageBase) {
      onChange(pageBase);
    }
  }, [page, total, pageSize, pageBase, enabled, onChange]);
}
