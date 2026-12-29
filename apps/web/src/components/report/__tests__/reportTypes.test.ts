import { describe, it, expect } from 'vitest';
import {
  REPORT_TYPE_CATALOG,
  REPORT_MODULES,
  UNCLASSIFIED_MODULE,
  deriveReportModule,
  getModuleLabel,
} from '@/config/reportTypes';
import { getModuleFromReportType, getReportTypeName } from '@/components/report/ReportPageUtils';

describe('报表类型目录', () => {
  it('目录覆盖六个模块且类型码不重复', () => {
    expect(REPORT_MODULES).toEqual(['RS', 'LIMS', 'QMS', 'EHS', 'SRM', 'PDM']);
    const codes = REPORT_TYPE_CATALOG.map((t) => t.type);
    expect(new Set(codes).size).toBe(codes.length);
    // 目录里的每个类型码必须能被自身前缀推导出同模块，避免目录与约定脱节
    for (const t of REPORT_TYPE_CATALOG) {
      expect(deriveReportModule(t.type)).toBe(t.module);
    }
  });

  it('按模块前缀推导未登记类型', () => {
    expect(deriveReportModule('qms_8d_summary')).toBe('QMS');
    expect(deriveReportModule('LIMS_sample_trace')).toBe('LIMS');
    expect(deriveReportModule('srm_contract_stats')).toBe('SRM');
  });

  it('推导不出前缀时返回 null，交调用方决定兜底', () => {
    expect(deriveReportModule('summary')).toBeNull();
    expect(deriveReportModule('balance_sheet')).toBeNull();
    expect(deriveReportModule('   ')).toBeNull();
  });

  it('未归类模块的展示名走 i18n，不是裸模块码', () => {
    expect(getModuleLabel('QMS')).toBe('QMS');
    expect(getModuleLabel(UNCLASSIFIED_MODULE)).not.toBe(UNCLASSIFIED_MODULE);
  });
});

describe('getModuleFromReportType 不再把未知类型伪装成 RS', () => {
  it('目录命中时用记录里的模块', () => {
    expect(getModuleFromReportType('lims_sample_summary', REPORT_TYPE_CATALOG)).toBe('LIMS');
  });

  it('目录未登记但前缀可识别时按前缀归类', () => {
    expect(getModuleFromReportType('ehs_emergency_drill', REPORT_TYPE_CATALOG)).toBe('EHS');
  });

  it('既未登记也推导不出时归入未归类，而不是 RS', () => {
    expect(getModuleFromReportType('summary', REPORT_TYPE_CATALOG)).toBe(UNCLASSIFIED_MODULE);
    expect(getModuleFromReportType('balance_sheet', REPORT_TYPE_CATALOG)).toBe(UNCLASSIFIED_MODULE);
    expect(getModuleFromReportType('', REPORT_TYPE_CATALOG)).toBe(UNCLASSIFIED_MODULE);
  });

  it('类型名兜底为原始类型码，不回落到其它类型的名称', () => {
    expect(getReportTypeName('qms_defect_stats', REPORT_TYPE_CATALOG)).toBe(
      REPORT_TYPE_CATALOG.find((t) => t.type === 'qms_defect_stats')?.name
    );
    expect(getReportTypeName('summary', REPORT_TYPE_CATALOG)).toBe('summary');
  });
});
