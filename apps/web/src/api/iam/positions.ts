import apiClient from '../client';
import type { ApiResponse } from '../client';

/** 后端 `iam.positions`（`GET /iam/positions` 返回 `{success,data:[...]}`） */
export interface IamPosition {
  id: string;
  code: string;
  name: string;
  department_id?: string | null;
  description?: string | null;
}

/** 用户当前岗位（`GET /iam/users/{user_id}/positions` 返回 `{success,data:[...]}`） */
export type UserPosition = IamPosition;

/**
 * IAM 岗位分配（`svc/unified-core/src/modules/iam/user_position.rs`）。
 * 读门 `iam:read` / `unified-core:iam:position:read`；分配写门 `admin:iam:write`（batch 同）。
 */
export const positionApi = {
  list: async (): Promise<IamPosition[]> => {
    const res = (await apiClient.core.get('/iam/positions')) as unknown as ApiResponse<
      IamPosition[]
    >;
    return res.data ?? [];
  },

  userPositions: async (userId: string): Promise<UserPosition[]> => {
    const res = (await apiClient.core.get(
      `/iam/users/${userId}/positions`
    )) as unknown as ApiResponse<UserPosition[]>;
    return res.data ?? [];
  },

  /** POST /iam/users/{user_id}/positions，body `{position_id}`；幂等（ON CONFLICT DO NOTHING） */
  assign: (userId: string, positionId: string): Promise<ApiResponse<unknown>> =>
    apiClient.core.post(`/iam/users/${userId}/positions`, { position_id: positionId }),

  /** POST /iam/users/batch-positions，body `{user_ids:[], position_id}` */
  batchAssign: (userIds: string[], positionId: string): Promise<ApiResponse<unknown>> =>
    apiClient.core.post('/iam/users/batch-positions', {
      user_ids: userIds,
      position_id: positionId,
    }),
};
