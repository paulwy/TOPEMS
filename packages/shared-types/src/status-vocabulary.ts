/**
 * 状态基元词表（P3-15）
 *
 * 库里 61 条 CHECK 约束覆盖 59 个 status 列，去掉业务专用值集后，真正跨表复用的只有 5 组。
 * 这 5 组提炼为「基元」，其余一律留在 `STATUS_CONSTRAINTS`（生成物）里按 `schema.table.column` 取，
 * **不发明第 6 种、第 7 种近义枚举**——那正是 `business-status.ts`（200+ 值平铺、0 引用）的教训。
 *
 * 与 DB 的关系：每个基元都是某几条 CHECK 约束的**值集子集/等值**，映射表在
 * `scripts/ci/status-set-classification.json`；门禁 `check-status-enums.mjs` 保证：
 *   - 值集与基元一一对应（新增值集必须在分类表登记，否则 FAIL）
 *   - 基元里出现的值必须真实存在于对应约束（防止手写多一个值）
 *
 * 用法：
 *   import { ACTIVE_INACTIVE, type ActiveInactive } from '@topems/shared-types';
 *   if (!ACTIVE_INACTIVE.includes(v as ActiveInactive)) throw ...
 */

/** `active | inactive` —— 5 张表的启用/停用开关（主数据、类型字典、科目等） */
export const ACTIVE_INACTIVE = ['active', 'inactive'] as const;
export type ActiveInactive = (typeof ACTIVE_INACTIVE)[number];

/** `pending | active | archived | inactive` —— 通用生命周期（iam.users、ehs.health_records） */
export const LIFECYCLE = ['pending', 'active', 'archived', 'inactive'] as const;
export type LifecycleStatus = (typeof LIFECYCLE)[number];

/** `draft | active | archived | inactive` —— 已过草稿门槛的生命周期（环保法规、报价模板等） */
export const LIFECYCLE_STATE = ['draft', 'active', 'archived', 'inactive'] as const;
export type LifecycleStateStatus = (typeof LIFECYCLE_STATE)[number];

/** `pending | approved | rejected` —— 审批结果（APQP 审批、配方审批） */
export const APPROVAL = ['pending', 'approved', 'rejected'] as const;
export type ApprovalStatus = (typeof APPROVAL)[number];

/** `pending | in_progress | completed` —— 任务推进（APQP 阶段/任务、审核任务） */
export const TASK_PROGRESS = ['pending', 'in_progress', 'completed'] as const;
export type TaskProgressStatus = (typeof TASK_PROGRESS)[number];

/** 全部基元（门禁遍历用） */
export const STATUS_PRIMITIVES = {
  ACTIVE_INACTIVE,
  LIFECYCLE,
  LIFECYCLE_STATE,
  APPROVAL,
  TASK_PROGRESS,
} as const;

export type StatusPrimitiveName = keyof typeof STATUS_PRIMITIVES;

/** 运行期守卫：DB 返回的状态值是否在基元允许范围内 */
export function isActiveInactive(v: unknown): v is ActiveInactive {
  return typeof v === 'string' && (ACTIVE_INACTIVE as readonly string[]).includes(v);
}
export function isApprovalStatus(v: unknown): v is ApprovalStatus {
  return typeof v === 'string' && (APPROVAL as readonly string[]).includes(v);
}
export function isTaskProgress(v: unknown): v is TaskProgressStatus {
  return typeof v === 'string' && (TASK_PROGRESS as readonly string[]).includes(v);
}
