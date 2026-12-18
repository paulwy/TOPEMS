import React, { useState, useMemo, useCallback } from 'react';
import { useMutation, useQueryClient, useQuery } from '@tanstack/react-query';
import { Settings, RotateCcw, Eye } from 'lucide-react';
import {
  Box,
  Typography,
  Button,
  useTheme,
  Dialog,
  DialogTitle,
  DialogContent,
  DialogActions,
} from '@mui/material';
import i18n from '@/i18n';
import { archiveNotificationSchema } from '@/schemas/notification';
import type { ArchiveConfig, ArchivedNotification } from '@/api/notification';
import {
  getArchivedNotifications,
  getArchiveConfig,
  updateArchiveConfig,
  unarchiveNotification,
} from '@/api/notification';
import { useNotification } from '@/hooks/useNotification';
import { PageContainer } from '@/components/common';
import CrudPage, { type CrudApiAdapter } from '@/components/templates/CrudPage';
import { QUERY_KEYS } from '@/lib/reactQuery';
import { designTokens } from '@topems/tokens';

const NS = 'notification.notification_archive_page';

/** 与后端迁移 CHECK (1..3650) 同口径，越界在提交前拦住 */
const DAYS_MIN = 1;
const DAYS_MAX = 3650;

const formatTime = (value?: string | null): string => {
  if (!value) return '-';
  const date = new Date(value);
  if (Number.isNaN(date.getTime())) return '-';
  return date.toLocaleString(i18n.language);
};

const priorityLabel = (priority: number): string => {
  if (priority >= 4) return i18n.t(`${NS}.priority_urgent`);
  if (priority >= 3) return i18n.t(`${NS}.priority_high`);
  if (priority >= 2) return i18n.t(`${NS}.priority_medium`);
  return i18n.t(`${NS}.priority_low`);
};

const KNOWN_TYPES = [
  'system',
  'workflow',
  'reminder',
  'alert',
  'message',
  'info',
  'success',
  'warning',
  'error',
];

const typeLabel = (type: string): string =>
  KNOWN_TYPES.includes(type) ? i18n.t(`${NS}.type_${type}`) : type;

