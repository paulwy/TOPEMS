import { useCallback, useMemo } from 'react';
import i18n from '@/i18n';
import { logger } from '@/utils/logger';
import { useNotificationStore } from '@/store/notificationStore';
import { downloadBlob, exportRowsAsCsv, exportRowsAsXlsx } from '@/utils/exportFile';
import type { ListPageCrudConfig } from './types';

export type ExportFormat = 'csv' | 'excel' | 'json';
/**
 * 导出范围。
 *
 * 只有前端真正能达成的两个范围：当前已加载的行、勾选的行。曾经还有一个 `'all'`，
 * 实现里与 `'current'` 完全等价（都只导出 `data`），菜单却没有任何入口、只多出一条
 * 空分隔线——列表是服务端分页，「全量」在前端无从取得。要么由服务端导出端点承担，
 * 要么不承诺；这里按后者收口，配置侧保留 'all' 只能是一句空话。
 */
export type ExportScope = 'current' | 'selected';

export interface UseListExportOptions<T> {
  exportable?: boolean;
  exportFileName?: string;
  exportFormats?: ExportFormat[];
  exportScopes?: ExportScope[];
  exportTransform?: (row: T) => Record<string, unknown>;
  exportColumns?: string[];
  exportIncludeHeader?: boolean;
  crud?: ListPageCrudConfig<T>;
  title?: string;
  data: T[];
  visibleColumns: Array<{ id: string; label?: string }>;
  effectiveSelectedIds: Array<string | number>;
  getRowId?: (row: T) => string | number;
  exporting: boolean;
  setExporting: (value: boolean) => void;
  setExportAnchorEl: (value: HTMLElement | null) => void;
  setExportComplete: (value: boolean) => void;
}

export interface UseListExportResult {
  resolvedExportable: boolean;
  resolvedExportFileName: string;
  resolvedExportFormats: ExportFormat[];
  resolvedExportScopes: ExportScope[];
  resolvedExportColumns: string[];
  handleExport: (format?: ExportFormat, scope?: ExportScope) => Promise<void>;
}

/**
 * 导出功能：配置解析（props > crud 推断 > 默认值）与 CSV/Excel/JSON 生成下载。
 * 从 ListPageTemplate 原样抽出，保持默认值与边界分支一致。
 */
