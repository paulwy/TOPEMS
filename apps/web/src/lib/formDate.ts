/**
 * 表单日期与后端 DateTime<Utc> 的统一转换。
 *
 * 浏览器 date 控件只产出 `YYYY-MM-DD`，后端 chrono `DateTime<Utc>` 默认只接受
 * RFC3339。详情回填时又需要把 `2026-01-01T00:00:00Z` 截成 `2026-01-01` 才能显示。
 */
export const toDateInputValue = (value?: string | null): string => {
  if (!value) return '';
  const match = /^(\d{4}-\d{2}-\d{2})/.exec(value);
  return match?.[1] ?? '';
};

export const toIsoDateTime = (value?: string | null): string | undefined => {
  if (!value) return undefined;
  if (/^\d{4}-\d{2}-\d{2}$/.test(value)) {
    return `${value}T00:00:00Z`;
  }
  return value;
};
