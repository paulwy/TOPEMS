/**
 * 金额（money）口径的前端工具。
 *
 * 后端金额列 `numeric(18,4)` → Rust `Decimal`，且 workspace 未开 `rust_decimal` 的
 * `serde-float`，因此出参一律是 JSON **字符串**（契约见
 * `docs/developer/standards/money-type-convention.md` §3.3）。
 * 前端把金额字段声明成 `Money`（`string | number`），任何数值运算、比较、求和都必须
 * 先过 `parseMoney()`：字符串直接参与 `+` 会变成拼接，参与 `<`/`>` 会走字典序。
 * 只用于展示时可以直接交给 `utils/format.ts` 的 `formatMoney()`（它本身收 number|string）。
 */

/** 金额在 API 边界的类型：后端出参是十进制字符串，历史接口可能仍是数字。 */
export type Money = string | number;

/**
 * 解析金额为 number。
 * 空值（null/undefined/空串）与非数字返回 `fallback`（默认 0）。
 * 注意：超过 2^53 的金额在这里会丢精度，仅用于展示与粗粒度运算，
 * 精确计算（对账差额、税额）必须回到后端 Decimal 域。
 */
export function parseMoney(value: Money | null | undefined, fallback = 0): number {
  if (value === null || value === undefined) return fallback;
  if (typeof value === 'string' && value.trim() === '') return fallback;
  const parsed = typeof value === 'number' ? value : Number(value);
  return Number.isFinite(parsed) ? parsed : fallback;
}

/** 解析金额；无法解析（空值/非数字）时返回 `null`，用于区分「没填」与「填了 0」。 */
export function parseMoneyOrNull(value: Money | null | undefined): number | null {
  if (value === null || value === undefined) return null;
  if (typeof value === 'string' && value.trim() === '') return null;
  const parsed = typeof value === 'number' ? value : Number(value);
  return Number.isFinite(parsed) ? parsed : null;
}

/** 金额相等比较：避免 `string === number` 恒为 false 造成的误判。 */
export function moneyEquals(a: Money | null | undefined, b: Money | null | undefined): boolean {
  const left = parseMoneyOrNull(a);
  const right = parseMoneyOrNull(b);
  if (left === null || right === null) return left === right;
  return left === right;
}

/** 金额求和（前端展示用）；空值按 0 处理。 */
export function sumMoney(values: ReadonlyArray<Money | null | undefined>): number {
  return values.reduce<number>((acc, item) => acc + parseMoney(item), 0);
}

/**
 * 带币种前缀的金额展示（固定 2 位小数）。
 * 与 `utils/format.ts` 的 `formatMoney` 的区别：这里保留币种前缀，且空值按 0 渲染，
 * 与该函数在 settlement 页的既有展示一致；若要统一空值为 `-` 属于单独的展示口径变更。
 */
export function formatMoneyWithCurrency(
  value: Money | null | undefined,
  currency = 'CNY',
): string {
  const amount = parseMoney(value);
  return `${currency} ${amount.toLocaleString('zh-CN', {
    minimumFractionDigits: 2,
    maximumFractionDigits: 2,
  })}`;
}
