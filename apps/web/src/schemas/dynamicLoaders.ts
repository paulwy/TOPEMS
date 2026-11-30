/**
 * 各业务模块通用的"动态下拉"数据源 loader。
 *
 * 背景：大量 schema 里的 *_id 字段是裸文本框（要求用户手填 UUID）或空下拉，
 * 新建弹窗实际上填不出合法值。这里按权威来源集中提供选项 loader，schema 只需：
 *
 *   dynamicOptions: [{ field: 'supplier_id', queryKey: [...], loader: loadSrmSupplierOptions }]
 *
 * 响应体形状各服务不统一（srm 是 data.suppliers、scm/mes 多为 data.items），
 * 统一在这里抹平，避免每个 schema 各写一份踩一遍坑。
 */
import { srmApi } from '@/api/srm';
import { supplierApi } from '@/api/scm/supplier';
import { purchaseOrderApi } from '@/api/scm/purchaseOrder';
import { purchaseInquiryApi } from '@/api/scm/inquiry';
import { purchaseContractApi } from '@/api/scm/purchaseContract';
import { employeeApi } from '@/api/hrm';
import { productionOrderApi } from '@/api/mes/productionOrder';
import apiClient from '@/api/client';
import { projectApi } from '@/api/rd/project';
import { buildApi } from '@/api/rd/build';
import { formulaApi } from '@/api/rd/formula';
import { sampleApi as limsSampleApi } from '@/api/lims/sample';
import { customerApi as crmCustomerApi } from '@/api/crm/customer';

export interface SelectOption {
  value: string;
  label: string;
}

type Row = Record<string, unknown>;

function pickRows(payload: unknown, keys: string[]): Row[] {
  if (Array.isArray(payload)) return payload as Row[];
  if (!payload || typeof payload !== 'object') return [];
  const obj = payload as Record<string, unknown>;
  for (const key of keys) {
    const value = obj[key];
    if (Array.isArray(value)) return value as Row[];
    if (value && typeof value === 'object') {
      const nested = pickRows(value, keys);
      if (nested.length > 0) return nested;
    }
  }
  return [];
}

function toOptions(rows: Row[], labelKeys: string[]): SelectOption[] {
  return rows
    .filter((row) => typeof row.id === 'string' && row.id)
    .map((row) => {
      const label = labelKeys.map((k) => row[k]).find((v) => typeof v === 'string' && v.trim());
      return { value: row.id as string, label: (label as string) || (row.id as string) };
    });
}

/** SRM 供应商（srm.suppliers） */
export async function loadSrmSupplierOptions(): Promise<SelectOption[]> {
  const res = await srmApi.listSuppliers();
  return toOptions(pickRows((res as { data?: unknown })?.data, ['suppliers', 'items']), [
    'name',
    'name_en',
    'supplier_no',
  ]);
}

/** SCM 供应商（scm 自己的供应商台账） */
async function fetchScmSupplierOptions(search?: string): Promise<SelectOption[]> {
  // T46：后端 page_size 上限 100，而供应商常有 200+ 家 —— 只取第一页会让编辑表单里
  // "找不到某家供应商"。这里不带搜索词时翻页取全量（上限 300），带搜索词时按名称过滤。
  const pageSize = 100;
  const collect = async (page: number) => {
    const res = await supplierApi.list({
      page,
      page_size: pageSize,
      ...(search ? { search } : {}),
    });
    const data = (res as { data?: unknown })?.data;
    const rows = pickRows(data, ['items', 'suppliers']);
    const total =
      (data as { total?: number } | undefined)?.total ??
      (data as { total_count?: number } | undefined)?.total_count ??
      0;
    return { rows, total };
  };

  const first = await collect(1);
  let rows = first.rows;
  if (!search && first.rows.length >= pageSize && first.total > pageSize) {
    const pages = Math.min(Math.ceil(Math.min(first.total, 300) / pageSize), 3);
    for (let page = 2; page <= pages; page += 1) {
      const next = await collect(page);
      if (next.rows.length === 0) break;
      rows = rows.concat(next.rows);
    }
  }
  return toOptions(rows, ['name', 'short_name', 'supplier_no']);
}

/** 动态下拉（不接收搜索词，拉全量，供 schema.dynamicOptions 使用） */
export async function loadScmSupplierOptions(): Promise<SelectOption[]> {
  return fetchScmSupplierOptions();
}

