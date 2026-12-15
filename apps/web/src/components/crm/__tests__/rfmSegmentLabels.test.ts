import { describe, expect, it, vi } from 'vitest';

import { getRfmSegmentLabel } from '../rfmSegmentLabels';

describe('getRfmSegmentLabel', () => {
  it('优先返回本地化标签', () => {
    const t = vi.fn((key: string) =>
      key === 'crm.rfm.segment_labels.champion' ? '重要价值客户' : key
    );

    expect(getRfmSegmentLabel(t, 'champion')).toBe('重要价值客户');
    expect(t).toHaveBeenCalledWith('crm.rfm.segment_labels.champion');
  });

  it('缺少翻译时使用后端 label，再退回编码', () => {
    const t = vi.fn((key: string) => key);

    expect(getRfmSegmentLabel(t, 'champion', '后端标签')).toBe('后端标签');
    expect(getRfmSegmentLabel(t, 'unknown_segment')).toBe('unknown_segment');
  });
});