const NotificationArchivePage: React.FC = () => {
  const { success, error } = useNotification();
  const queryClient = useQueryClient();
  const [showConfigModal, setShowConfigModal] = useState(false);
  const [selectedNotification, setSelectedNotification] = useState<ArchivedNotification | null>(
    null
  );

  const configQuery = useQuery<ArchiveConfig>({
    queryKey: QUERY_KEYS.AD_HOC.NOTIFICATION_ARCHIVE_CONFIG_BASE,
    queryFn: async () => {
      const res = await getArchiveConfig();
      if (res.success && res.data) {
        return res.data;
      }
      throw new Error(res.message || i18n.t(`${NS}.config_load_failed`));
    },
    staleTime: 5 * 60 * 1000,
  });
  const archiveConfig = configQuery.data ?? null;

  const updateConfigMutation = useMutation({
    mutationFn: async (config: ArchiveConfig) => {
      const res = await updateArchiveConfig(config);
      if (!res.success) {
        throw new Error(res.message || i18n.t(`${NS}.config_update_failed`));
      }
      return res;
    },
    onSuccess: () => {
      success(i18n.t(`${NS}.config_update_success`));
      setShowConfigModal(false);
      queryClient.invalidateQueries({
        queryKey: QUERY_KEYS.AD_HOC.NOTIFICATION_ARCHIVE_CONFIG_BASE,
        exact: false,
        refetchType: 'active',
      });
    },
    onError: (err: unknown) => {
      error((err as { message?: string }).message || i18n.t(`${NS}.config_update_failed`));
    },
  });

  const apiAdapter: CrudApiAdapter<ArchivedNotification> = {
    list: async (params) => {
      const page = params?.page || 1;
      const pageSize = params?.pageSize || 20;
      // 检索交给服务端（keyword 按 title/content ILIKE），跨页一致
      const keyword = (params?.search as string | undefined)?.trim() || undefined;
      const res = await getArchivedNotifications(page, pageSize, keyword);
      if (res.success && res.data) {
        return {
          data: res.data.notifications || [],
          total: res.data.total || 0,
        };
      }
      return { data: [], total: 0 };
    },
    create: async () => ({}) as unknown as ArchivedNotification,
    update: async () => ({}) as unknown as ArchivedNotification,
    delete: async () => {},
  };

  const handleViewDetail = useCallback((row: Record<string, unknown>) => {
    setSelectedNotification(row as unknown as ArchivedNotification);
  }, []);

  // 取消归档：后端把 is_archived 置回 false 并清空 archived_at
  const unarchiveMutation = useMutation({
    mutationFn: async (row: ArchivedNotification) => {
      const res = await unarchiveNotification(row.id);
      if (!res.success) {
        throw new Error(res.message || i18n.t(`${NS}.unarchive_failed`));
      }
      return res;
    },
    onSuccess: (_res, row) => {
      success(`${i18n.t(`${NS}.unarchive_success`)}${String(row.title ?? '')}`);
      queryClient.invalidateQueries({ queryKey: ['crud'], refetchType: 'active' });
    },
    onError: (err: unknown) => {
      error((err as { message?: string }).message || i18n.t(`${NS}.unarchive_failed`));
    },
  });

  const customRowActions = [
    {
      label: i18n.t(`${NS}.action_view_detail`),
      icon: <Eye size={16} />,
      onClick: handleViewDetail,
    },
    {
      label: i18n.t(`${NS}.action_unarchive`),
      icon: <RotateCcw size={16} />,
      onClick: (row: Record<string, unknown>) => {
        unarchiveMutation.mutate(row as unknown as ArchivedNotification);
      },
    },
  ];

  const headerContent = useMemo(() => {
    if (!archiveConfig) return null;
    return (
      <Box
        sx={(t) => ({
          bgcolor: 'warning.50',
          borderRadius: 3,
          p: 2,
          mb: 2,
          border: 1,
          // 暗色下 warning.50 已被反相成深棕，边框/正文要跟着提亮
          borderColor: t.palette.mode === 'dark' ? 'warning.700' : 'warning.200',
        })}
      >
        <Box
          sx={{
            display: 'flex',
            alignItems: 'center',
            justifyContent: 'space-between',
            gap: 2,
            flexWrap: 'wrap',
          }}
        >
          <Box sx={{ display: 'flex', alignItems: 'center' }}>
            <Settings sx={{ width: 20, height: 20, color: 'warning.700', mr: 1 }} />
            <Typography
              variant='body2'
              sx={(t) => ({
                fontWeight: 500,
                color: t.palette.mode === 'dark' ? 'warning.200' : 'warning.900',
              })}
            >
              {archiveConfig.enabled
                ? i18n.t(`${NS}.config_summary_enabled`, {
                    days: archiveConfig.auto_archive_days,
                    retention: archiveConfig.retention_days,
                  })
                : i18n.t(`${NS}.config_summary_disabled`)}
            </Typography>
          </Box>
          <Typography
            component='span'
            sx={(t) => ({
              fontSize: designTokens.typography.fontSize.scale['0.875rem'],
              color: archiveConfig.enabled
                ? 'success.main'
                : t.palette.mode === 'dark'
                  ? 'warning.300'
                  : 'warning.800',
            })}
          >
            {archiveConfig.enabled
              ? i18n.t(`${NS}.status_enabled`)
              : i18n.t(`${NS}.status_disabled`)}
          </Typography>
        </Box>
      </Box>
    );
  }, [archiveConfig]);

  const schemaWithHeader = {
    ...archiveNotificationSchema,
    headerContent,
  };

  // 归档配置入口：此前 setShowConfigModal 全页无调用点，弹窗成为死 UI
  const pageActions = [
    {
      label: i18n.t(`${NS}.config_open`),
      icon: <Settings size={16} />,
      variant: 'outlined' as const,
      onClick: () => setShowConfigModal(true),
      disabled: !archiveConfig,
      tooltip: !archiveConfig ? i18n.t(`${NS}.config_load_failed`) : undefined,
    },
  ];

  return (
    <PageContainer
      title={i18n.t(`${NS}.title`)}
      subtitle={i18n.t(`${NS}.subtitle`)}
      actions={pageActions}
    >
      <CrudPage
        schema={schemaWithHeader}
        apiAdapter={apiAdapter}
        customRowActions={customRowActions}
        headerContent={headerContent}
      />
      {showConfigModal && archiveConfig && (
        <ArchiveConfigModal
          config={archiveConfig}
          submitting={updateConfigMutation.isPending}
          onClose={() => setShowConfigModal(false)}
          onSubmit={(config) => updateConfigMutation.mutate(config)}
        />
      )}
      {selectedNotification && (
        <ArchivedNotificationDetailModal
          notification={selectedNotification}
          onClose={() => setSelectedNotification(null)}
        />
      )}
    </PageContainer>
  );
};

