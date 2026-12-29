import { useCallback, useEffect, useRef, useState } from 'react';
import { extractErrorMessage } from '@/utils/errors';

/** 后端统一响应信封（与 `@/api/client` 的 ApiResponse 同形，这里只取详情页需要的字段）。 */
export interface DetailApiResponse<T> {
  success: boolean;
  data?: T | null;
  message?: string;
}

export interface DetailResource<T> {
  data: T | null;
  loading: boolean;
  /** 加载失败的真实原因；为 null 表示最近一次请求成功。 */
  error: string | null;
  reload: () => Promise<void>;
}

/**
 * 详情页通用数据源。
 *
 * 目的：收口「`.catch(() => {})` 吞错 + 加载失败被当成数据不存在」这一类写法——
 * 失败原因必须能被页面看到（error），重试走 reload，而不是整页刷新或静默空态。
 */
export function useDetailResource<T>(
  fetcher: (id: string) => Promise<DetailApiResponse<T>>,
  id: string | undefined,
  fallbackMessage: string
): DetailResource<T> {
  const [data, setData] = useState<T | null>(null);
  const [loading, setLoading] = useState(Boolean(id));
  const [error, setError] = useState<string | null>(null);

  const fetcherRef = useRef(fetcher);
  fetcherRef.current = fetcher;
  const fallbackRef = useRef(fallbackMessage);
  fallbackRef.current = fallbackMessage;

  const load = useCallback(async (targetId: string) => {
    setLoading(true);
    try {
      const response = await fetcherRef.current(targetId);
      if (!response.success || response.data == null) {
        throw new Error(response.message || fallbackRef.current);
      }
      setData(response.data);
      setError(null);
    } catch (err: unknown) {
      setData(null);
      setError(extractErrorMessage(err, fallbackRef.current));
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => {
    if (!id) {
      setLoading(false);
      return;
    }
    void load(id);
  }, [id, load]);

  const reload = useCallback(async () => {
    if (!id) return;
    await load(id);
  }, [id, load]);

  return { data, loading, error, reload };
}
