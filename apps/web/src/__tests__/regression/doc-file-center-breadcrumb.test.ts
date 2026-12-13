import { beforeAll, describe, expect, it } from 'vitest';

import { navigationRegistryV2 } from '@/lib/navigation';
import i18n, { ensureLanguageLoaded, ensureNamespacesLoaded } from '@/i18n';
import zhDoc from '@/i18n/locales/zh/doc.json';
import enDoc from '@/i18n/locales/en/doc.json';
import zhNav from '@/i18n/locales/zh/nav.json';
import enNav from '@/i18n/locales/en/nav.json';

describe('文件中心面包屑导航文案', () => {
  beforeAll(async () => {
    await ensureLanguageLoaded('zh');
    await ensureNamespacesLoaded(['doc']);
    await i18n.changeLanguage('zh');
  });

  it('registry 命中 /doc/file-center 且中文标题可解析', () => {
    const item = navigationRegistryV2.findNavItemByPath('/doc/file-center');

    expect(item).toBeDefined();
    expect(item?.code).toBe('doc-file-center');
    expect(item?.labelKey).toBe('doc.nav.doc-file-center');
    expect(item?.label).toBe('文件中心');
    expect(i18n.t('doc.nav.doc-file-center')).toBe('文件中心');
    expect(i18n.t('doc.nav.doc-file-center_desc')).toBe('文件存储、共享与权限管理');
  });

  it('中英文业务命名空间和导航字典均提供文件中心标题和描述', () => {
    const zhNavLabels = (zhNav as { doc?: { nav?: Record<string, string> } }).doc?.nav;
    const enNavLabels = (enNav as { doc?: { nav?: Record<string, string> } }).doc?.nav;

    expect(zhDoc['doc.nav.doc-file-center']).toBe('文件中心');
    expect(zhDoc['doc.nav.doc-file-center_desc']).toBe('文件存储、共享与权限管理');
    expect(enDoc['doc.nav.doc-file-center']).toBe('File Center');
    expect(enDoc['doc.nav.doc-file-center_desc']).toBe(
      'Manage file storage, sharing, and permissions'
    );
    expect(zhNavLabels?.['doc-file-center']).toBe('文件中心');
    expect(zhNavLabels?.['doc-file-center_desc']).toBe('文件存储、共享与权限管理');
    expect(enNavLabels?.['doc-file-center']).toBe('File Center');
    expect(enNavLabels?.['doc-file-center_desc']).toBe(
      'Manage file storage, sharing, and permissions'
    );
  });
});
