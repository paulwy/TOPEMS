// 报表类型目录（前端声明式分类表）
// ============================================================================
// 这里维护的是「平台报表类型 → 所属模块」的静态分类，用于报表中心的模块筛选、
// 类型筛选与模块统计。它是一张声明式的 taxonomy，不是从后端拉取的业务数据：
//
// - 后端 bi.reports / bi.report_templates 的 report_type 是自由文本，没有枚举约束，
//   库里可能存在本表未登记的类型（例如迁移种子里的 `summary`、财务侧的
//   `balance_sheet` / `income_statement`）。
// - 因此本表必须按「命中即用、未命中不猜」处理：未登记的类型走
//   deriveReportModule() 的命名空间前缀推导，推导不出就落到 UNCLASSIFIED_MODULE，
//   绝不再回退成 RS（旧实现 `return type?.module || 'RS'` 会把未知类型伪装成 RS，
//   既标错 chip，也让这类报表在任何模块筛选下都消失）。
// - 新增报表类型时在此登记；只在单侧登记而不进本表的类型仍能被前缀识别。

import i18n from '@/i18n';
import type { ReportTypeInfo } from '@/api/bi/report';

/** 未登记且无法按前缀推导时归属的模块码。 */
export const UNCLASSIFIED_MODULE = 'OTHER';

/**
 * 命名空间前缀 → 模块码。
 *
 * report_type 约定以模块前缀命名（`<module>_<subject>`），这是后端各模块自建报表
 * 类型的既有约定（`rs_` / `lims_` / `qms_` / `ehs_` / `srm_` / `pdm_`）。前缀推导
 * 只在目录未登记时作为兜底，命中目录时以目录记录为准。
 */
export const REPORT_MODULE_PREFIXES: ReadonlyArray<readonly [string, string]> = [
  ['rs_', 'RS'],
  ['lims_', 'LIMS'],
  ['qms_', 'QMS'],
  ['ehs_', 'EHS'],
  ['srm_', 'SRM'],
  ['pdm_', 'PDM'],
];

export const REPORT_TYPE_CATALOG: ReportTypeInfo[] = [
  { type: 'rs_project_progress', name: i18n.t('pages.index.k0'), module: 'RS' },
  { type: 'rs_experiment_record', name: i18n.t('pages.index.k1'), module: 'RS' },
  { type: 'lims_inspection_stats', name: i18n.t('pages.index.k2'), module: 'LIMS' },
  { type: 'lims_sample_summary', name: i18n.t('pages.index.k3'), module: 'LIMS' },
  { type: 'qms_quality_analysis', name: i18n.t('pages.index.k4'), module: 'QMS' },
  { type: 'qms_defect_stats', name: i18n.t('pages.index.k5'), module: 'QMS' },
  { type: 'ehs_safety_check', name: i18n.t('pages.index.k6'), module: 'EHS' },
  { type: 'ehs_risk_assessment', name: i18n.t('pages.index.k7'), module: 'EHS' },
  { type: 'srm_supplier_eval', name: i18n.t('pages.index.k8'), module: 'SRM' },
  { type: 'srm_purchase_stats', name: i18n.t('pages.index.k9'), module: 'SRM' },
  { type: 'pdm_production_stats', name: i18n.t('pages.index.k10'), module: 'PDM' },
  { type: 'pdm_process_summary', name: i18n.t('pages.index.k11'), module: 'PDM' },
];

/** 目录覆盖的模块码（去重、保持登记顺序）。 */
export const REPORT_MODULES: string[] = Array.from(
  new Set(REPORT_TYPE_CATALOG.map((t) => t.module))
);

/**
 * 按 report_type 的模块前缀推导模块码；推导不出返回 null（由调用方决定兜底）。
 *
 * 不返回 UNCLASSIFIED_MODULE 是为了让调用方能区分「推导出 OTHER」与「推不出来」，
 * 也便于单测直接断言前缀识别能力。
 */
export const deriveReportModule = (reportType: string): string | null => {
  const code = reportType.trim().toLowerCase();
  if (!code) return null;
  for (const [prefix, module] of REPORT_MODULE_PREFIXES) {
    if (code.startsWith(prefix)) return module;
  }
  return null;
};

/** 模块码的展示名：未归类模块走 i18n，其余模块码本身即缩写（中英一致）。 */
export const getModuleLabel = (module: string): string =>
  module === UNCLASSIFIED_MODULE ? i18n.t('pages.report_page.module_unclassified') : module;
