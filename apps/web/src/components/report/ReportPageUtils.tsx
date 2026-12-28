import { FileSpreadsheet, File, FileText } from 'lucide-react';
import type { ReportTypeInfo } from '@/api/bi/report';
import { deriveReportModule, UNCLASSIFIED_MODULE } from '@/config/reportTypes';

export const getModuleColor = (module: string) => {
  const colors: Record<string, 'warning' | 'info' | 'success' | 'error' | 'secondary' | 'default'> =
    {
      RS: 'warning',
      LIMS: 'info',
      QMS: 'success',
      EHS: 'error',
      SRM: 'secondary',
      PDM: 'info',
    };
  return colors[module] || 'default';
};

export const getFormatIcon = (format: string) => {
  switch (format) {
    case 'excel':
      return <FileSpreadsheet size={16} />;
    case 'pdf':
      return <File size={16} />;
    case 'csv':
      return <FileText size={16} />;
    default:
      return <FileText size={16} />;
  }
};

export const getModuleFromReportType = (
  reportType: string,
  reportTypes: ReportTypeInfo[]
): string => {
  const type = reportTypes.find((t) => t.type === reportType);
  if (type) return type.module;
  // 未登记的类型：先按 `<module>_` 前缀推导，推不出才归入「未归类」。
  // 不回退成 RS —— 旧实现把未知类型一律标成 RS，chip 是错的，且这类报表
  // 在任何模块筛选下都会消失（只有 RS 筛选项里才看得到）。
  return deriveReportModule(reportType) ?? UNCLASSIFIED_MODULE;
};

export const getReportTypeName = (reportType: string, reportTypes: ReportTypeInfo[]): string => {
  const type = reportTypes.find((t) => t.type === reportType);
  return type?.name || reportType;
};