export function useListExport<T>({
  exportable,
  exportFileName,
  exportFormats,
  exportScopes,
  exportTransform,
  exportColumns,
  exportIncludeHeader,
  crud,
  title,
  data,
  visibleColumns,
  effectiveSelectedIds,
  getRowId,
  exporting,
  setExporting,
  setExportAnchorEl,
  setExportComplete,
}: UseListExportOptions<T>): UseListExportResult {
  // crud 模式下自动推断导出配置
  const resolvedExportable = useMemo(() => {
    if (exportable !== undefined) return exportable;
    if (crud?.exportable) return true;
    return false;
  }, [exportable, crud]);
  const resolvedExportFileName = useMemo(() => {
    if (exportFileName) return exportFileName;
    if (crud?.exportFileName) return crud.exportFileName;
    if (crud?.entityName) return crud.entityName;
    if (title) return title;
    return 'export';
  }, [exportFileName, crud, title]);
  const resolvedExportFormats = useMemo((): ExportFormat[] => {
    if (exportFormats?.length) return exportFormats as ExportFormat[];
    if (crud?.exportFormats?.length) return crud.exportFormats as ExportFormat[];
    return ['csv', 'json'];
  }, [exportFormats, crud]);
  const resolvedExportScopes = useMemo((): ExportScope[] => {
    if (exportScopes?.length) return exportScopes as ExportScope[];
    if (crud?.exportScopes?.length) return crud.exportScopes as ExportScope[];
    return ['current', 'selected'];
  }, [exportScopes, crud]);
  // 导出列（crud 模式下从 formFields 自动生成）
  const resolvedExportColumns = useMemo(() => {
    if (exportColumns?.length) return exportColumns;
    if (crud?.formFields) {
      return crud.formFields.filter((f) => !f.hideInExport && f.key !== 'id').map((f) => f.key);
    }
    return visibleColumns.map((c) => c.id);
  }, [exportColumns, crud, visibleColumns]);
  // 导出功能
  const handleExport = useCallback(
    async (format: ExportFormat = 'csv', scope: ExportScope = 'current') => {
      if (!resolvedExportable || exporting) return;
      try {
        setExporting(true);
        setExportAnchorEl(null);
        // 确定导出数据范围
        let exportDataRows: T[] = [];
        if (scope === 'selected') {
          exportDataRows = data.filter((row) =>
            effectiveSelectedIds.includes(
              getRowId?.(row) ?? ((row as unknown as Record<string, unknown>).id as string | number)
            )
          );
        } else {
          exportDataRows = data;
        }
        if (exportDataRows.length === 0) {
          logger.warn(i18n.t('templates.list_page_template.k17'));
          setExporting(false);
          return;
        }
        // 获取导出列的标签和 id
        const exportColDefs = resolvedExportColumns.map((colId) => {
          const col = visibleColumns.find((c) => c.id === colId);
          let label = col?.label || colId;
          if (crud?.formFields) {
            const field = crud.formFields.find((f) => f.key === colId);
            if (field) label = field.label;
          }
          return { id: colId, label };
        });
        // 转换数据
        const transformedRows = exportDataRows.map((row) => {
          const transformed = exportTransform
            ? exportTransform(row)
            : (row as unknown as Record<string, unknown>);
          const result: Record<string, unknown> = {};
          exportColDefs.forEach(({ id }) => {
            let value = transformed[id];
            // crud 模式下应用 exportFormat
            if (crud?.formFields) {
              const field = crud.formFields.find((f) => f.key === id);
              if (field?.exportFormat) {
                value = field.exportFormat(value, transformed);
              }
            }
            result[id] = value;
          });
          return result;
        });
        const timestamp = new Date().toISOString().split('T')[0];
        const baseName = `${resolvedExportFileName}-${timestamp}`;
        // 表头只在国内既有的 `exportIncludeHeader === true` 时输出（与旧实现一致），
        // 其余情况沿用「无表头」的既有行为，避免配置未显式声明时悄悄变脸。
        const includeHeaders = exportIncludeHeader === true;
        if (format === 'json') {
          // JSON 没有对应的通用工具：本组件自己序列化后交给同一个下载口
          downloadBlob(
            new Blob([JSON.stringify(transformedRows, null, 2)], {
              type: 'application/json;charset=utf-8',
            }),
            `${baseName}.json`
          );
        } else if (format === 'excel') {
          // 2026-12-19 起真格式只有 utils/exportFile 一处实现：此前这里把 CSV 文本
          // 写成 application/vnd.ms-excel + `.xls` 后缀，Excel 打开会提示「格式与扩展名
          // 不符」，选 Excel 拿到的其实还是 CSV。现在写真正的 xlsx 工作簿。
          exportRowsAsXlsx(
            transformedRows,
            exportColDefs.map((c) => c.id),
            baseName,
            resolvedExportFileName.slice(0, 31),
            { includeHeaders }
          );
        } else {
          exportRowsAsCsv(
            transformedRows,
            exportColDefs.map((c) => c.id),
            baseName,
            { includeHeaders }
          );
        }
        setExportComplete(true);
        setTimeout(() => {
          setExportComplete(false);
        }, 2000);
      } catch (error) {
        logger.error(i18n.t('components.list_page_template.k14'), error);
        // 导出失败曾经只有 console：点了导出没有任何反馈，用户以为文件已经下来了。
        useNotificationStore.getState().addNotification({
          type: 'error',
          message: i18n.t('components.list_page_template.export_failed'),
        });
      } finally {
        setExporting(false);
      }
    },
    [
      resolvedExportable,
      data,
      visibleColumns,
      exportTransform,
      exporting,
      resolvedExportFileName,
      resolvedExportColumns,
      exportIncludeHeader,
      crud,
      effectiveSelectedIds,
      getRowId,
      setExporting,
      setExportAnchorEl,
      setExportComplete,
    ]
  );

  return {
    resolvedExportable,
    resolvedExportFileName,
    resolvedExportFormats,
    resolvedExportScopes,
    resolvedExportColumns,
    handleExport,
  };
}
