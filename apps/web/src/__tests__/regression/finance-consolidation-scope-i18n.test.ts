import { describe, expect, it } from 'vitest';

import zhFinance from '@/i18n/locales/zh/finance.json';
import enFinance from '@/i18n/locales/en/finance.json';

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

const zh = flatten(zhFinance as LocaleDictionary);
const en = flatten(enFinance as LocaleDictionary);

const expectedZh: Record<string, string> = {
  'finance.consolidation_scope_page.no_scopes': '暂无合并范围',
  'finance.consolidation_scope_page.code_1': '公司编码',
  'finance.consolidation_scope_page.name_1': '公司名称',
  'finance.consolidation_scope_page.no_companies': '暂无纳入公司',
  'finance.consolidation_scope_page.list_1': '公司列表加载失败',
  'finance.consolidation_scope_page.action_rule': '合并规则',
  'finance.consolidation_scope_page.action_add_company': '添加公司',
  'finance.consolidation_scope_page.no_rules_hint': '暂无合并规则',
  'finance.consolidation_scope_page.no_transactions_hint': '暂无抵销分录',
  'finance.consolidation_scope_page.select_scope_prompt': '请选择左侧合并范围查看详情',
};

const expectedEn: Record<string, string> = {
  'finance.consolidation_scope_page.no_scopes': 'No consolidation scopes',
  'finance.consolidation_scope_page.code_1': 'Company Code',
  'finance.consolidation_scope_page.name_1': 'Company Name',
  'finance.consolidation_scope_page.no_companies': 'No companies',
  'finance.consolidation_scope_page.list_1': 'Failed to load company list',
  'finance.consolidation_scope_page.action_rule': 'Consolidation Rules',
  'finance.consolidation_scope_page.action_add_company': 'Add Company',
  'finance.consolidation_scope_page.no_rules_hint': 'No consolidation rules',
  'finance.consolidation_scope_page.no_transactions_hint': 'No elimination entries',
  'finance.consolidation_scope_page.select_scope_prompt':
    'Select a consolidation scope to view details',
};

describe('合并范围文案', () => {
  it.each(Object.entries(expectedZh))('中文 %s 使用业务文案', (key, expected) => {
    expect(zh[key]).toBe(expected);
  });

  it.each(Object.entries(expectedEn))('英文 %s 使用业务文案', (key, expected) => {
    expect(en[key]).toBe(expected);
  });

  it('不再暴露机翻占位片段', () => {
    const keys = Object.keys(zh).filter((key) =>
      key.startsWith('finance.consolidation_scope_page.')
    );

    for (const key of keys) {
      expect(zh[key]).not.toMatch(
        /否|scopeprompt|ruleshint|transactionshint|companies|代码\d|名称\d|操作添加|保存rule|操作rule/
      );
    }
  });
});
