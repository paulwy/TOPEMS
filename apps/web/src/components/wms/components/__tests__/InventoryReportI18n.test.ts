import { describe, expect, it } from 'vitest';

import zhWms from '@/i18n/locales/zh/wms.json';
import enWms from '@/i18n/locales/en/wms.json';

type LocaleValue = string | Record<string, unknown>;
type LocaleDictionary = Record<string, LocaleValue>;

const flatten = (input: LocaleDictionary, prefix = ''): Record<string, string> => {
  const result: Record<string, string> = {};

  for (const [key, value] of Object.entries(input)) {
    const fullKey = prefix ? `${prefix}.${key}` : key;

    if (typeof value === 'string') {
      result[fullKey] = value;
    } else if (value && typeof value === 'object' && !Array.isArray(value)) {
      Object.assign(result, flatten(value as LocaleDictionary, fullKey));
    }
  }

  return result;
};

const zhInventoryReport = flatten(zhWms as LocaleDictionary);
const enInventoryReport = flatten(enWms as LocaleDictionary);

const expectedZhLabels: Record<string, string> = {
  'wms.inventory_report_page.title': '库存报表',
  'wms.inventory_report_page.subtitle': '库存数量、价值、周转与预警分析',
  'wms.inventory_report_page.field_warehouse_count': '仓库数',
  'wms.inventory_report_page.field_material_types': '物料种类',
  'wms.inventory_report_page.field_total_quantity': '库存总量',
  'wms.inventory_report_page.field_total_value': '库存总价值',
  'wms.inventory_report_page.field_out_of_stock_items': '缺货物料',
  'wms.inventory_report_page.field_low_stock_items': '低库存物料',
  'wms.inventory_report_page.field_avg_turnover_days': '平均周转天数',
  'wms.inventory_report_page.unit_day': '天',
  'wms.inventory_report_page.field_turnover_rate': '周转率',
  'wms.inventory_report_page.unit_times_per_year': '次/年',
  'wms.inventory_report_page.section_alert_overview': '预警概览',
  'wms.inventory_report_page.alert_low_stock': '低库存',
  'wms.inventory_report_page.alert_out_of_stock': '缺货',
  'wms.inventory_report_page.alert_overstock': '积压',
};

const expectedEnLabels: Record<string, string> = {
  'wms.inventory_report_page.title': 'Inventory Report',
  'wms.inventory_report_page.subtitle': 'Inventory quantity, value, turnover and alert analysis',
  'wms.inventory_report_page.field_warehouse_count': 'Warehouse Count',
  'wms.inventory_report_page.field_material_types': 'Material Types',
  'wms.inventory_report_page.field_total_quantity': 'Total Quantity',
  'wms.inventory_report_page.field_total_value': 'Total Inventory Value',
  'wms.inventory_report_page.field_out_of_stock_items': 'Out-of-stock Items',
  'wms.inventory_report_page.field_low_stock_items': 'Low-stock Items',
  'wms.inventory_report_page.field_avg_turnover_days': 'Average Turnover Days',
  'wms.inventory_report_page.unit_day': 'days',
  'wms.inventory_report_page.field_turnover_rate': 'Turnover Rate',
  'wms.inventory_report_page.unit_times_per_year': 'times/year',
  'wms.inventory_report_page.section_alert_overview': 'Alert Overview',
  'wms.inventory_report_page.alert_low_stock': 'Low Stock',
  'wms.inventory_report_page.alert_out_of_stock': 'Out of Stock',
  'wms.inventory_report_page.alert_overstock': 'Overstock',
};

describe('库存报表文案', () => {
  it.each(Object.entries(expectedZhLabels))('中文 key %s 使用可读业务文案', (key, expected) => {
    expect(zhInventoryReport[key]).toBe(expected);
  });

  it.each(Object.entries(expectedEnLabels))('英文 key %s 使用可读业务文案', (key, expected) => {
    expect(enInventoryReport[key]).toBe(expected);
  });

  it('不再暴露机翻占位片段', () => {
    const inventoryKeys = Object.keys(zhInventoryReport).filter((key) =>
      key.startsWith('wms.inventory_report_page.')
    );

    for (const key of inventoryKeys) {
      expect(zhInventoryReport[key]).not.toMatch(
        /字段|types|quantity|avgturnover|unittimes|colsku|distribution标题|currency|失败\d|副标题/
      );
    }
  });
});