/** 可搜索下拉（autocomplete 用，按名称关键字查询） */
export async function loadScmSupplierOptionsBySearch(search: string): Promise<SelectOption[]> {
  return fetchScmSupplierOptions(search);
}

/** SCM 采购订单（送货预约要挂到具体订单上） */
export async function loadScmPurchaseOrderOptions(): Promise<SelectOption[]> {
  const res = await purchaseOrderApi.list({ page: 1, page_size: 200 });
  return toOptions(pickRows((res as { data?: unknown })?.data, ['items', 'orders']), [
    'order_number',
    'order_no',
  ]);
}

/** SCM 采购合同（T50：订单挂合同，标签用「合同号 · 标题」） */
export async function loadScmPurchaseContractOptions(): Promise<SelectOption[]> {
  const res = await purchaseContractApi.list({ page: 1, page_size: 200 });
  const rows = pickRows((res as { data?: unknown })?.data, ['items', 'contracts']);
  return rows
    .filter((row) => typeof row.id === 'string' && row.id)
    .map((row) => {
      const no = typeof row.contract_no === 'string' ? row.contract_no : '';
      const title = typeof row.title === 'string' ? row.title : '';
      const label = [no, title].filter(Boolean).join(' · ') || (row.id as string);
      return { value: row.id as string, label };
    });
}

/** SRM 询价单（srm.inquiries）：报价必须挂在一张询价上 */
export async function loadSrmInquiryOptions(): Promise<SelectOption[]> {
  const res = await srmApi.listInquiries();
  return toOptions(pickRows((res as { data?: unknown })?.data, ['items', 'inquiries']), [
    'inquiry_no',
    'title',
  ]);
}

/** SCM 询价单（scm.purchase_inquiries）：比价/报价可挂已发布或已完成的询价 */
export async function loadScmInquiryOptions(): Promise<SelectOption[]> {
  const [active, completed] = await Promise.all([
    purchaseInquiryApi.list({ page: 1, pageSize: 200, status: 'active' }),
    purchaseInquiryApi.list({ page: 1, pageSize: 200, status: 'completed' }),
  ]);
  const rows: Row[] = [
    ...((active.data?.items ?? []) as unknown as Row[]),
    ...((completed.data?.items ?? []) as unknown as Row[]),
  ];
  return rows
    .filter((row) => typeof row.id === 'string' && row.id)
    .map((row) => {
      const no = typeof row.inquiry_no === 'string' ? row.inquiry_no : '';
      const title = typeof row.title === 'string' ? row.title : '';
      return { value: row.id as string, label: no ? `${no} · ${title}` : title };
    });
}

/** HRM 员工（hrm.employees） */
export async function loadHrmEmployeeOptions(): Promise<SelectOption[]> {
  const res = await employeeApi.list({ page: 1, page_size: 200 });
  return toOptions(pickRows((res as { data?: unknown })?.data, ['items', 'employees']), [
    'name',
    'employee_no',
  ]);
}

/** MES 生产订单（mes.production_orders）：工单类外键必需 */
export async function loadMesOrderOptions(): Promise<SelectOption[]> {
  const res = await productionOrderApi.list({ page: 1, page_size: 200 });
  return toOptions(pickRows((res as { data?: unknown })?.data, ['orders', 'items']), [
    'order_no',
    'order_number',
    'product_name',
  ]);
}

/** MES 工序（mes.production_processes）：排程/报工要挂到具体工序 */
export async function loadMesProcessOptions(): Promise<SelectOption[]> {
  const res = await apiClient.mes.get('/processes?page=1&page_size=200');
  return toOptions(pickRows((res as { data?: unknown })?.data, ['processes', 'items']), [
    'process_code',
    'process_no',
    'process_name',
  ]);
}

/** MES 工位（mes.work_stations）：工号 + 名称 */
export async function loadMesWorkstationOptions(): Promise<SelectOption[]> {
  const res = await apiClient.mes.get('/workstations?page=1&page_size=200');
  return toOptions(pickRows((res as { data?: unknown })?.data, ['workstations', 'items']), [
    'name',
    'station_no',
  ]);
}

/** PDM 工序（pdm.pdm_production_processes）：工序步骤必须挂在真实工序上 */
export async function loadPdmProcessOptions(): Promise<SelectOption[]> {
  const res = await apiClient.pdm.get('/production-processes?page=1&page_size=200');
  return toOptions(pickRows((res as { data?: unknown })?.data, ['processes', 'items']), [
    'process_no',
    'name',
  ]);
}

