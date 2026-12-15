/**
 * 工作流系统设置页面
 *
 * 六个分组对应六个 tab，读写 `flow.core_flow_settings`（每分组一条 jsonb 值，
 * 键名 `workflow.settings.<group>`）：
 * - 进入页面读 `GET /api/core/flow/settings`，按分组键合并到默认值；
 * - 保存走 `POST /api/core/flow/settings/batch`（按 key upsert，事务内整体写入）；
 * - 读取失败展示可重试提示并禁用保存，避免在未知服务端状态下覆盖配置。
 *
 * @module pages/workflow
 * @path /workflow/settings
 */
import React, { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { Alert, Box, Typography, Button } from '@mui/material';
import { Settings, Save, RotateCcw } from 'lucide-react';
import { useTranslation } from 'react-i18next';
import { workflowApi } from '@/api/workflow';
import type { WorkflowSettingItem } from '@/api/workflow/setting';
import { useNotificationStore } from '../../../store';
import { SettingsPageTemplate } from '@/components/templates';
import type { SettingTab, SettingSection } from '@/components/templates/SettingsPageTemplate';
import { ConfirmDialog } from '@topems/shared-components';
import { useConfirmDialog } from '@/hooks';
import { SETTING_GROUPS } from '@/components/workflow/WorkflowSettingGroups';
import type {
  GeneralSettings as GeneralSettingsType,
  ApprovalSettings as ApprovalSettingsType,
  NotificationSettings as NotificationSettingsType,
  FormSettings as FormSettingsType,
  PermissionSettings as PermissionSettingsType,
  IntegrationSettings as IntegrationSettingsType,
} from '@/components/workflow/types';
import { GeneralSettings } from './components/GeneralSettings';
import { ApprovalSettings } from './components/ApprovalSettings';
import { NotificationSettings } from './components/NotificationSettings';
import { FormSettings } from './components/FormSettings';
import { PermissionSettings } from './components/PermissionSettings';
import { IntegrationSettings } from './components/IntegrationSettings';

export const WORKFLOW_SETTINGS_KEYS = {
  general: 'workflow.settings.general',
  approval: 'workflow.settings.approval',
  notification: 'workflow.settings.notification',
  form: 'workflow.settings.form',
  permission: 'workflow.settings.permission',
  integration: 'workflow.settings.integration',
} as const;

export const DEFAULT_GENERAL_SETTINGS: GeneralSettingsType = {
  workflowPrefix: 'WF',
  numberingRule: 'YYYYMMDD-SEQ',
  defaultPriority: 'medium',
  autoStartEnabled: true,
  draftAutoSave: true,
  draftAutoSaveInterval: 30,
  maxInstancePerDay: 1000,
  enableVersionControl: true,
};

export const DEFAULT_APPROVAL_SETTINGS: ApprovalSettingsType = {
  defaultApprovalStrategy: 'sequential',
  enableAutoApprove: false,
  autoApproveDays: 3,
  timeoutEnabled: true,
  timeoutDays: 7,
  timeoutAction: 'escalate',
  enableTransfer: true,
  maxTransferLevels: 3,
  enableDelegate: true,
  delegateRequiresApproval: false,
};

export const DEFAULT_NOTIFICATION_SETTINGS: NotificationSettingsType = {
  emailEnabled: true,
  smsEnabled: false,
  pushEnabled: true,
  wechatEnabled: false,
  approvalNotify: true,
  timeoutNotify: true,
  completeNotify: true,
  rejectNotify: true,
  defaultTemplate: 'default',
};

export const DEFAULT_FORM_SETTINGS: FormSettingsType = {
  enableFieldValidation: true,
  enableRichText: true,
  enableAttachment: true,
  maxAttachmentSize: 10,
  maxAttachmentCount: 5,
  enableSignature: false,
  enableFormVersion: true,
  autoSaveDraft: true,
};

export const DEFAULT_PERMISSION_SETTINGS: PermissionSettingsType = {
  enableRoleBased: true,
  enableDeptBased: false,
  adminCanEditAll: true,
  allowSelfApproval: false,
  allowViewAllInstances: false,
  allowExportData: true,
  workflowAdminRole: 'workflow_admin',
};

export const DEFAULT_INTEGRATION_SETTINGS: IntegrationSettingsType = {
  enableCallback: true,
  callbackUrl: '',
  callbackToken: '',
  enableWebhook: false,
  webhookUrl: '',
  enableErpSync: false,
  erpSystem: 'none',
  enableApiAccess: true,
  apiRateLimit: 100,
};

/**
 * 把服务端存的 jsonb 合并到默认值上：只认默认值里已声明且类型一致的字段，
 * 避免历史脏值（多字段 / 类型漂移）把表单打坏。
 */
export function mergeGroupSettings<T extends object>(base: T, stored: unknown): T {
  if (!stored || typeof stored !== 'object' || Array.isArray(stored)) {
    return { ...base };
  }
  const source = stored as Record<string, unknown>;
  const merged = { ...(base as Record<string, unknown>) };
  for (const key of Object.keys(base)) {
    const current = (base as Record<string, unknown>)[key];
    const next = source[key];
    if (next !== undefined && next !== null && typeof next === typeof current) {
      merged[key] = next;
    }
  }
  return merged as T;
}

export const WorkflowSettingsPage: React.FC = () => {
  const { t: tWorkflow } = useTranslation('workflow');
  const addNotification = useNotificationStore((state) => state.addNotification);
  const queryClient = useQueryClient();

  const [generalSettings, setGeneralSettings] =
    useState<GeneralSettingsType>(DEFAULT_GENERAL_SETTINGS);
  const [approvalSettings, setApprovalSettings] =
    useState<ApprovalSettingsType>(DEFAULT_APPROVAL_SETTINGS);
  const [notificationSettings, setNotificationSettings] = useState<NotificationSettingsType>(
    DEFAULT_NOTIFICATION_SETTINGS
  );
  const [formSettings, setFormSettings] = useState<FormSettingsType>(DEFAULT_FORM_SETTINGS);
  const [permissionSettings, setPermissionSettings] = useState<PermissionSettingsType>(
    DEFAULT_PERMISSION_SETTINGS
  );
  const [integrationSettings, setIntegrationSettings] = useState<IntegrationSettingsType>(
    DEFAULT_INTEGRATION_SETTINGS
  );
  const [hasUnsavedChanges, setHasUnsavedChanges] = useState(false);

  const {
    data: settingsResponse,
    isLoading,
    isError,
    refetch,
  } = useQuery({
    queryKey: ['workflow-settings'],
    queryFn: () => workflowApi.settings.listSettings(),
  });

  // 服务端值只在载荷变化时套用一次，避免轮询/重渲染把用户正在编辑的草稿覆盖掉。
  const appliedStampRef = useRef<string | undefined>(undefined);
  useEffect(() => {
    const items: WorkflowSettingItem[] = settingsResponse?.data?.items ?? [];
    if (items.length === 0) return;
    const stamp = items.map((item) => `${item.key}@${item.updated_at ?? ''}`).join('|');
    if (appliedStampRef.current === stamp) return;
    appliedStampRef.current = stamp;

    const byKey = new Map(items.map((item) => [item.key, item.value]));
    setGeneralSettings(
      mergeGroupSettings(DEFAULT_GENERAL_SETTINGS, byKey.get(WORKFLOW_SETTINGS_KEYS.general))
    );
    setApprovalSettings(
      mergeGroupSettings(DEFAULT_APPROVAL_SETTINGS, byKey.get(WORKFLOW_SETTINGS_KEYS.approval))
    );
    setNotificationSettings(
      mergeGroupSettings(
        DEFAULT_NOTIFICATION_SETTINGS,
        byKey.get(WORKFLOW_SETTINGS_KEYS.notification)
      )
    );
    setFormSettings(
      mergeGroupSettings(DEFAULT_FORM_SETTINGS, byKey.get(WORKFLOW_SETTINGS_KEYS.form))
    );
    setPermissionSettings(
      mergeGroupSettings(DEFAULT_PERMISSION_SETTINGS, byKey.get(WORKFLOW_SETTINGS_KEYS.permission))
    );
    setIntegrationSettings(
      mergeGroupSettings(
        DEFAULT_INTEGRATION_SETTINGS,
        byKey.get(WORKFLOW_SETTINGS_KEYS.integration)
      )
    );
  }, [settingsResponse]);

  const {
    confirmOpen: confirmDialogOpen,
    confirmConfig: confirmDialogConfig,
    openConfirm: openConfirmDialog,
    closeConfirm: setConfirmDialogClosed,
  } = useConfirmDialog();

  const markUnsaved = useCallback(() => {
    setHasUnsavedChanges(true);
  }, []);

  const saveMutation = useMutation({
    mutationFn: () =>
      workflowApi.settings.batchUpdateSettings({
        settings: {
          [WORKFLOW_SETTINGS_KEYS.general]: generalSettings,
          [WORKFLOW_SETTINGS_KEYS.approval]: approvalSettings,
          [WORKFLOW_SETTINGS_KEYS.notification]: notificationSettings,
          [WORKFLOW_SETTINGS_KEYS.form]: formSettings,
          [WORKFLOW_SETTINGS_KEYS.permission]: permissionSettings,
          [WORKFLOW_SETTINGS_KEYS.integration]: integrationSettings,
        },
      }),
    onSuccess: () => {
      addNotification({
        title: tWorkflow('settings_page.saveSuccessTitle'),
        message: tWorkflow('settings_page.saveSuccessMessage'),
        type: 'success',
      });
      setHasUnsavedChanges(false);
      setConfirmDialogClosed();
      void queryClient.invalidateQueries({ queryKey: ['workflow-settings'] });
    },
    onError: () => {
      addNotification({
        title: tWorkflow('settings_page.saveFailedTitle'),
        message: tWorkflow('settings_page.saveFailedMessage'),
        type: 'error',
      });
      setConfirmDialogClosed();
    },
  });

  const confirmSave = useCallback(() => {
    saveMutation.mutate();
  }, [saveMutation]);

  const handleSave = useCallback(() => {
    openConfirmDialog({
      title: tWorkflow('settings_page.saveConfirmTitle'),
      message: tWorkflow('settings_page.saveConfirmMessage'),
      onConfirm: confirmSave,
    });
  }, [confirmSave, openConfirmDialog, tWorkflow]);

  const applyDefaults = useCallback(() => {
    setGeneralSettings({ ...DEFAULT_GENERAL_SETTINGS });
    setApprovalSettings({ ...DEFAULT_APPROVAL_SETTINGS });
    setNotificationSettings({ ...DEFAULT_NOTIFICATION_SETTINGS });
    setFormSettings({ ...DEFAULT_FORM_SETTINGS });
    setPermissionSettings({ ...DEFAULT_PERMISSION_SETTINGS });
    setIntegrationSettings({ ...DEFAULT_INTEGRATION_SETTINGS });
    setHasUnsavedChanges(true);
    setConfirmDialogClosed();
    addNotification({
      title: tWorkflow('settings_page.resetDoneTitle'),
      message: tWorkflow('settings_page.resetDoneMessage'),
      type: 'info',
    });
  }, [addNotification, setConfirmDialogClosed, tWorkflow]);

  const handleReset = useCallback(() => {
    openConfirmDialog({
      title: tWorkflow('settings_page.resetConfirmTitle'),
      message: tWorkflow('settings_page.resetConfirmMessage'),
      onConfirm: applyDefaults,
      danger: true,
    });
  }, [applyDefaults, openConfirmDialog, tWorkflow]);

  const getGroupMeta = useCallback((id: string) => SETTING_GROUPS.find((g) => g.id === id), []);

  const tabs: SettingTab[] = useMemo(
    () =>
      [
        {
          id: 'general',
          content: (
            <GeneralSettings
              settings={generalSettings}
              onChange={setGeneralSettings}
              markUnsaved={markUnsaved}
            />
          ),
        },
        {
          id: 'approval',
          content: (
            <ApprovalSettings
              settings={approvalSettings}
              onChange={setApprovalSettings}
              markUnsaved={markUnsaved}
            />
          ),
        },
        {
          id: 'notification',
          content: (
            <NotificationSettings
              settings={notificationSettings}
              onChange={setNotificationSettings}
              markUnsaved={markUnsaved}
            />
          ),
        },
        {
          id: 'form',
          content: (
            <FormSettings
              settings={formSettings}
              onChange={setFormSettings}
              markUnsaved={markUnsaved}
            />
          ),
        },
        {
          id: 'permission',
          content: (
            <PermissionSettings
              settings={permissionSettings}
              onChange={setPermissionSettings}
              markUnsaved={markUnsaved}
            />
          ),
        },
        {
          id: 'integration',
          content: (
            <IntegrationSettings
              settings={integrationSettings}
              onChange={setIntegrationSettings}
              markUnsaved={markUnsaved}
            />
          ),
        },
      ].map(({ id, content }) => ({
        id,
        label: getGroupMeta(id)?.label || '',
        icon: getGroupMeta(id)?.icon,
        sections: [
          {
            id,
            title: getGroupMeta(id)?.label || '',
            description: getGroupMeta(id)?.description,
            content,
          } satisfies SettingSection,
        ],
      })),
    [
      generalSettings,
      approvalSettings,
      notificationSettings,
      formSettings,
      permissionSettings,
      integrationSettings,
      getGroupMeta,
      markUnsaved,
    ]
  );

  const saveDisabled = !hasUnsavedChanges || isLoading || isError || saveMutation.isPending;

  const footerContent = useMemo(
    () => (
      <Box
        sx={{
          mt: 4,
          pt: 2,
          borderTop: 1,
          borderColor: 'divider',
          display: 'flex',
          justifyContent: 'space-between',
          alignItems: 'center',
        }}
      >
        {hasUnsavedChanges ? (
          <Typography
            variant='body2'
            color='warning.700'
          >
            {tWorkflow('settings_page.unsavedHint')}
          </Typography>
        ) : (
          <Box />
        )}
        <Box sx={{ display: 'flex', gap: 1 }}>
          <Button
            variant='outlined'
            startIcon={<RotateCcw size={16} />}
            onClick={handleReset}
          >
            {tWorkflow('settings_page.resetButton')}
          </Button>
          <Button
            variant='contained'
            startIcon={<Save size={16} />}
            onClick={handleSave}
            disabled={saveDisabled}
          >
            {saveMutation.isPending
              ? tWorkflow('settings_page.saving')
              : tWorkflow('settings_page.saveButton')}
          </Button>
        </Box>
      </Box>
    ),
    [handleReset, handleSave, hasUnsavedChanges, saveDisabled, saveMutation.isPending, tWorkflow]
  );

  const loadErrorBanner = isError ? (
    <Alert
      severity='error'
      sx={{ mb: 2 }}
      action={
        <Button
          color='inherit'
          size='small'
          onClick={() => void refetch()}
        >
          {tWorkflow('settings_page.retry')}
        </Button>
      }
    >
      {tWorkflow('settings_page.loadFailed')}
    </Alert>
  ) : null;

  return (
    <SettingsPageTemplate
      title={tWorkflow('title')}
      subtitle={tWorkflow('settings.title')}
      icon={<Settings size={20} />}
      tabs={tabs}
      showSaveButton={false}
      showResetButton={false}
      footerContent={footerContent}
    >
      {loadErrorBanner}
      <ConfirmDialog
        isOpen={confirmDialogOpen}
        onClose={setConfirmDialogClosed}
        onConfirm={() => {
          confirmDialogConfig?.onConfirm();
          setConfirmDialogClosed();
        }}
        title={confirmDialogConfig?.title || ''}
        message={confirmDialogConfig?.message || ''}
        danger={confirmDialogConfig?.danger}
      />
    </SettingsPageTemplate>
  );
};
export default WorkflowSettingsPage;
