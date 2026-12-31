import apiClient from '../client';
import type { ApiResponse } from '../client';
import type {
  Employee,
  EmployeeStats,
  Role,
  Position,
  ListParams,
  PaginatedResult,
  CrudOperations,
  PerformanceReview,
  PerformanceGoal,
} from './types';
import { buildQueryString } from './types';
import { toOpenApiRequestBody } from '@topems/shared-types';

function createCrudApi<T>(endpoint: string): CrudOperations<T> {
  return {
    list: async (params?: ListParams) => {
      const queryString = buildQueryString(params);
      return await apiClient.hrm.get(`${endpoint}${queryString}`);
    },

    get: (id: string) => {
      return apiClient.hrm.get(`${endpoint}/${id}`);
    },

    create: (data: Partial<T>) => {
      return apiClient.hrm.post(endpoint, data);
    },

    update: (id: string, data: Partial<T>) => {
      return apiClient.hrm.put(`${endpoint}/${id}`, data);
    },

    delete: (id: string) => {
      return apiClient.hrm.delete(`${endpoint}/${id}`);
    },
  };
}

/**
 * `employeeApi` 的完整签名。
 *
 * 单独提成别名而不是内联到 `export const employeeApi: CrudOperations<Employee> & {...}`：
 * 内联写法里的 `() =>` 含有 `=`，会让 `scripts/p6-api-audit-v5.cjs` 的对象导出正则
 * （`=\s*\{` 前用 `[^=]+?` 吞类型标注）失配，导致整个 `employeeApi` 从符号表里消失，
 * 所有 `employeeApi.*` 的调用点被误判为 RED（2026-12-11 实测 P6 红灯 16 条全部因此）。
 * 保持「类型别名 + 无 `=` 的标注」即可让静态审计与 TS 都满足。
 */
export type EmployeeApi = CrudOperations<Employee> & {
  stats: () => Promise<ApiResponse<EmployeeStats>>;
  /** 职级档位选项（字典 employee_grade：平台预置 ∪ 本租户覆盖） */
  gradeOptions: () => Promise<ApiResponse<EmployeeGradeOption[]>>;
};

/** 职级档位选项（后端 GET /hrm/employees/grade-options） */
export interface EmployeeGradeOption {
  code: string;
  name: string;
  sort_order: number;
}

export const employeeApi: EmployeeApi = {
  /**
   * A4 绑定样板：list_employees operation（openapi: GET /hrm/employees）
   * openapi schema 已修正为 ListResponse<Employee>（2026-09-07），与实际分页返回一致。
   */
  list: async (params?: ListParams): Promise<ApiResponse<PaginatedResult<Employee>>> => {
    const queryString = buildQueryString(params);
    return await apiClient.hrm.get(`/employees${queryString}`);
  },

  /**
   * 员工统计：总人数、在职、试用期、离职、月度薪资合计。
   * 统计在服务端按当前租户聚合，避免前端只统计当前分页。
   */
  stats: (): Promise<ApiResponse<EmployeeStats>> => {
    return apiClient.hrm.get('/employees/stats');
  },

  /**
   * 职级档位选项：字典 `employee_grade`（平台预置 + 本租户覆盖）。
   * 与后端员工建档/编辑的档位校验同源，字典增补档位后前端自动跟随。
   */
  gradeOptions: (): Promise<ApiResponse<EmployeeGradeOption[]>> => {
    return apiClient.hrm.get('/employees/grade-options');
  },

  /**
   * A4 绑定样板：get_employee operation（openapi: GET /hrm/employees/{id}）
   * schema: TypedApiResponse<Employee>
   */
  get: (id: string): Promise<ApiResponse<Employee>> => {
    return apiClient.hrm.get(`/employees/${id}`);
  },

  /**
   * A4 绑定样板：create_employee operation（openapi: POST /hrm/employees）
   * 后端 utoipa 已声明 request_body = CreateEmployeeRequest（字段完整）；
   * 保留 Partial<Employee> 以兼容可选字段输入。
   */
  create: (data: Partial<Employee>): Promise<ApiResponse<Employee>> => {
    return apiClient.hrm.post('/employees', toOpenApiRequestBody(data as Record<string, unknown>));
  },

  /**
   * A4 绑定样板：update_employee operation（openapi: PUT /hrm/employees/{id}）
   * schema: TypedApiResponse<Employee>
   */
  update: (id: string, data: Partial<Employee>): Promise<ApiResponse<Employee>> => {
    return apiClient.hrm.put(`/employees/${id}`, data);
  },

  /**
   * A4 绑定样板：delete_employee operation（openapi: DELETE /hrm/employees/{id}）
   * schema: TypedApiResponse<string>
   */
  delete: (id: string): Promise<ApiResponse<string>> => {
    return apiClient.hrm.delete(`/employees/${id}`);
  },
};

export const roleApi: CrudOperations<Role> = createCrudApi<Role>('/roles');

export const positionApi: CrudOperations<Position> = createCrudApi<Position>('/positions');

export const employeePerformanceApi = {
  getReviews(
    employee_id: string
  ): Promise<ApiResponse<{ items: PerformanceReview[]; total: number }>> {
    return apiClient.hrm.get(`/employees/${employee_id}/performance-reviews`);
  },

  getGoals(employee_id: string): Promise<ApiResponse<{ items: PerformanceGoal[]; total: number }>> {
    return apiClient.hrm.get(`/employees/${employee_id}/performance-goals`);
  },
};

export default employeeApi;
