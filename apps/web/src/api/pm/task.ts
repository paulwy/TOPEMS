import { apiClient } from '../client';

/** 后端 `CreateTaskRequest`（svc/pm/src/models/task.rs）：project_id 与 title 必填 */
export interface CreateTaskPayload {
  project_id: string;
  title: string;
  description?: string;
  status?: string;
  priority?: string;
  assignee?: string;
  start_date?: string;
  end_date?: string;
}

export const taskApi = {
  create: async (data: CreateTaskPayload) => {
    return apiClient.pm.post('/tasks', data);
  },
};
