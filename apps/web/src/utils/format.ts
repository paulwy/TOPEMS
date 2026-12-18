// 共享工具 - 从 shared-utils 导入
import {
  debounce,
  throttle,
  generateId,
  formatNumber as sharedFormatNumber,
  truncateText as sharedTruncateText,
} from '@topems/shared-utils';
import i18n from '@/i18n';

// 重新导出共享工具
export { debounce, throttle, generateId, sharedTruncateText as truncateText };

/**
 * 空值 / 无效度量统一占位（与 formatMoney / formatRef 既有口径一致）。
 * 口径：显式空（null/undefined/''）或非有限（NaN/Infinity/坏串）→ '-'；真实 0 保留 0 口径，
 * 避免"没数据"和"度量为 0"在卡片 / 表格里显示成同一个样子。
 */
export const EMPTY_DISPLAY = '-';

type NumericInput = unknown;

/**
 * 把入参规整为有限数值；显式空或非有限返回 null。
 * 用于区分"无度量"（占位 '-'）与"真实 0"（走原格式化 0 口径）。
 */
const toFiniteNumber = (input: NumericInput): number | null => {
  if (input === null || input === undefined || input === '') return null;
  const number =
    typeof input === 'string' ? parseFloat(input) : typeof input === 'number' ? input : NaN;
  if (!Number.isFinite(number)) return null;
  // 后端聚合可能返回 -0.0；展示层统一成 0，避免出现 “¥-0.00”“-0”。
  return Object.is(number, -0) ? 0 : number;
};

const FORMAT_CACHE_SIZE = 100;

interface FormatCacheEntry {
  key: string;
  value: string;
  timestamp: number;
}

const formatCache: FormatCacheEntry[] = [];

const getCacheKey = (dateString: string, format: string): string => {
  return `${dateString}_${format}`;
};

const getFromCache = (key: string): string | undefined => {
  const entry = formatCache.find((e) => e.key === key);
  if (entry) {
    entry.timestamp = Date.now();
    return entry.value;
  }
  return undefined;
};

const addToCache = (key: string, value: string): void => {
  const existingIndex = formatCache.findIndex((e) => e.key === key);
  if (existingIndex !== -1) {
    formatCache[existingIndex].value = value;
    formatCache[existingIndex].timestamp = Date.now();
  } else {
    formatCache.push({ key, value, timestamp: Date.now() });
    if (formatCache.length > FORMAT_CACHE_SIZE) {
      formatCache.sort((a, b) => a.timestamp - b.timestamp);
      formatCache.shift();
    }
  }
};

// 保留缓存优化的 formatDate
export const formatDate = (dateString: string, format: string = 'YYYY-MM-DD HH:mm:ss'): string => {
  const cacheKey = getCacheKey(dateString, format);
  const cachedValue = getFromCache(cacheKey);
  if (cachedValue) {
    return cachedValue;
  }

  const date = new Date(dateString);
  if (isNaN(date.getTime())) {
    addToCache(cacheKey, dateString);
    return dateString;
  }

  const year = date.getFullYear();
  const month = String(date.getMonth() + 1).padStart(2, '0');
  const day = String(date.getDate()).padStart(2, '0');
  const hours = String(date.getHours()).padStart(2, '0');
  const minutes = String(date.getMinutes()).padStart(2, '0');
  const seconds = String(date.getSeconds()).padStart(2, '0');

  const result = format
    .replace('YYYY', String(year))
    .replace('MM', month)
    .replace('DD', day)
    .replace('HH', hours)
    .replace('mm', minutes)
    .replace('ss', seconds);

  addToCache(cacheKey, result);
  return result;
};

/**
 * 时间戳统一口径（列表 / 详情页共用，替代各页各自实现的 formatDateTime）。
 *
 * 后端返回的是 RFC3339 UTC（含 6 位微秒，如 2026-12-10T05:21:21.387066Z）：
 * - 直接渲染会出现原始串，且比本地时间早 8 小时；
 * - 各页此前各写一套，其中不少是 `return value` 的空实现，同一个字段在不同页面显示不一致。
 *
 * 口径：显式空 → '-'；可解析 → 本地时区 `YYYY-MM-DD HH:mm`；不可解析 → 原样返回（便于发现脏数据）。
 */
export const formatDateTime = (value?: string | Date | null): string => {
  if (value === null || value === undefined || value === '') return EMPTY_DISPLAY;
  const date = value instanceof Date ? value : new Date(value);
  if (Number.isNaN(date.getTime())) {
    return typeof value === 'string' ? value : EMPTY_DISPLAY;
  }
  const pad = (n: number) => String(n).padStart(2, '0');
  return `${date.getFullYear()}-${pad(date.getMonth() + 1)}-${pad(date.getDate())} ${pad(date.getHours())}:${pad(date.getMinutes())}`;
};

// 基于 shared-utils 的 formatNumber
export const formatNumber = (num: NumericInput, decimals: number = 2): string => {
  const number = toFiniteNumber(num);
  if (number === null) return EMPTY_DISPLAY;
  return sharedFormatNumber(number, decimals);
};

/**
 * 数量类字段按最大小数位本地化展示；空值显示 '-'，负零归一为 0。
 */
