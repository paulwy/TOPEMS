/**
 * GIS · 离线数据同步（/sync/positions/batch、/sync/evidence/batch）
 *
 * 后端 `svc/gis/src/modules/sync.rs`：
 * - `POST /sync/positions/batch`：整批同一 `device_id`，逐点落 `gis.device_location_records.position`（jsonb）；
 *   返回本次写入条数（`ApiResponse<usize>`）；
 * - `POST /sync/evidence/batch`：逐条取证插入 `gis.evidence_records`，按 `local_id` 回传结果
 *   （success / server_id / error），失败项不阻断其余项；整体返回 `SyncResponse`。
 * 两者都需要 `gis:geodata:write`。
 */
import { apiClient } from '@/api/client';
import type { ApiResponse } from '@/api/client';

export interface GisPositionItem {
  position: unknown;
  altitude?: number | null;
  speed?: number | null;
  heading?: number | null;
  accuracy?: number | null;
  battery_level?: number | null;
  timestamp: string;
}

export interface GisBatchPositionPayload {
  device_id: string;
  positions: GisPositionItem[];
}

export interface GisEvidenceUploadItem {
  local_id: string;
  title: string;
  evidence_type: string;
  position: unknown;
  file_url?: string | null;
  thumbnail_url?: string | null;
  duration?: number | null;
  file_size?: number | null;
  file_hash?: string | null;
  recorded_by: string;
  recorded_at: string;
  tags?: string[] | null;
  description?: string | null;
  metadata?: unknown;
}

export interface GisBatchEvidencePayload {
  evidence_list: GisEvidenceUploadItem[];
}

export interface GisSyncedEvidenceResult {
  local_id: string;
  server_id: string;
  success: boolean;
  error?: string | null;
}

export interface GisSyncResponse {
  synced_evidence: GisSyncedEvidenceResult[];
  synced_positions: number;
  errors: string[];
}

export const syncApi = {
  uploadPositions: (payload: GisBatchPositionPayload): Promise<ApiResponse<number>> =>
    apiClient.gis.post<number>('/sync/positions/batch', payload),

  uploadEvidence: (payload: GisBatchEvidencePayload): Promise<ApiResponse<GisSyncResponse>> =>
    apiClient.gis.post<GisSyncResponse>('/sync/evidence/batch', payload),
};

export default syncApi;
