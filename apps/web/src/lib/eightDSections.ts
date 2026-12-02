/**
 * 8D 报告分段内容编解码。
 *
 * 后端 8D 表没有子表，每一段（D1/D3/D4/D5/D6/D7/D8）只对应一个 text 列。
 * 为了让子表格能真实保存与回填，这里统一用 JSON 文本存：
 *   { "note"?: string, "rows"?: Row[], ...extra }
 * 解析时兼容三种历史形态：JSON 对象、JSON 数组、早期拼接出来的纯文本。
 */

export interface EightDSection {
  /** 段落里除子表外的文本内容（如 D3 有效性检查、D5 验证标准） */
  note?: string;
  /** 子表行 */
  rows: Record<string, unknown>[];
  /** 其余自定义键（树、布尔、日期等） */
  extra: Record<string, unknown>;
}

export function parseEightDSection(raw: unknown): EightDSection {
  if (Array.isArray(raw)) return { rows: raw as Record<string, unknown>[], extra: {} };
  if (typeof raw !== 'string' || !raw.trim()) return { rows: [], extra: {} };
  try {
    const parsed: unknown = JSON.parse(raw);
    if (Array.isArray(parsed)) return { rows: parsed as Record<string, unknown>[], extra: {} };
    if (parsed && typeof parsed === 'object') {
      const obj = parsed as Record<string, unknown>;
      return {
        note: typeof obj.note === 'string' ? obj.note : undefined,
        rows: Array.isArray(obj.rows) ? (obj.rows as Record<string, unknown>[]) : [],
        extra: obj,
      };
    }
  } catch {
    // 早期实现把多段文本用「；」拼在一起，解析不出结构，整段当说明文字回显
  }
  return { note: raw, rows: [], extra: {} };
}

export function buildEightDSection(
  rows: unknown,
  note?: unknown,
  extra?: Record<string, unknown>
): string {
  const payload: Record<string, unknown> = { ...(extra ?? {}) };
  if (note != null && String(note).trim() !== '') payload.note = String(note);
  payload.rows = Array.isArray(rows) ? rows : [];
  return JSON.stringify(payload);
}
