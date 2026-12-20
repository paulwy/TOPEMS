import type { InventoryItem } from '../../api/mobile/inventory';

type Translate = (key: string) => string;

const INVENTORY_STATUS_KEYS: Record<string, string> = {
  normal: 'mobile.mobile_inventory_page.k29',
  low_stock: 'mobile.mobile_inventory_page.k30',
  out_of_stock: 'mobile.mobile_inventory_page.k31',
  frozen: 'mobile.mobile_inventory_page.k32',
  pending: 'mobile.mobile_inventory_page.pending_quality',
  in_progress: 'mobile.mobile_inventory_page.k34',
  completed: 'mobile.mobile_inventory_page.k35',
  qualified: 'mobile.mobile_inventory_page.qualified',
  unqualified: 'mobile.mobile_inventory_page.unqualified',
  pending_quality: 'mobile.mobile_inventory_page.pending_quality',
  quality_pending: 'mobile.mobile_inventory_page.pending_quality',
};

function humanizeStatus(status: string): string {
  const normalized = status.replace(/[_-]+/g, ' ').trim().toLowerCase();
  if (!normalized) return '';
  return normalized.charAt(0).toUpperCase() + normalized.slice(1);
}

export function getInventoryStatusLabel(status: string, t: Translate): string {
  const key = INVENTORY_STATUS_KEYS[status];
  if (key) return t(key);
  return humanizeStatus(status) || t('mobile.mobile_inventory_page.status_unknown');
}

export function getInventoryLocationLabel(
  item: Pick<InventoryItem, 'location' | 'location_name' | 'location_code' | 'location_id'>,
  t: Translate
): string {
  const locationName = item.location_name?.trim();
  if (locationName) return locationName;

  const locationCode = item.location_code?.trim();
  if (locationCode) return locationCode;

  const legacyLocation = item.location?.trim();
  if (legacyLocation) return legacyLocation;

  const locationId = item.location_id?.trim();
  if (locationId) return locationId;

  return t('pages.mobile_inventory_page.unassigned_location');
}
