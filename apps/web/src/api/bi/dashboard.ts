import apiClient from '../client';
import type { Dashboard, DashboardTemplate } from './types';

export async function fetchDashboards() {
  return await apiClient.bi.get('/dashboard');
}

export async function fetchDashboard(id: string) {
  return await apiClient.bi.get(`/dashboard/${id}`);
}

export async function createDashboard(data: Partial<Dashboard>) {
  return await apiClient.bi.post('/dashboard', data);
}

export async function updateDashboard(id: string, data: Partial<Dashboard>) {
  return await apiClient.bi.put(`/dashboard/${id}`, data);
}

export async function deleteDashboard(id: string) {
  return await apiClient.bi.delete(`/dashboard/${id}`);
}

export async function cloneDashboard(id: string) {
  return await apiClient.bi.post(`/dashboard/${id}/clone`);
}

export async function fetchPublicDashboards() {
  return await apiClient.bi.get('/dashboard/public');
}

export async function fetchUserDashboards(ownerId: string) {
  return await apiClient.bi.get(`/dashboard/user/${ownerId}`);
}

export async function fetchDashboardTemplates() {
  return await apiClient.bi.get('/dashboard/template');
}

export async function fetchDashboardTemplate(id: string) {
  return await apiClient.bi.get(`/dashboard/template/${id}`);
}

export async function createDashboardTemplate(data: Partial<DashboardTemplate>) {
  return await apiClient.bi.post('/dashboard/template', data);
}

export async function updateDashboardTemplate(id: string, data: Partial<DashboardTemplate>) {
  return await apiClient.bi.put(`/dashboard/template/${id}`, data);
}

export async function deleteDashboardTemplate(id: string) {
  return await apiClient.bi.delete(`/dashboard/template/${id}`);
}

export async function createDashboardFromTemplate(templateId: string, data: Partial<Dashboard>) {
  return await apiClient.bi.post(`/dashboard/template/${templateId}/create`, data);
}

export async function setAutoRefresh(id: string, data: Record<string, unknown>) {
  return await apiClient.bi.post(`/dashboard/${id}/auto-refresh`, data);
}

export interface ShareDashboardInput {
  shared_with: string[];
  permission: string;
  expires_at?: string;
}

export interface DashboardShareLink {
  id: string;
  dashboard_id: string;
  share_url: string;
  permission: string;
  expires_at?: string | null;
}

/** 后端只把 analytics_dashboards.updated_at 推到当前时间并返回 id/name，不做真实重算。 */
export async function refreshDashboard(id: string) {
  return await apiClient.bi.post(`/dashboard/${id}/refresh`);
}

export async function shareDashboard(id: string, data: ShareDashboardInput) {
  return await apiClient.bi.post(`/dashboard/${id}/share`, data);
}

export async function listDashboardShares(id: string) {
  return await apiClient.bi.get(`/dashboard/${id}/shares`);
}

export async function deleteShareLink(shareId: string) {
  return await apiClient.bi.delete(`/dashboard/share/${shareId}`);
}

export interface ImportDashboardInput {
  name: string;
  description?: string;
  layout: Record<string, unknown>;
  owner_id: string;
  is_public?: boolean;
}

/** 后端 ImportDashboardRequest：name/layout/owner_id 必填，直接 INSERT 一条新看板。 */
export async function importDashboard(data: ImportDashboardInput) {
  return await apiClient.bi.post('/dashboard/import', data);
}