/** RD 项目（rd.projects）：项目/工单类外键 */
export async function loadRdProjectOptions(): Promise<SelectOption[]> {
  const res = await projectApi.listProjects({ page: 1, page_size: 200 });
  return toOptions(pickRows((res as { data?: unknown })?.data, ['projects', 'items']), [
    'code',
    'name',
  ]);
}

/** RD 构建（rd.builds）：部署/发布要挂到具体构建上 */
export async function loadRdBuildOptions(): Promise<SelectOption[]> {
  const res = await buildApi.listBuilds({ page: 1, page_size: 200 });
  return toOptions(pickRows((res as { data?: unknown })?.data, ['items', 'builds']), [
    'build_no',
    'branch',
  ]);
}

/** RD 配方（rd.formulas）：发布/评审要选具体配方 */
export async function loadRdFormulaOptions(): Promise<SelectOption[]> {
  const res = await formulaApi.listFormulas({ page: 1, page_size: 200 });
  return toOptions(pickRows((res as { data?: unknown })?.data, ['items', 'formulas']), [
    'code',
    'name',
  ]);
}

/** LIMS 样品（lims.samples）：检验任务必须挂一个真实样品 */
export async function loadLimsSampleOptions(): Promise<SelectOption[]> {
  const res = await limsSampleApi.listSamples({ page: 1, page_size: 200 });
  // 该接口 data 是裸数组，pickRows 已能直接吃
  return toOptions(pickRows((res as { data?: unknown })?.data, ['samples', 'items']), [
    'sample_no',
    'sample_name',
  ]);
}

/** LIMS 仪器（lims.instruments）：仪器维护记录必须挂真实仪器 */
export async function loadLimsInstrumentOptions(): Promise<SelectOption[]> {
  const res = await apiClient.lims.get('/instruments?page=1&page_size=200');
  // 该接口 data 是裸数组，字段是 instrument_no / name（不是 code）
  return toOptions(pickRows((res as { data?: unknown })?.data, ['items', 'instruments']), [
    'instrument_no',
    'name',
  ]);
}

/** CRM 客户（crm.customers）：退换货 / 互动 / 推荐都要挂客户 */
export async function loadCrmCustomerOptions(): Promise<SelectOption[]> {
  const res = await crmCustomerApi.list({ page: 1, page_size: 200 });
  return toOptions(pickRows((res as { data?: unknown })?.data, ['items', 'customers']), [
    'name',
    'name_en',
    'code',
  ]);
}

/** WMS 库位（wms.locations）：序列号/移库等要选具体库位 */
export async function loadWmsLocationOptions(): Promise<SelectOption[]> {
  const res = await apiClient.wms.get('/locations?page=1&page_size=200');
  return toOptions(pickRows((res as { data?: unknown })?.data, ['items', 'locations']), [
    'location_code',
    'location_name',
  ]);
}

/** WMS 仓库（wms.warehouses）：退换货入库仓 */
export async function loadWmsWarehouseOptions(): Promise<SelectOption[]> {
  const res = await apiClient.wms.get('/warehouses?page=1&page_size=200');
  return toOptions(pickRows((res as { data?: unknown })?.data, ['warehouses', 'items']), [
    'name',
    'code',
  ]);
}

/** HRM 部门（hrm.departments）：报销/预算等部门外键 */
export async function loadHrmDepartmentOptions(): Promise<SelectOption[]> {
  const res = await apiClient.hrm.get('/departments?page=1&page_size=200');
  return toOptions(pickRows((res as { data?: unknown })?.data, ['items', 'departments']), [
    'name',
    'code',
  ]);
}

/** ERP 物料（erp.materials）：库存/库存调整的 material_id 外键 */
export async function loadErpMaterialOptions(): Promise<SelectOption[]> {
  const res = await apiClient.erp.get('/materials?page=1&page_size=200');
  return toOptions(pickRows((res as { data?: unknown })?.data, ['items', 'materials']), [
    'name',
    'code',
  ]);
}

/** PDM 产品（pdm.products）：BOM / 批次 / 配方的 product_id 外键 */
export async function loadPdmProductOptions(): Promise<SelectOption[]> {
  const res = await apiClient.pdm.get('/products?page=1&page_size=200');
  return toOptions(pickRows((res as { data?: unknown })?.data, ['products', 'items']), [
    'name',
    'product_no',
  ]);
}

