/**
 * Monitor · 告警类型定义
 *
 * 后端: svc/monitor/src/modules/monitor/alerts.rs
 * 路由（统一前缀 /api/monitor）:
 *   GET    /alerts
 *   GET    /alerts/{id}
 *   POST   /alerts/{id}/acknowledge
 *   POST   /alerts/{id}/resolve
 *   POST   /alerts/{id}/escalate
 *   POST   /alerts/{id}/dismiss
 *   GET    /alerts/statistics
 *   POST   /alerts/acknowledge
 *   POST   /alerts/resolve
 *   GET    /alerts/{id}/history
 *   GET    /alerts/{id}/timeline
 *
 * 说明：统计接口返回的 by_service / by_severity / by_status 是「值 → 条数」的对象，
 * 不是数组；趋势数据没有在统计接口里提供，历史时间线按事件点返回。
 */

export type AlertSeverity = 'critical' | 'error' | 'warning' | 'info';
export type AlertStatus = 'active' | 'acknowledged' | 'resolved' | 'suppressed';

export interface Alert {
  id: string;
  tenant_id: string;
  service_name: string;
  severity: string;
  status: string;
  title: string;
  message: string;
  timestamp: string;
  /** platform = 平台级全局告警（所有租户只读可见），tenant = 本租户告警 */
  scope?: 'tenant' | 'platform';
  acknowledged_at?: string | null;
  acknowledged_by?: string | null;
}

/** 服务维度聚合项（top_services 为数组，by_service 为对象） */
export interface AlertServiceCount {
  service_name: string;
  alert_count: number;
}

export interface AlertStatistics {
  total: number;
  active: number;
  acknowledged: number;
  resolved: number;
  suppressed: number;
  critical: number;
  error: number;
  warning: number;
  info: number;
  /** 以下为兼容别名字段，与上面同值 */
  total_alerts: number;
  active_alerts: number;
  resolved_alerts: number;
  critical_count: number;
  error_count: number;
  warning_count: number;
  info_count: number;
  /** 平均解决耗时（分钟），无已解决告警时为 0 */
  avg_resolution_time_minutes: number;
  /** 服务名 → 告警条数 */
  by_service: Record<string, number>;
  /** 严重度 → 告警条数 */
  by_severity: Record<string, number>;
  /** 状态 → 告警条数 */
  by_status: Record<string, number>;
  /** 告警条数 top5 服务 */
  top_services: AlertServiceCount[];
}

export type AlertHistoryEventType =
  'created' | 'updated' | 'acknowledged' | 'resolved' | 'escalated' | 'dismissed';

export interface AlertHistoryEntry {
  id: string;
  alert_id: string;
  action: string;
  event_type: AlertHistoryEventType | string;
  performed_by: string;
  created_by?: string;
  performed_at: string;
  created_at: string;
  message: string;
  details?: Record<string, unknown>;
}

/** 时间线事件点（GET /alerts/{id}/timeline） */
export interface AlertTimelinePoint {
  timestamp: string;
  event_type: string;
  description: string;
  actor: string;
}
