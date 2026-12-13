/**
 * Template · 模板分配、用量与依赖 API 绑定
 *
 * 后端: doc 服务 `governance_handlers`，真源表
 *   core_doc_template_assignments / core_doc_template_dependencies / core_doc_template_versions
 * 路由:
 *   GET    /templates/{id}/assignments
 *   POST   /templates/{id}/assignments
 *   DELETE /templates/{id}/assignments/{assignment_id}
 *   GET    /templates/{id}/usage
 *   GET    /templates/usage/stats
 *   GET    /templates/usage/top
 *   POST   /templates/{id}/clone
 *   POST   /templates/{id}/export
 *   GET    /templates/{id}/dependencies
 *   POST   /templates/{id}/dependencies
 *   DELETE /templates/{id}/dependencies/{dep_id}
 *   GET    /templates/{id}/versions/history
 *   GET    /templates/{id}/versions/changelog
 *   DELETE /templates/{id}/versions/{version}
 *
 * 口径：分配是「给谁用」，字段只有 assignee_type / assignee_id / assignee_name / role；
 * 用量与排行全部由 documents 聚合，没有统计表，也就没有 view_count / conversion_rate
 * （要这两个数必须先有埋点表，属于下一步 DDL，见拍板稿）。
 */

import apiClient from '../client';
import type { ApiResponse, PaginatedResponse } from '../client';

/** 分配对象类型：用户 / 部门 / 角色 / 用户组 */
export type AssigneeType = 'user' | 'department' | 'role' | 'user_group';

/** 使用角色 */
export type AssignmentRole = 'user' | 'editor' | 'manager';

export interface TemplateAssignment {
  id: string;
  template_id: string;
  assignee_type: AssigneeType | string;
  assignee_id?: string;
  assignee_name?: string;
  role: AssignmentRole | string;
  created_by?: string;
  created_at: string;
}

export interface CreateAssignmentRequest {
  assignee_type?: AssigneeType | string;
  assignee_id?: string;
  assignee_name?: string;
  role?: AssignmentRole | string;
}

/** 单个模板的用量：versions/assignments/approvals/dependencies 是关联计数，total_uses 是引用文档数。 */
export interface UsageStats {
  template_id: string;
  template_name?: string;
  documents: number;
  versions: number;
  assignments: number;
  approvals: number;
  dependencies: number;
  total_uses: number;
  uses_this_month: number;
  uses_this_week: number;
  uses_today: number;
  last_used_at?: string;
}

/** 租户级用量概览 */
export interface UsageOverview {
  total_templates: number;
  total_uses: number;
  avg_uses_per_template: number;
  active_users: number;
  /** 只在传了 period 时返回：该窗口内的用量 */
  uses_in_period?: number;
}

export interface TopTemplate {
  template_id: string;
  template_name: string;
  template_type?: string;
  /** 全量引用次数 */
  total_uses: number;
  /** 所选 period 窗口内的引用次数 */
  uses_in_period: number;
  last_used_at?: string;
}

export interface TemplateDependency {
  id: string;
  template_id: string;
  /** 被依赖的模板 */
  depends_on_template_id: string;
  depends_on_template_name?: string;
  dependency_type: string;
  created_by?: string;
  created_at: string;
}

export interface CreateDependencyRequest {
  depends_on_template_id: string;
  dependency_type?: string;
}

export interface CloneTemplateRequest {
  name?: string;
}

export interface ExportTemplateRequest {
  format?: 'json';
}

export interface VersionHistoryEntry {
  version: number;
  status: 'draft' | 'active' | 'archived' | string;
  changelog?: string;
  created_by?: string;
  created_at: string;
  activated_at?: string;
}

export interface TemplateChangelogEntry {
  version: number;
  changelog: string;
  created_by?: string;
  created_at: string;
}

export type TemplateUsagePeriod = 'week' | 'month' | 'quarter' | 'year';

export const templateAssignmentApi = {
  // ==================== 分配管理 ====================

  listAssignments: async (
    templateId: string,
    params?: {
      assignee_type?: string;
      role?: string;
      page?: number;
      page_size?: number;
    }
  ): Promise<ApiResponse<PaginatedResponse<TemplateAssignment>>> => {
    return apiClient.doc.get(`/templates/${templateId}/assignments`, { params });
  },

  createAssignment: async (
    templateId: string,
    data: CreateAssignmentRequest
  ): Promise<ApiResponse<TemplateAssignment>> => {
    return apiClient.doc.post(`/templates/${templateId}/assignments`, data);
  },

  deleteAssignment: async (
    templateId: string,
    assignmentId: string
  ): Promise<ApiResponse<{ id: string }>> => {
    return apiClient.doc.delete(`/templates/${templateId}/assignments/${assignmentId}`);
  },

  // ==================== 使用统计 ====================

  getTemplateUsage: async (templateId: string): Promise<ApiResponse<UsageStats>> => {
    return apiClient.doc.get(`/templates/${templateId}/usage`);
  },

  getUsageStats: async (params?: {
    period?: TemplateUsagePeriod;
    template_type?: string;
  }): Promise<ApiResponse<UsageOverview>> => {
    return apiClient.doc.get('/templates/usage/stats', { params });
  },

  getTopTemplates: async (params?: {
    period?: TemplateUsagePeriod;
    limit?: number;
    template_type?: string;
  }): Promise<ApiResponse<TopTemplate[]>> => {
    return apiClient.doc.get('/templates/usage/top', { params });
  },

  // ==================== 模板操作 ====================

  cloneTemplate: async (
    templateId: string,
    data?: CloneTemplateRequest
  ): Promise<ApiResponse<{ id: string; name: string }>> => {
    return apiClient.doc.post(`/templates/${templateId}/clone`, data || {});
  },

  exportTemplate: async (
    templateId: string,
    data?: ExportTemplateRequest
  ): Promise<ApiResponse<Record<string, unknown>>> => {
    return apiClient.doc.post(`/templates/${templateId}/export`, data || {});
  },

  // ==================== 依赖管理 ====================

  listDependencies: async (templateId: string): Promise<ApiResponse<TemplateDependency[]>> => {
    return apiClient.doc.get(`/templates/${templateId}/dependencies`);
  },

  addDependency: async (
    templateId: string,
    data: CreateDependencyRequest
  ): Promise<ApiResponse<TemplateDependency>> => {
    return apiClient.doc.post(`/templates/${templateId}/dependencies`, data);
  },

  removeDependency: async (
    templateId: string,
    depId: string
  ): Promise<ApiResponse<{ id: string }>> => {
    return apiClient.doc.delete(`/templates/${templateId}/dependencies/${depId}`);
  },

  // ==================== 版本时间线 ====================

  getVersionHistory: async (templateId: string): Promise<ApiResponse<VersionHistoryEntry[]>> => {
    return apiClient.doc.get(`/templates/${templateId}/versions/history`);
  },

  getChangelog: async (templateId: string): Promise<ApiResponse<TemplateChangelogEntry[]>> => {
    return apiClient.doc.get(`/templates/${templateId}/versions/changelog`);
  },

  deleteVersion: async (
    templateId: string,
    version: number
  ): Promise<ApiResponse<Record<string, unknown>>> => {
    return apiClient.doc.delete(`/templates/${templateId}/versions/${version}`);
  },
};

export default templateAssignmentApi;
