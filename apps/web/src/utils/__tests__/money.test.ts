import { describe, expect, it } from 'vitest';
import {
  formatMoneyWithCurrency,
  moneyEquals,
  parseMoney,
  parseMoneyOrNull,
  sumMoney,
} from '../money';

describe('parseMoney', () => {
  it('解析后端 Decimal 字符串', () => {
    expect(parseMoney('123.45')).toBe(123.45);
    expect(parseMoney('-0.50')).toBe(-0.5);
    expect(parseMoney('0')).toBe(0);
  });

  it('数字原样返回', () => {
    expect(parseMoney(12.5)).toBe(12.5);
  });

  it('空值与空串走 fallback', () => {
    expect(parseMoney(null)).toBe(0);
    expect(parseMoney(undefined)).toBe(0);
    expect(parseMoney('')).toBe(0);
    expect(parseMoney('   ')).toBe(0);
    expect(parseMoney(null, 9)).toBe(9);
  });

  it('非数字走 fallback', () => {
    expect(parseMoney('abc')).toBe(0);
    expect(parseMoney(Number.NaN)).toBe(0);
    expect(parseMoney('abc', 7)).toBe(7);
  });

  it('字符串不会参与数字拼接', () => {
    // 未解析直接相加会得到 "0.10.2"
    expect(parseMoney('0.1') + parseMoney('0.2')).toBeCloseTo(0.3, 10);
  });
});

describe('parseMoneyOrNull', () => {
  it('区分「没填」与「填了 0」', () => {
    expect(parseMoneyOrNull(null)).toBeNull();
    expect(parseMoneyOrNull('')).toBeNull();
    expect(parseMoneyOrNull('0.00')).toBe(0);
  });

  it('非数字返回 null', () => {
    expect(parseMoneyOrNull('abc')).toBeNull();
  });
});

describe('moneyEquals', () => {
  it('字符串与数字等值视为相等', () => {
    expect(moneyEquals('100.00', 100)).toBe(true);
    expect(moneyEquals(100, '100.01')).toBe(false);
  });

  it('两个空值相等，空值与 0 不等', () => {
    expect(moneyEquals(null, null)).toBe(true);
    expect(moneyEquals(null, 0)).toBe(false);
  });
});

describe('sumMoney', () => {
  it('空值按 0 处理', () => {
    expect(sumMoney(['1.10', null, 1])).toBeCloseTo(2.1, 10);
  });

  it('空数组为 0', () => {
    expect(sumMoney([])).toBe(0);
  });
});

describe('formatMoneyWithCurrency', () => {
  it('固定两位小数并带币种前缀', () => {
    expect(formatMoneyWithCurrency('1234.5')).toBe('CNY 1,234.50');
    expect(formatMoneyWithCurrency(0, 'USD')).toBe('USD 0.00');
  });

  it('空值按 0 渲染（与 settlement 页既有展示一致）', () => {
    expect(formatMoneyWithCurrency(null)).toBe('CNY 0.00');
  });
});
