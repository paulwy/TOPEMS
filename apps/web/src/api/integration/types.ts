interface IntegrationEventPayload {
  [key: string]: unknown;
}

export interface IntegrationEvent {
  id: string;
  source_system: string;
  target_system: string;
  event_type: string;
  source_record_id?: string;
  target_record_id?: string;
  payload?: IntegrationEventPayload;
  status: string;
  error_message?: string;
  synced_at?: string;
  created_at: string;
}

// 后端 integration.erp_connections 的 type / status 都是自由文本列：
// type 由前端下拉给 erp/crm/scm/wms/mes（历史数据里还可能有 kingdee/yonyou/sap 这类厂商名），
// status 只取 active/inactive（svc/integration/src/erp_status.rs::DB_VALUES）。
// 前端此前把 type/status 收成窄枚举，与后端对不上，故放宽为 string。
export type ErpConnectionType = string;
export type ErpConnectionStatus = string;
export type SyncDirection = 'inbound' | 'outbound' | 'bidirectional';
export type SyncMode = 'realtime' | 'scheduled' | 'manual';

export interface ErpConnection {
  id: string;
  tenant_id: string;
  type: ErpConnectionType;
  name: string;
  api_url: string;
  api_version?: string | null;
  app_key?: string | null;
  /** 后端不回显明文，只返掩码（如 sk-****1234）；未设置时为 null */
  secret_masked?: string | null;
  sync_direction: SyncDirection | string;
  sync_mode: SyncMode | string;
  sync_interval?: number | null;
  status: ErpConnectionStatus;
  isactive: boolean;
  last_sync_at?: string | null;
  created_at: string;
  updated_at: string;
}

export interface CreateErpConnectionRequest {
  type: ErpConnectionType;
  name: string;
  api_url: string;
  api_version?: string;
  app_key?: string;
  app_secret?: string;
  sync_direction?: SyncDirection;
  sync_mode?: SyncMode;
  sync_interval?: number;
}

export interface UpdateErpConnectionRequest {
  name?: string;
  api_url?: string;
  api_version?: string;
  app_key?: string;
  app_secret?: string;
  sync_direction?: SyncDirection;
  sync_mode?: SyncMode;
  sync_interval?: number;
  isactive?: boolean;
}

export interface TestConnectionRequest {
  api_url: string;
  app_key?: string;
  app_secret?: string;
  timeout?: number;
}

export interface TestConnectionResponse {
  success: boolean;
  response_time_ms: number;
  error_message?: string;
}

export interface CreateIntegrationEventRequest {
  source_system: string;
  target_system: string;
  event_type: string;
  source_record_id?: string;
  payload?: IntegrationEventPayload;
}

export interface LimsQmsSync {
  id: string;
  lims_sample_id: string;
  qms_inspection_id?: string;
  sample_name: string;
  inspection_result?: string;
  inspection_notes?: string;
  synced: boolean;
  sync_status: string;
  syncerror?: string;
  last_synced_at?: string;
  created_at: string;
  updated_at: string;
}

export interface CreateLimsQmsSyncRequest {
  lims_sample_id: string;
  sample_name: string;
  inspection_result?: string;
  inspection_notes?: string;
}

export interface MesErpSync {
  id: string;
  mes_order_id: string;
  erp_order_id?: string;
  order_number: string;
  product_name?: string;
  quantity?: number;
  synced: boolean;
  sync_status: string;
  syncerror?: string;
  last_synced_at?: string;
  created_at: string;
  updated_at: string;
}

export interface CreateMesErpSyncRequest {
  mes_order_id: string;
  order_number: string;
  product_name?: string;
  quantity?: number;
}

export interface WmsScmSync {
  id: string;
  wms_inventory_id: string;
  scm_supply_id?: string;
  item_name: string;
  quantity?: number;
  unit?: string;
  synced: boolean;
  sync_status: string;
  syncerror?: string;
  last_synced_at?: string;
  created_at: string;
  updated_at: string;
}

export interface CreateWmsScmSyncRequest {
  wms_inventory_id: string;
  item_name: string;
  quantity?: number;
  unit?: string;
}

export interface SyncStats {
  lims_qms_total: number;
  lims_qms_synced: number;
  lims_qms_failed: number;
  mes_erp_total: number;
  mes_erp_synced: number;
  mes_erp_failed: number;
  wms_scm_total: number;
  wms_scm_synced: number;
  wms_scm_failed: number;
  last_sync?: string;
}

