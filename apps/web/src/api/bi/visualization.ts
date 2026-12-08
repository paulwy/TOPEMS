import apiClient from '../client';

export async function rollUp(data: Record<string, unknown>) {
  return await apiClient.bi.post('/drilldown/roll-up', data);
}
