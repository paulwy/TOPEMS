/**
 * 统一用户类型
 *
 * 设计原则：
 * - 核心字段使用 camelCase（TypeScript 惯例）
 * - web 兼容字段使用 snake_case（API 响应兼容）
 * - 部分字段互为别名（如 realName/full_name）
 */

export interface User {
  // 核心字段（camelCase）
  id: string;
  username: string;
  email: string;
  name: string;
  realName: string;
  status: 'active' | 'inactive' | 'locked';
  permissions: string[];
  createdAt: string;
  updatedAt: string;

  // 扩展字段（可选）
  avatar?: string;
  phone?: string;
  departmentId?: string;
  positionId?: string;

  // Web 兼容字段（snake_case）- 由 API 响应映射
  /** realName 的别名 */
  full_name?: string;
  /** 主角色（当 roles 只有一个时） */
  role?: string;
  /** 角色列表 */
  roles?: string[];
  /** 超级用户标识 */
  is_superuser?: boolean;
  /** 首次/初始密码用户必须改密（强制改密流程） */
  must_change_password?: boolean;
  /** isActive - status 的别名（用于旧 API） */
  isActive?: boolean;
  /** createdAt 的别名（用于旧 API） */
  created_at?: string;
  /** updatedAt 的别名（用于旧 API） */
  updated_at?: string;
}

/**
 * 将 snake_case API 响应映射为 User 类型
 * @param apiResponse 来自 API 的原始响应（snake_case）
 */
/** 后端返回的原始用户响应（snake_case，字段松散） */
interface RawApiUserResponse {
  id?: string;
  username?: string;
  email?: string;
  name?: string;
  real_name?: string;
  full_name?: string;
  isActive?: boolean;
  status?: string;
  permissions?: string[];
  created_at?: string;
  createdAt?: string;
  updated_at?: string;
  updatedAt?: string;
  avatar?: string;
  phone?: string;
  department_id?: string;
  departmentId?: string;
  position_id?: string;
  positionId?: string;
  must_change_password?: boolean;
  role?: string;
  roles?: string[];
  is_superuser?: boolean;
}

export const mapApiUserToUser = (apiResponse: RawApiUserResponse): User => {
  return {
    id: apiResponse.id ?? '',
    username: apiResponse.username ?? '',
    email: apiResponse.email ?? '',
    name: apiResponse.name || apiResponse.real_name || apiResponse.full_name || apiResponse.username || '',
    realName: apiResponse.real_name || apiResponse.full_name || apiResponse.username || '',
    status: apiResponse.isActive === false ? 'inactive' : ((apiResponse.status || 'active') as User['status']),
    permissions: apiResponse.permissions || [],
    createdAt: apiResponse.created_at || apiResponse.createdAt || new Date().toISOString(),
    updatedAt: apiResponse.updated_at || apiResponse.updatedAt || new Date().toISOString(),

    // 扩展字段
    avatar: apiResponse.avatar,
    phone: apiResponse.phone,
    departmentId: apiResponse.department_id || apiResponse.departmentId,
    positionId: apiResponse.position_id || apiResponse.positionId,

    // Web 兼容字段
    full_name: apiResponse.full_name,
    role: apiResponse.role,
    roles: apiResponse.roles,
    is_superuser: apiResponse.is_superuser,
    must_change_password: apiResponse.must_change_password,
    isActive: apiResponse.isActive,
    created_at: apiResponse.created_at,
    updated_at: apiResponse.updated_at,
  };
};

/**
 * 取用户用于界面展示的名称，优先级：realName → name → username。
 * 任一为空串/空白都跳过，全部缺失时返回空串，由调用方再回退到缺省文案。
 */
export const getUserDisplayName = (
  user: Partial<User> | null | undefined
): string => {
  if (!user) return '';
  return (
    user.realName?.trim() ||
    user.name?.trim() ||
    user.username?.trim() ||
    ''
  );
};

export interface Role {
  id: string;
  name: string;
  code: string;
  description?: string;
  permissions: string[];
  status: 'active' | 'inactive';
}

export interface Permission {
  id: string;
  code: string;
  name: string;
  type: 'menu' | 'button' | 'api';
  resource?: string;
  action?: string;
}

export interface LoginRequest {
  username: string;
  password: string;
}

export interface LoginResponse {
  token: string;
  refreshToken: string;
  expiresIn: number;
  user: User;
}

export interface AuthState {
  user: User | null;
  token: string | null;
  refreshToken: string | null;
  isAuthenticated: boolean;
  loading: boolean;
}