interface ArchiveConfigModalProps {
  config: ArchiveConfig;
  submitting: boolean;
  onClose: () => void;
  onSubmit: (config: ArchiveConfig) => void;
}

const ArchiveConfigModal: React.FC<ArchiveConfigModalProps> = ({
  config,
  submitting,
  onClose,
  onSubmit,
}) => {
  const theme = useTheme();
  const [formData, setFormData] = useState<ArchiveConfig>(config);
  const autoDaysInvalid =
    !Number.isInteger(formData.auto_archive_days) ||
    formData.auto_archive_days < DAYS_MIN ||
    formData.auto_archive_days > DAYS_MAX;
  const retentionInvalid =
    !Number.isInteger(formData.retention_days) ||
    formData.retention_days < DAYS_MIN ||
    formData.retention_days > DAYS_MAX;
  const invalid = autoDaysInvalid || retentionInvalid;

  const numberInputStyle: React.CSSProperties = {
    width: '100%',
    padding: `${designTokens.spacing.sm} 12px`,
    border: '1px solid',
    borderColor: theme.palette.grey[300],
    borderRadius: 8,
    outline: 'none',
  };

  return (
    <Dialog
      open
      onClose={onClose}
      maxWidth='sm'
      fullWidth
    >
      <DialogTitle>{i18n.t(`${NS}.config_dialog_title`)}</DialogTitle>
      <DialogContent>
        <Box sx={{ p: 1, display: 'flex', flexDirection: 'column', gap: 2 }}>
          <Box
            sx={{
              display: 'flex',
              alignItems: 'center',
              justifyContent: 'space-between',
            }}
          >
            <Typography
              variant='body2'
              sx={{ fontWeight: 500, color: 'grey.700' }}
            >
              {i18n.t(`${NS}.config_enabled_label`)}
            </Typography>
            <Box
              role='switch'
              aria-checked={formData.enabled}
              aria-label={i18n.t(`${NS}.config_enabled_label`)}
              tabIndex={0}
              onClick={() => setFormData({ ...formData, enabled: !formData.enabled })}
              onKeyDown={(event) => {
                if (event.key === 'Enter' || event.key === ' ') {
                  event.preventDefault();
                  setFormData({ ...formData, enabled: !formData.enabled });
                }
              }}
              sx={{
                position: 'relative',
                display: 'inline-flex',
                width: 44,
                height: 24,
                borderRadius: 'lg',
                alignItems: 'center',
                bgcolor: formData.enabled ? 'primary.main' : 'grey.300',
                cursor: 'pointer',
                transition: 'background-color 0.2s',
              }}
            >
              <Box
                sx={{
                  position: 'absolute',
                  width: 16,
                  height: 16,
                  borderRadius: '50%',
                  bgcolor: 'background.paper',
                  transition: 'transform 0.2s',
                  transform: formData.enabled ? 'translateX(20px)' : 'translateX(4px)',
                }}
              />
            </Box>
          </Box>
          <Box>
            <Typography
              variant='body2'
              sx={{ fontWeight: 500, color: 'grey.700', mb: 0.5 }}
            >
              {i18n.t(`${NS}.config_auto_archive_days_label`)}
            </Typography>
            <input
              type='number'
              min={DAYS_MIN}
              max={DAYS_MAX}
              value={Number.isFinite(formData.auto_archive_days) ? formData.auto_archive_days : ''}
              onChange={(e) =>
                setFormData({
                  ...formData,
                  auto_archive_days: Number.parseInt(e.target.value, 10),
                })
              }
              style={numberInputStyle}
            />
            <Typography
              variant='caption'
              sx={{
                color: autoDaysInvalid ? 'error.main' : 'text.secondary',
                mt: 0.5,
                display: 'block',
              }}
            >
              {autoDaysInvalid
                ? i18n.t(`${NS}.config_days_error`, { min: DAYS_MIN, max: DAYS_MAX })
                : i18n.t(`${NS}.config_auto_archive_days_hint`)}
            </Typography>
          </Box>
          <Box>
            <Typography
              variant='body2'
              sx={{ fontWeight: 500, color: 'grey.700', mb: 0.5 }}
            >
              {i18n.t(`${NS}.config_retention_days_label`)}
            </Typography>
            <input
              type='number'
              min={DAYS_MIN}
              max={DAYS_MAX}
              value={Number.isFinite(formData.retention_days) ? formData.retention_days : ''}
              onChange={(e) =>
                setFormData({
                  ...formData,
                  retention_days: Number.parseInt(e.target.value, 10),
                })
              }
              style={numberInputStyle}
            />
            <Typography
              variant='caption'
              sx={{
                color: retentionInvalid ? 'error.main' : 'text.secondary',
                mt: 0.5,
                display: 'block',
              }}
            >
              {retentionInvalid
                ? i18n.t(`${NS}.config_days_error`, { min: DAYS_MIN, max: DAYS_MAX })
                : i18n.t(`${NS}.config_retention_days_hint`)}
            </Typography>
          </Box>
        </Box>
      </DialogContent>
      <DialogActions>
        <Button onClick={onClose}>{i18n.t(`${NS}.cancel`)}</Button>
        <Button
          onClick={() => onSubmit(formData)}
          variant='contained'
          disabled={invalid || submitting}
        >
          {submitting ? i18n.t(`${NS}.saving`) : i18n.t(`${NS}.save`)}
        </Button>
      </DialogActions>
    </Dialog>
  );
};