export interface SyncHistoryItem {
  id: string;
  sync_type: string;
  source_system: string;
  target_system: string;
  status: string;
  total_records: number;
  success_count: number;
  failed_count: number;
  started_at: string;
  completed_at?: string;
  duration_ms?: number;
}

export interface IntegrationSyncStats {
  total_syncs: number;
  success_rate: number;
  last_sync_at?: string;
  integration_stats: Record<
    string,
    {
      total: number;
      synced: number;
      failed: number;
    }
  >;
}

export type RuleStatus = 'active' | 'inactive' | 'draft';

export type TriggerType = 'event' | 'scheduled' | 'manual';

export interface FieldMapping {
  source_field: string;
  target_field: string;
  default_value?: unknown;
  transform?: string;
}

interface TriggerCondition {
  [key: string]: unknown;
}

export interface ConversionRule {
  id: string;
  code: string;
  name: string;
  description?: string;
  source_system: string;
  source_entity: string;
  target_system: string;
  target_entity: string;
  trigger_type: TriggerType;
  trigger_condition?: TriggerCondition;
  field_mappings: FieldMapping[];
  transform_script?: string;
  status: RuleStatus;
  priority: number;
  isEnabled: boolean;
  max_retries: number;
  retry_interval_secs: number;
  stop_on_failure: boolean;
  created_at: string;
  updated_at: string;
}

export interface CreateConversionRuleRequest {
  code: string;
  name: string;
  description?: string;
  source_system: string;
  source_entity: string;
  target_system: string;
  target_entity: string;
  trigger_type: TriggerType;
  trigger_condition?: TriggerCondition;
  field_mappings: FieldMapping[];
  transform_script?: string;
  priority?: number;
  max_retries?: number;
  retry_interval_secs?: number;
  stop_on_failure?: boolean;
}

export interface UpdateConversionRuleRequest {
  name?: string;
  description?: string;
  trigger_type?: TriggerType;
  trigger_condition?: TriggerCondition;
  field_mappings?: FieldMapping[];
  transform_script?: string;
  status?: RuleStatus;
  priority?: number;
  isEnabled?: boolean;
  max_retries?: number;
  retry_interval_secs?: number;
  stop_on_failure?: boolean;
}

export type MappingType =
  'account' | 'customer' | 'supplier' | 'project' | 'department' | 'employee';
type MappingDirection = 'to_external' | 'from_external' | 'bidirectional';

export interface ErpMapping {
  id: string;
  connection_id: string;
  mapping_type: MappingType;
  local_id: string;
  local_code: string;
  local_name: string;
  external_code: string;
  external_name: string;
  direction: MappingDirection;
  isactive: boolean;
  priority: number;
  condition?: string;
  created_at: string;
  updated_at: string;
}

export interface CreateErpMappingRequest {
  mapping_type: MappingType;
  local_id: string;
  local_code: string;
  local_name: string;
  external_code: string;
  external_name: string;
  direction?: MappingDirection;
  priority?: number;
  condition?: string;
}

export interface UpdateErpMappingRequest {
  local_id?: string;
  local_code?: string;
  local_name?: string;
  external_code?: string;
  external_name?: string;
  direction?: MappingDirection;
  isactive?: boolean;
  priority?: number;
  condition?: string;
}

export interface ConversionExecution {
  id: string;
  rule_id: string;
  rule_code: string;
  source_record_id: string;
  target_record_id?: string;
  source_data?: Record<string, unknown>;
  target_data?: Record<string, unknown>;
  status: string;
  retry_count: number;
  error_message?: string;
  started_at?: string;
  completed_at?: string;
  created_at: string;
}

export interface ExecuteConversionRequest {
  rule_code: string;
  source_record_id: string;
  source_data: Record<string, unknown>;
}

export interface ExecuteConversionResponse {
  execution_id: string;
  success: boolean;
  target_record_id?: string;
  target_data?: Record<string, unknown>;
  message: string;
  error_message?: string;
}

/**
 * 集成端点元数据，描述一个可被外部或内部触发的集成接入点。
 * 供 automation designer 在编排自动化流程时选择可触发的集成点。
 */
export interface IntegrationEndpoint {
  id: string;
  name: string;
  code: string;
  description?: string;
  type: 'inbound' | 'outbound';
  protocol: 'rest' | 'webhook' | 'grpc' | 'message_queue';
  endpoint_url: string;
  method?: string;
  auth_type?: 'none' | 'basic' | 'bearer' | 'api_key';
  status: 'active' | 'inactive';
  last_triggered_at?: string;
}
