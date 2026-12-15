import type { RfmSegment } from '@/api/crm';

type TranslateFunction = (key: string) => string;

export function getRfmSegmentLabel(
  t: TranslateFunction,
  segment: RfmSegment | string,
  fallback?: string
): string {
  const labelKey = `crm.rfm.segment_labels.${segment}`;
  const translated = t(labelKey);

  if (translated && translated !== labelKey) {
    return translated;
  }

  return fallback || segment;
}