const LabelText: React.FC<{ children: React.ReactNode }> = ({ children }) => (
  <Typography
    variant='caption'
    sx={{
      fontWeight: 500,
      color: 'text.secondary',
      textTransform: 'uppercase',
      mb: 0.5,
      display: 'block',
    }}
  >
    {children}
  </Typography>
);

interface ArchivedNotificationDetailModalProps {
  notification: ArchivedNotification;
  onClose: () => void;
}

const ArchivedNotificationDetailModal: React.FC<ArchivedNotificationDetailModalProps> = ({
  notification,
  onClose,
}) => (
  <Dialog
    open
    onClose={onClose}
    maxWidth='md'
    fullWidth
  >
    <DialogTitle>{i18n.t(`${NS}.detail_title`)}</DialogTitle>
    <DialogContent>
      <Box sx={{ p: 1, display: 'flex', flexDirection: 'column', gap: 2 }}>
        <Box>
          <LabelText>{i18n.t(`${NS}.field_title`)}</LabelText>
          <Typography sx={{ color: 'grey.900' }}>{notification.title}</Typography>
        </Box>
        <Box>
          <LabelText>{i18n.t(`${NS}.field_content`)}</LabelText>
          <Typography sx={{ color: 'grey.700' }}>{notification.content}</Typography>
        </Box>
        <Box sx={{ display: 'grid', gridTemplateColumns: '1fr 1fr', gap: 2 }}>
          <Box>
            <LabelText>{i18n.t(`${NS}.field_type`)}</LabelText>
            <Typography sx={{ color: 'grey.700' }}>
              {typeLabel(notification.notification_type)}
            </Typography>
          </Box>
          <Box>
            <LabelText>{i18n.t(`${NS}.field_priority`)}</LabelText>
            <Typography sx={{ color: 'grey.700' }}>
              {priorityLabel(notification.priority)}
            </Typography>
          </Box>
        </Box>
        <Box sx={{ display: 'grid', gridTemplateColumns: '1fr 1fr', gap: 2 }}>
          <Box>
            <LabelText>{i18n.t(`${NS}.field_created_at`)}</LabelText>
            <Typography sx={{ color: 'grey.700' }}>
              {formatTime(notification.created_at)}
            </Typography>
          </Box>
          <Box>
            <LabelText>{i18n.t(`${NS}.field_archived_at`)}</LabelText>
            <Typography sx={{ color: 'grey.700' }}>
              {formatTime(notification.archived_at)}
            </Typography>
          </Box>
        </Box>
        {notification.read_at && (
          <Box>
            <LabelText>{i18n.t(`${NS}.field_read_at`)}</LabelText>
            <Typography sx={{ color: 'grey.700' }}>{formatTime(notification.read_at)}</Typography>
          </Box>
        )}
      </Box>
    </DialogContent>
    <DialogActions>
      <Button onClick={onClose}>{i18n.t(`${NS}.close`)}</Button>
    </DialogActions>
  </Dialog>
);

export default NotificationArchivePage;
