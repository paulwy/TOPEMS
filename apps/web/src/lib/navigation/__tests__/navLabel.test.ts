import { describe, it, expect } from 'vitest';
import { readableKeyLabel } from '@/i18n/keyTail';
import { resolveNavLabel, isI18nKey } from '../navLabel';

describe('readableKeyLabel', () => {
  it('去掉模块前缀并把连字符转成词首大写', () => {
    expect(readableKeyLabel('im.nav.im-contacts')).toBe('Contacts');
    expect(readableKeyLabel('scm.nav.scm-purchase-inquiry')).toBe('Purchase Inquiry');
    expect(readableKeyLabel('qms.nav.qms-eight-d')).toBe('Eight D');
  });

  it('无模块前缀时保留首词', () => {
    expect(readableKeyLabel('shared.header.logo')).toBe('Logo');
  });

  it('机器段 key 返回空串', () => {
    expect(readableKeyLabel('crm.nav.k12')).toBe('');
    expect(readableKeyLabel(undefined)).toBe('');
    expect(readableKeyLabel('')).toBe('');
  });
});

describe('isI18nKey', () => {
  it('识别带点号的 key', () => {
    expect(isI18nKey('im.nav.im-contacts')).toBe(true);
    expect(isI18nKey('master.moduleName')).toBe(true);
  });

  it('普通中文 / 英文文案不误判', () => {
    expect(isI18nKey('通讯录')).toBe(false);
    expect(isI18nKey('Contacts')).toBe(false);
    expect(isI18nKey('供应链管理')).toBe(false);
  });
});

describe('resolveNavLabel', () => {
  it('key 未加载时优先用一级模块名兜底，不露出原始 key', () => {
    // 测试环境不加载业务命名空间，等价于「资源未就绪」状态
    expect(resolveNavLabel('im.nav.im-contacts')).toBe('即时通讯');
    expect(resolveNavLabel('scm.nav.scm-purchase-inquiry')).toBe('供应链管理');
  });

  it('getter 返回的 key 本身不会被当成文案', () => {
    expect(resolveNavLabel('im.nav.im-contacts', 'im.nav.im-contacts')).toBe('即时通讯');
  });

  it('配置里的静态名称优先于模块兜底', () => {
    expect(resolveNavLabel('scm.nav.scm-supplier', '供应商管理')).toBe('供应商管理');
  });

  it('未登记的命名空间退到 key 末段人读化', () => {
    expect(resolveNavLabel('unknown.nav.purchase-order')).toBe('Purchase Order');
  });

  it('任何情况下都不返回带点号的原始 key', () => {
    const keys = ['im.nav.im-contacts', 'unknown.nav.order-list', 'crm.nav.k3'];
    keys.forEach((key) => {
      expect(resolveNavLabel(key, key)).not.toContain('.');
    });
  });
});
