import type { ApiResponse, PaginatedResponse } from '../client';

/**
 * TMS 后端列表信封使用专属复数键（shipments / vehicles / drivers / carriers / routes），
 * 而前端两套通用解包（CrudPage adapterFactory、useCrudOperations）只识别标准 `items` 字段。
 * 这里把专属键的值并入标准 `items`，兼容两套解包；已带 `items` 或本身为裸数组时原样返回。
 */
export function normalizeTmsListEnvelope<T>(
  response: ApiResponse<PaginatedResponse<T>>,
  pluralKey: string
): ApiResponse<PaginatedResponse<T>> {
  const raw = response.data as unknown as Record<string, unknown> | undefined;
  if (!raw || Array.isArray(raw)) return response;
  if (Array.isArray(raw.items)) return response;
  const list = raw[pluralKey];
  if (Array.isArray(list)) {
    return { ...response, data: { ...raw, items: list } as PaginatedResponse<T> };
  }
  return response;
}
