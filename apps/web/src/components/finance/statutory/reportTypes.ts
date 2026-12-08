import type { ApiResponse, BalanceCheckIssue, UnpostedInfo } from '@/types/finance';

/** 409 时后端把校验明细放在 ApiResponse.data 里。 */
export interface ReportConflictPayload {
  checks?: BalanceCheckIssue[];
  unposted?: UnpostedInfo;
}

/** 报表元信息：id/status 在生成接口的外层 envelope，正文在 data 里；生命周期动作只认这两个。 */
export interface ReportMeta {
  id: string;
  status: string;
  approvalStatus?: string;
}

export interface ReportOutcome<T> {
  report: T | null;
  meta?: ReportMeta;
  checks: BalanceCheckIssue[];
  unposted: UnpostedInfo | null;
  conflict: boolean;
  /** 409 后端返回的拦截说明（如“勾稽未通过，已拒绝出表”），checks 为空时仍需可读呈现。 */
  conflictMessage?: string;
}

/** 仅当 HTTP 409 时取出差异明细，其余错误继续抛出交给错误态。 */
export function getConflictPayload<C>(error: unknown): C | null {
  const response = (error as { response?: { status?: number; data?: ApiResponse<C> } } | undefined)
    ?.response;
  if (!response || response.status !== 409) return null;
  return response.data?.data ?? null;
}

/** 取 409 后端 message（ApiResponse.message），用于在报表区可读呈现拦截原因。 */
export function getConflictMessage(error: unknown): string | undefined {
  const response = (
    error as { response?: { status?: number; data?: { message?: string } } } | undefined
  )?.response;
  if (!response || response.status !== 409) return undefined;
  return response.data?.message || undefined;
}