export const formatQuantity = (value: NumericInput, maximumFractionDigits: number = 3): string => {
  const number = toFiniteNumber(value);
  if (number === null) return EMPTY_DISPLAY;
  return number.toLocaleString('zh-CN', { maximumFractionDigits });
};

/**
 * F-33：空关联/空金额统一口径。
 * 空值（null/undefined/''/NaN）→ '-'；真实 0 → '¥0.00'。
 * 此前各页各写一套 `¥${(amount || 0)...}`，导致"没填"和"填了 0"显示成同一个样子。
 */
export const formatMoney = (amount?: number | string | null): string => {
  if (amount === null || amount === undefined || amount === '') return EMPTY_DISPLAY;
  const parsed = typeof amount === 'string' ? Number(amount) : amount;
  if (!Number.isFinite(parsed)) return EMPTY_DISPLAY;
  const value = Object.is(parsed, -0) ? 0 : parsed;
  return `¥${sharedFormatNumber(value, 2)}`;
};

/**
 * F-33：空关联（客户/订单/负责人等外键）统一显示 '-'，避免表格里出现 null/undefined 字样。
 */
export const formatRef = (value?: unknown): string => {
  if (value === null || value === undefined) return EMPTY_DISPLAY;
  const text = String(value).trim();
  return text === '' || text === 'null' || text === 'undefined' ? EMPTY_DISPLAY : text;
};

// 扩展货币符号支持
export const formatCurrency = (amount: NumericInput, currency: string = 'CNY'): string => {
  const number = toFiniteNumber(amount);
  if (number === null) return EMPTY_DISPLAY;

  const symbols: Record<string, string> = {
    CNY: '¥',
    USD: '$',
    EUR: '€',
    GBP: '£',
  };

  const symbol = symbols[currency] || '¥';
  return `${symbol}${sharedFormatNumber(number, 2)}`;
};

/**
 * 紧凑金额：≥100 万折成「万」，避免卡片/窄容器里的长数字折行。
 * 与 CRM 漏斗页同一口径，改口径请只改这里。
 */
export const formatCompactMoney = (amount: NumericInput): string => {
  const number = toFiniteNumber(amount);
  if (number === null) return EMPTY_DISPLAY;
  if (Math.abs(number) >= 1_000_000) {
    return `¥${(number / 10000).toLocaleString('zh-CN', { maximumFractionDigits: 1 })}${i18n.t('common.unit_wan')}`;
  }
  return `¥${Math.round(number).toLocaleString('zh-CN')}`;
};

export const formatDuration = (seconds: number | null | undefined): string => {
  const total = toFiniteNumber(seconds);
  if (total === null) return EMPTY_DISPLAY;
  const safe = Math.max(0, Math.floor(total));
  const hours = Math.floor(safe / 3600);
  const minutes = Math.floor((safe % 3600) / 60);
  const secs = Math.floor(safe % 60);

  if (hours > 0) {
    return `${hours}${i18n.t('shared.format.duration.hour')}${minutes}${i18n.t('shared.format.duration.minute')}${secs}${i18n.t('shared.format.duration.second')}`;
  }
  if (minutes > 0) {
    return `${minutes}${i18n.t('shared.format.duration.minute')}${secs}${i18n.t('shared.format.duration.second')}`;
  }
  return `${secs}${i18n.t('shared.format.duration.second')}`;
};

export const formatRelativeTime = (dateString: string): string => {
  const date = new Date(dateString);
  if (isNaN(date.getTime())) return dateString;

  const now = new Date();
  const diff = now.getTime() - date.getTime();
  const minute = 60 * 1000;
  const hour = 60 * minute;
  const day = 24 * hour;
  const week = 7 * day;
  const month = 30 * day;
  const year = 365 * day;

  if (diff < minute) {
    return i18n.t('shared.format.k0');
  } else if (diff < hour) {
    return `${Math.floor(diff / minute)}${i18n.t('shared.format.relative_time.minute_ago')}`;
  } else if (diff < day) {
    return `${Math.floor(diff / hour)}${i18n.t('shared.format.relative_time.hour_ago')}`;
  } else if (diff < week) {
    return `${Math.floor(diff / day)}${i18n.t('shared.format.relative_time.day_ago')}`;
  } else if (diff < month) {
    return `${Math.floor(diff / week)}${i18n.t('shared.format.relative_time.week_ago')}`;
  } else if (diff < year) {
    return `${Math.floor(diff / month)}${i18n.t('shared.format.relative_time.month_ago')}`;
  } else {
    return `${Math.floor(diff / year)}${i18n.t('shared.format.relative_time.year_ago')}`;
  }
};

export const formatPercent = (value: NumericInput, decimals: number = 1): string => {
  const number = toFiniteNumber(value);
  if (number === null) return EMPTY_DISPLAY;
  return `${sharedFormatNumber(number * 100, decimals)}%`;
};

export const formatFileSize = (bytes: NumericInput): string => {
  const number = toFiniteNumber(bytes);
  if (number === null || number < 0) return EMPTY_DISPLAY;
  if (number === 0) return '0 B';

  const k = 1024;
  const sizes = ['B', 'KB', 'MB', 'GB', 'TB'];
  const i = Math.floor(Math.log(number) / Math.log(k));
  return `${sharedFormatNumber(number / Math.pow(k, i), 2)} ${sizes[i]}`;
};