/** HRM 公司（hrm.companies）：期初余额 company_id 等公司外键 */
export async function loadHrmCompanyOptions(): Promise<SelectOption[]> {
  const res = await apiClient.hrm.get('/companies?page=1&page_size=200');
  return toOptions(pickRows((res as { data?: unknown })?.data, ['items', 'companies']), [
    'name',
    'short_name',
  ]);
}

/** PM 项目：合同/任务等跨域外键统一走这里（origin/main 的一次合并误删，此处恢复） */
export async function loadPmProjectOptions(): Promise<SelectOption[]> {
  const res = await apiClient.pm.get('/projects?page=1&page_size=200');
  return toOptions(pickRows((res as { data?: unknown })?.data, ['items', 'projects']), [
    'name',
    'code',
  ]);
}

/** SCM 来料通知（scm.incoming_notices）：来料检验必须挂在一张通知上 */
export async function loadScmIncomingNoticeOptions(): Promise<SelectOption[]> {
  const res = await apiClient.scm.get('/incoming-notices?page=1&page_size=200');
  return toOptions(pickRows((res as { data?: unknown })?.data, ['notices', 'items']), [
    'notice_number',
    'notice_no',
  ]);
}

/** EHS 体检计划（ehs.qa_ehs_health_exam_plans）：体检记录挂计划外键 */
export async function loadEhsCheckPlanOptions(): Promise<SelectOption[]> {
  const res = await apiClient.ehs.get('/occupational-health/check-plans');
  return toOptions(pickRows((res as { data?: unknown })?.data, ['items', 'plans']), [
    'title',
    'plan_no',
  ]);
}

/** 危险品下拉（出入库流水 / MSDS 关联 material_id）。 */
export async function loadEhsHazardousMaterialOptions(): Promise<SelectOption[]> {
  const res = await apiClient.ehs.get('/hazardous-materials');
  return toOptions(pickRows((res as { data?: unknown })?.data, ['items', 'materials']), [
    'name',
    'material_no',
  ]);
}

/** 职业病危害因素下拉（检测记录关联 factor_id）。 */
export async function loadEhsHazardFactorOptions(): Promise<SelectOption[]> {
  const res = await apiClient.ehs.get('/occupational-diseases/factors');
  return toOptions(pickRows((res as { data?: unknown })?.data, ['items', 'factors']), [
    'name',
    'factor_no',
  ]);
}

/**
 * 字典行 → 下拉项。
 *
 * `valueKey` 决定落库值（历史数据口径），`inactive` 项不进下拉但历史值仍可显示。
 */
function toDictOptions(rows: Row[], valueKey: 'name' | 'code'): SelectOption[] {
  return rows
    .filter((row) => row.status !== 'inactive')
    .map((row) => {
      const value = [row[valueKey], row.name, row.code].find(
        (v) => typeof v === 'string' && v.trim()
      ) as string | undefined;
      const label = [row.name, row.code].find((v) => typeof v === 'string' && v.trim()) as
        string | undefined;
      return value ? { value, label: label || value } : null;
    })
    .filter((o): o is SelectOption => o !== null);
}

/** 环境监测类型下拉（后端字典 ehs.qa_ehs_env_monitor_types，历史数据存中文名）。 */
export async function loadEhsMonitorTypes(): Promise<SelectOption[]> {
  const res = await apiClient.ehs.get('/environmental-compliance/monitoring/types');
  return toDictOptions(pickRows((res as { data?: unknown })?.data, ['items', 'types']), 'name');
}

/** 环保法规分类下拉（后端字典 ehs.qa_ehs_env_regulation_categories，历史数据存 code）。 */
export async function loadEhsRegulationCategories(): Promise<SelectOption[]> {
  const res = await apiClient.ehs.get('/environmental-compliance/regulations/categories');
  return toDictOptions(
    pickRows((res as { data?: unknown })?.data, ['items', 'categories']),
    'code'
  );
}

/** 应急预案分类下拉（后端字典 ehs.qa_ehs_plan_categories，历史数据存 code）。 */
export async function loadEhsPlanCategories(): Promise<SelectOption[]> {
  const res = await apiClient.ehs.get('/emergency-plans/categories');
  return toDictOptions(
    pickRows((res as { data?: unknown })?.data, ['items', 'categories']),
    'code'
  );
}
