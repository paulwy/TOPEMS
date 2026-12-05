/**
 * 把前端表单值里的 camelCase 键转换成后端（Rust/serde）使用的 snake_case 键。
 *
 * 背景：schema 里的字段名是给 UI 用的（contractNo / employeeId …），但各业务服务
 * 的请求 DTO 都是 snake_case，直接提交 camelCase 会被 axum 的 serde 反序列化拒绝
 * （422 missing field `contract_no`），表现为"新建填完点确定报错/存不进去"。
 *
 * 规则：
 * - 只处理对象键；已经是 snake_case 或全小写的键原样保留；
 * - 递归处理嵌套对象与数组（嵌套表格、地址块等）；
 * - Date/File/Blob 等非普通对象原样返回，避免破坏序列化。
 */

const SNAKE_RE = /^[a-z0-9_]+$/;

export function toSnakeKey(key: string): string {
  if (SNAKE_RE.test(key)) return key;
  return key
    .replace(/([a-z0-9])([A-Z])/g, '$1_$2')
    .replace(/([A-Z]+)([A-Z][a-z])/g, '$1_$2')
    .toLowerCase();
}

function isPlainObject(value: unknown): value is Record<string, unknown> {
  if (value === null || typeof value !== 'object') return false;
  const proto = Object.getPrototypeOf(value);
  return proto === Object.prototype || proto === null;
}

export function toApiPayload<T = unknown>(value: T): T {
  if (Array.isArray(value)) {
    // 行数组（嵌套表格）：每行递归转换，行内嵌套对象/数组同样处理
    return value.map((item) => toApiPayload(item)) as unknown as T;
  }
  if (!isPlainObject(value)) return value;
  const out: Record<string, unknown> = {};
  for (const [key, val] of Object.entries(value)) {
    out[toSnakeKey(key)] = toApiPayload(val);
  }
  return out as unknown as T;
}

/**
 * 按表单字段元数据，把 `type: 'number'` 字段的值收敛为数值类型。
 *
 * 背景：后端 `Option<i32>` / `Option<BigDecimal>` 等严格反序列化不接受 JSON 字符串
 * 数字（`"2"` → 422）；number 输入框在清空时会回传空串 `''`，`Option<T>` 收到空串
 * 同样反序列化失败。本函数：
 * - 空串 / null / undefined：跳过该键（让后端 Option 落 None，不写空串）；
 * - 可解析的字符串数字：转 `Number`；
 * - 已是数值或不可解析：原样保留，交由后端校验兜底。
 *
 * 入参键名与表单值一致（camelCase），须在 `toApiPayload` 转 snake_case 之前调用。
 */
export function coerceNumberFields(
  values: Record<string, unknown>,
  fields: Array<{ name: string; type: string }>
): Record<string, unknown> {
  const numberFields = new Set(fields.filter((f) => f.type === 'number').map((f) => f.name));
  const out: Record<string, unknown> = {};
  for (const [key, val] of Object.entries(values)) {
    if (!numberFields.has(key)) {
      out[key] = val;
      continue;
    }
    if (val === '' || val === null || val === undefined) continue;
    if (typeof val === 'string') {
      const n = Number(val);
      out[key] = Number.isNaN(n) ? val : n;
    } else {
      out[key] = val;
    }
  }
  return out;
}
