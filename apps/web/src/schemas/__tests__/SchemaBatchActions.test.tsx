import { describe, it, expect, vi, beforeEach } from 'vitest';

import { getAlertSchema } from '../monitor/alert';
import { getLogSchema } from '../monitor/logs';
import { fixedAssetSchema } from '../finance/fixedAsset';
import { tenantUserSchema } from '../admin/tenantUser';

const h = vi.hoisted(() => ({
  ack: vi
    .fn()
    .mockResolvedValue({ success: true, data: { processed: 2, failed: 0, alert_ids: [] } }),
  resolve: vi
    .fn()
    .mockResolvedValue({ success: true, data: { processed: 1, failed: 0, alert_ids: [] } }),
  depreciate: vi.fn().mockResolvedValue({
    success: true,
    data: { depreciated_count: 1, skipped_count: 0, errors: [], period: '2026-12' },
  }),
  notifications: [] as any[],
  invalidated: [] as any[],
}));

vi.mock('@/api/monitor/alertBatch', () => ({
  alertBatchApi: { acknowledgeAlerts: h.ack, resolveAlerts: h.resolve },
}));

vi.mock('@/api/erp/core/fixedAsset', () => ({
  fixedAssetApi: { depreciate: h.depreciate },
}));

vi.mock('@/lib/reactQuery', () => ({
  queryClient: { invalidateQueries: (arg: any) => h.invalidated.push(arg) },
}));

vi.mock('@/store', () => ({
  useNotificationStore: {
    getState: () => ({ addNotification: (n: any) => h.notifications.push(n) }),
  },
}));

vi.mock('@/i18n', () => ({
  default: { t: (k: string) => k, language: 'zh' },
}));

const findBatch = (schema: any, key: string) =>
  (schema.batchActions ?? []).find((a: any) => a.key === key);

beforeEach(() => {
  h.ack.mockClear();
  h.resolve.mockClear();
  h.depreciate.mockClear();
  h.notifications.length = 0;
  h.invalidated.length = 0;
});

describe('schema 批量动作收口', () => {
  it('alert batch acknowledge/resolve hit the real batch endpoints and refresh the list', async () => {
    const schema = getAlertSchema();

    await findBatch(schema, 'batch-acknowledge').onClick(['a-1', 'a-2']);
    expect(h.ack).toHaveBeenCalledWith(['a-1', 'a-2']);
    expect(h.notifications.at(-1)?.type).toBe('success');

    await findBatch(schema, 'batch-resolve').onClick(['a-3']);
    expect(h.resolve).toHaveBeenCalledWith(['a-3']);
    expect(h.invalidated.at(-1)?.queryKey).toEqual(['monitor_alert']);
  });

  it('log schema no longer exposes a fake batch-delete (backend has no log delete)', () => {
    const schema = getLogSchema();
    expect(schema.batchActions ?? []).toHaveLength(0);
    expect(schema.list?.selectable).toBeFalsy();
    expect(schema.actions).toEqual(['detail']);
  });

  it('fixed-asset batch depreciation calls POST /fixed-assets/depreciate with current period', async () => {
    await findBatch(fixedAssetSchema, 'depreciate').onClick(['fa-1']);

    expect(h.depreciate).toHaveBeenCalledWith(
      expect.objectContaining({
        period: expect.stringMatching(/^\d{4}-\d{2}$/),
        asset_ids: ['fa-1'],
      })
    );
    expect(h.notifications.at(-1)?.type).toBe('success');
  });

  it('tenant user role column is read-only (no inline empty select)', () => {
    const roleField = tenantUserSchema.fields?.find((f: any) => f.name === 'role');
    expect(roleField?.renderCell?.({ role: 'admin' })).toBeTruthy();
    expect(roleField?.renderCell?.({ role: 'admin' }).props?.onChange).toBeUndefined();
  });
});
