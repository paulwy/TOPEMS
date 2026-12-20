/**
 * 前端本地导出：把「行 + 列」落成真格式（CSV / XLSX）。
 *
 * 2026-12-19 前 `components/export/ExportButton` 与 `ExportModal` 的格式是「假」的：
 * 选 Excel 实际写的是 CSV 文本却带 `.xlsx` 后缀与 Excel MIME，选 PDF 写的是
 * `JSON.stringify` 却带 `.pdf` 后缀与 `application/pdf`——下载下来的文件打不开。
 * 这里统一成：CSV 走 UTF-8 BOM + 标准转义；XLSX 用 `xlsx` 真写工作簿；
 * PDF 客户端没有生成能力（未引入 pdf 库），由调用方显式禁用，不产出坏文件。
 */
import * as XLSX from 'xlsx';

/** 客户端真正生成得出来的格式 */
export const CLIENT_EXPORT_FORMATS = ['csv', 'xlsx'] as const;
export type ClientExportFormat = (typeof CLIENT_EXPORT_FORMATS)[number];

export const XLSX_MIME =
  'application/vnd.openxmlformats-officedocument.spreadsheetml.sheet' as const;
export const CSV_MIME = 'text/csv;charset=utf-8' as const;

const BOM = '\uFEFF';

/** RFC4180：含逗号/引号/换行的单元格加引号并转义内部引号 */
export const escapeCsvCell = (value: unknown): string => {
  if (value === null || value === undefined) return '';
  const text = String(value);
  return /[",\n\r]/.test(text) ? `"${text.replace(/"/g, '""')}"` : text;
};

export interface BuildCsvOptions {
  /** 是否输出表头行（默认 true） */
  includeHeaders?: boolean;
}

export const buildCsv = (
  rows: Record<string, unknown>[],
  columns: string[],
  options?: BuildCsvOptions
): string => {
  const lines: string[] = [];
  if (options?.includeHeaders !== false) lines.push(columns.map(escapeCsvCell).join(','));
  for (const row of rows) {
    lines.push(columns.map((column) => escapeCsvCell(row[column])).join(','));
  }
  return lines.join('\n');
};

/** 生成真正的 xlsx 工作簿（headers + rows 二维表） */
export const buildXlsxArrayBuffer = (
  rows: Record<string, unknown>[],
  columns: string[],
  sheetName = 'Sheet1',
  options?: BuildCsvOptions
): ArrayBuffer => {
  const matrix: unknown[][] = [];
  if (options?.includeHeaders !== false) matrix.push(columns);
  for (const row of rows) matrix.push(columns.map((column) => row[column] ?? ''));
  const worksheet = XLSX.utils.aoa_to_sheet(matrix);
  const workbook = XLSX.utils.book_new();
  XLSX.utils.book_append_sheet(workbook, worksheet, sheetName);
  return XLSX.write(workbook, { bookType: 'xlsx', type: 'array' }) as ArrayBuffer;
};

export const downloadBlob = (blob: Blob, filename: string): void => {
  const url = URL.createObjectURL(blob);
  const link = document.createElement('a');
  link.href = url;
  link.download = filename;
  document.body.appendChild(link);
  link.click();
  document.body.removeChild(link);
  URL.revokeObjectURL(url);
};

export const exportRowsAsCsv = (
  rows: Record<string, unknown>[],
  columns: string[],
  filename: string,
  options?: BuildCsvOptions
): void => {
  const content = BOM + buildCsv(rows, columns, options);
  downloadBlob(new Blob([content], { type: CSV_MIME }), `${filename}.csv`);
};

export const exportRowsAsXlsx = (
  rows: Record<string, unknown>[],
  columns: string[],
  filename: string,
  sheetName?: string,
  options?: BuildCsvOptions
): void => {
  const buffer = buildXlsxArrayBuffer(rows, columns, sheetName, options);
  downloadBlob(new Blob([buffer], { type: XLSX_MIME }), `${filename}.xlsx`);
};
