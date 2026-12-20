import { useState, useEffect } from 'react';
import styles from './BIDashboardPage.module.css';
import { useQuery, useMutation, useQueryClient } from '@tanstack/react-query';
import {
  Plus,
  Edit2,
  Trash2,
  Copy,
  Eye,
  EyeOff,
  LayoutDashboard,
  FolderOpen,
  BarChart3,
  Users,
  RefreshCw,
  Share2,
  Upload,
} from 'lucide-react';
import i18n from '@/i18n';
import {
  Alert,
  Box,
  Typography,
  Button,
  TextField,
  Dialog,
  DialogTitle,
  DialogContent,
  DialogActions,
  Tabs,
  Tab,
  MenuItem,
  useTheme,
} from '@mui/material';
import {
  fetchDashboards,
  createDashboard,
  deleteDashboard,
  cloneDashboard,
  updateDashboard,
  fetchDashboardTemplates,
  createDashboardFromTemplate,
  fetchDashboard,
  fetchPublicDashboards,
  fetchUserDashboards,
  refreshDashboard,
  shareDashboard,
  listDashboardShares,
  deleteShareLink,
  importDashboard,
  chartLinkApi,
  type Dashboard,
  type DashboardTemplate,
  type DashboardShareLink,
  type ChartLinkRule,
} from '@/api/bi';
import {
  DashboardEditor,
  type DashboardWidget,
  type DashboardConfig,
} from '@/components/bi/DashboardEditor';
import { DashboardTemplateManager } from '@/components/bi/DashboardTemplateManager';
import { CardListTemplate, type CardRenderConfig, type CardAction } from '@/components/templates';
import { PageContainer } from '@/components/common';
import { logger } from '@/utils/logger';
import { QUERY_KEYS } from '@/lib/reactQuery';
import { useNotificationStore } from '@/store';
import { extractErrorMessage } from '@/utils/errors';

type ViewMode = 'list' | 'editor';
type TabType = 'dashboards' | 'templates' | 'public';
interface CreateDialogState {
  open: boolean;
  useTemplate: boolean;
  selectedTemplateId: string | null;
  name: string;
  description: string;
}
const BIDashboardPage = () => {
  const theme = useTheme();
  const queryClient = useQueryClient();
  const [viewMode, setViewMode] = useState<ViewMode>('list');
  const [activeTab, setActiveTab] = useState<TabType>('dashboards');
  const [searchTerm, setSearchTerm] = useState('');
  const [selectedDashboard, setSelectedDashboard] = useState<Dashboard | null>(null);
  // 编辑器里展示的联动规则：进入编辑态前必须先成功读取，避免保存时把服务端配置静默覆盖成空
  const [editorLinks, setEditorLinks] = useState<ChartLinkRule[]>([]);
  const [publicOwnerId, setPublicOwnerId] = useState<string | null>(null);
  const [createDialog, setCreateDialog] = useState<CreateDialogState>({
    open: false,
    useTemplate: false,
    selectedTemplateId: null,
    name: '',
    description: '',
  });
  const addNotification = useNotificationStore((state) => state.addNotification);
  const [shareDialog, setShareDialog] = useState<{
    open: boolean;
    dashboard: Dashboard | null;
  }>({ open: false, dashboard: null });
  const [sharedWithText, setSharedWithText] = useState('');
  const [sharePermission, setSharePermission] = useState('view');
  const [shareExpiresAt, setShareExpiresAt] = useState('');
  const [shareError, setShareError] = useState<string | null>(null);
  const [createdShareUrl, setCreatedShareUrl] = useState<string | null>(null);
  const [importDialog, setImportDialog] = useState<{
    open: boolean;
    json: string;
    error: string | null;
  }>({
    open: false,
    json: '',
    error: null,
  });
  const dashboardsQuery = useQuery<Dashboard[]>({
    queryKey: QUERY_KEYS.AD_HOC.BI_DASHBOARDS_BASE,
    queryFn: async () => {
      const res = await fetchDashboards();
      if (res.success && res.data) {
        return res.data.items || [];
      }
      return [];
    },
    staleTime: 5 * 60 * 1000,
  });
  const templatesQuery = useQuery<DashboardTemplate[]>({
    queryKey: QUERY_KEYS.AD_HOC.BI_DASHBOARD_TEMPLATES_BASE,
    queryFn: async () => {
      const res = await fetchDashboardTemplates();
      if (res.success && res.data) {
        return res.data.items || [];
      }
      return [];
    },
    staleTime: 5 * 60 * 1000,
  });
  const publicDashboardsQuery = useQuery<Dashboard[]>({
    queryKey: [...QUERY_KEYS.AD_HOC.BI_DASHBOARDS_BASE, 'public'],
    queryFn: async () => {
      const res = await fetchPublicDashboards();
      if (res.success && res.data) {
        return res.data.items || [];
      }
      return [];
    },
    enabled: activeTab === 'public',
    staleTime: 5 * 60 * 1000,
  });
  const userDashboardsQuery = useQuery<Dashboard[]>({
    queryKey: [...QUERY_KEYS.AD_HOC.BI_DASHBOARDS_BASE, 'user', publicOwnerId],
    queryFn: async () => {
      if (!publicOwnerId) return [];
      const res = await fetchUserDashboards(publicOwnerId);
      if (res.success && res.data) {
        return res.data.items || [];
      }
      return [];
    },
    enabled: !!publicOwnerId,
    staleTime: 5 * 60 * 1000,
  });
  const sharesQuery = useQuery({
    queryKey: ['bi', 'dashboard-shares', shareDialog.dashboard?.id ?? ''],
    queryFn: async () => {
      if (!shareDialog.dashboard) return [] as DashboardShareLink[];
      const res = (await listDashboardShares(shareDialog.dashboard.id)) as unknown as {
        success?: boolean;
        data?: { items?: DashboardShareLink[] };
      };
      return res?.data?.items ?? [];
    },
    enabled: shareDialog.open && !!shareDialog.dashboard,
    staleTime: 30 * 1000,
  });

  const dashboards = dashboardsQuery.data ?? [];
  const templates = templatesQuery.data ?? [];
  const loading = dashboardsQuery.isLoading;
  useEffect(() => {
    if (dashboardsQuery.isError) {
      logger.error('Failed to load dashboards:', dashboardsQuery.error);
    }
    if (templatesQuery.isError) {
      logger.error('Failed to load templates:', templatesQuery.error);
    }
  }, [
    dashboardsQuery.isError,
    dashboardsQuery.error,
    templatesQuery.isError,
    templatesQuery.error,
  ]);
  const createMutation = useMutation({
    mutationFn: async ({
      data,
      useTemplate,
      templateId,
    }: {
      data: Partial<Dashboard>;
      useTemplate: boolean;
      templateId: string | null;
    }) => {
      if (useTemplate && templateId) {
        return await createDashboardFromTemplate(templateId, data);
      }
      return await createDashboard(data);
    },
    onSuccess: () => {
      queryClient.invalidateQueries({
        queryKey: QUERY_KEYS.AD_HOC.BI_DASHBOARDS_BASE,
        exact: false,
        refetchType: 'active',
      });
      setCreateDialog({
        open: false,
        useTemplate: false,
        selectedTemplateId: null,
        name: '',
        description: '',
      });
    },
    onError: (error: unknown) => {
      logger.error('Failed to create dashboard:', error);
    },
  });
  const deleteMutation = useMutation({
    mutationFn: (id: string) => deleteDashboard(id),
    onSuccess: () => {
      queryClient.invalidateQueries({
        queryKey: QUERY_KEYS.AD_HOC.BI_DASHBOARDS_BASE,
        exact: false,
        refetchType: 'active',
      });
    },
    onError: (error: unknown) => {
      logger.error('Failed to delete dashboard:', error);
    },
  });
  const cloneMutation = useMutation({
    mutationFn: (id: string) => cloneDashboard(id),
    onSuccess: () => {
      queryClient.invalidateQueries({
        queryKey: QUERY_KEYS.AD_HOC.BI_DASHBOARDS_BASE,
        exact: false,
        refetchType: 'active',
      });
    },
    onError: (error: unknown) => {
      logger.error('Failed to clone dashboard:', error);
    },
  });
  const togglePublicMutation = useMutation({
    mutationFn: (dashboard: Dashboard) =>
      updateDashboard(dashboard.id, { is_public: !dashboard.is_public }),
    onSuccess: () => {
      queryClient.invalidateQueries({
        queryKey: QUERY_KEYS.AD_HOC.BI_DASHBOARDS_BASE,
        exact: false,
        refetchType: 'active',
      });
    },
    onError: (error: unknown) => {
      logger.error('Failed to update dashboard:', error);
    },
  });
  const saveMutation = useMutation({
    mutationFn: async ({
      config,
      links,
      selectedDashboard,
    }: {
      config: DashboardConfig;
      links: ChartLinkRule[];
      selectedDashboard: Dashboard | null;
    }) => {
      const data: Partial<Dashboard> = {
        name: config.name,
        description: config.description || '',
        layout: { widgets: config.widgets },
      };
      if (selectedDashboard) {
        const res = (await updateDashboard(selectedDashboard.id, data)) as unknown as {
          success?: boolean;
          message?: string;
        };
        if (res?.success === false) {
          throw new Error(res.message ?? i18n.t('bi.bi_dashboard_page.save_failed'));
        }
        // 联动规则是独立列（chart_link_config），整体覆盖写；看板本体保存成功后再写
        const linkRes = await chartLinkApi.save(selectedDashboard.id, links);
        if (linkRes.success === false) {
          throw new Error(linkRes.message ?? i18n.t('bi.bi_dashboard_page.links_save_failed'));
        }
        return res;
      }
      // 新建看板时编辑器里还没有任何组件，联动规则必然为空，不需要额外写
      return await createDashboard({
        ...data,
        owner_id: 'current-user',
        is_public: false,
      });
    },
    onSuccess: () => {
      queryClient.invalidateQueries({
        queryKey: QUERY_KEYS.AD_HOC.BI_DASHBOARDS_BASE,
        exact: false,
        refetchType: 'active',
      });
      setViewMode('list');
    },
    onError: (error: unknown) => {
      logger.error('Failed to save dashboard:', error);
      addNotification({
        type: 'error',
        message: extractErrorMessage(error, i18n.t('bi.bi_dashboard_page.save_failed')),
      });
    },
  });
  const handleCreateDashboard = () => {
    const data: Partial<Dashboard> = {
      name: createDialog.name || i18n.t('bi.bi_dashboard_page.name_label'),
      description: createDialog.description,
      owner_id: 'current-user',
      is_public: false,
    };
    createMutation.mutate({
      data,
      useTemplate: createDialog.useTemplate,
      templateId: createDialog.selectedTemplateId,
    });
  };
  const handleDeleteDashboard = (id: string) => {
    if (!confirm(i18n.t('bi.bi_dashboard_page.confirm'))) return;
    deleteMutation.mutate(id);
  };
  const handleCloneDashboard = (id: string) => {
    cloneMutation.mutate(id);
  };
  const handleTogglePublic = (dashboard: Dashboard) => {
    togglePublicMutation.mutate(dashboard);
  };
  const refreshMutation = useMutation({
    mutationFn: (id: string) => refreshDashboard(id),
    onSuccess: () => {
      addNotification({ type: 'success', message: i18n.t('bi.bi_dashboard_page.refresh_ok') });
      queryClient.invalidateQueries({
        queryKey: QUERY_KEYS.AD_HOC.BI_DASHBOARDS_BASE,
        exact: false,
        refetchType: 'active',
      });
    },
    onError: (error) => {
      addNotification({
        type: 'error',
        message: `${i18n.t('bi.bi_dashboard_page.refresh_failed')}: ${extractErrorMessage(error)}`,
      });
    },
  });

  const shareMutation = useMutation({
    mutationFn: async (dashboardId: string) => {
      const sharedWith = sharedWithText
        .split(/[,，\s]+/)
        .map((v) => v.trim())
        .filter(Boolean);
      if (sharedWith.length === 0)
        throw new Error(i18n.t('bi.bi_dashboard_page.shared_with_required'));
      const payload: { shared_with: string[]; permission: string; expires_at?: string } = {
        shared_with: sharedWith,
        permission: sharePermission,
      };
      if (shareExpiresAt) {
        const d = new Date(shareExpiresAt);
        if (Number.isNaN(d.getTime()))
          throw new Error(i18n.t('bi.bi_dashboard_page.expires_label'));
        payload.expires_at = d.toISOString();
      }
      const res = (await shareDashboard(dashboardId, payload)) as unknown as {
        success?: boolean;
        message?: string;
        data?: { share_url?: string };
      };
      if (!res?.success)
        throw new Error(res?.message ?? i18n.t('bi.bi_dashboard_page.share_create_failed'));
      return res;
    },
    onSuccess: (res) => {
      setCreatedShareUrl(res?.data?.share_url ?? null);
      setShareError(null);
      setSharedWithText('');
      void sharesQuery.refetch();
    },
    onError: (error) => {
      setShareError(extractErrorMessage(error));
    },
  });

  const revokeMutation = useMutation({
    mutationFn: (shareId: string) => deleteShareLink(shareId),
    onSuccess: () => {
      addNotification({ type: 'success', message: i18n.t('bi.bi_dashboard_page.revoke_ok') });
      void sharesQuery.refetch();
    },
    onError: (error) => {
      addNotification({
        type: 'error',
        message: `${i18n.t('bi.bi_dashboard_page.revoke_failed')}: ${extractErrorMessage(error)}`,
      });
    },
  });

  const importMutation = useMutation({
    mutationFn: async () => {
      let parsed: unknown;
      try {
        parsed = JSON.parse(importDialog.json);
      } catch {
        throw new Error(i18n.t('bi.bi_dashboard_page.import_invalid'));
      }
      if (!parsed || typeof parsed !== 'object' || Array.isArray(parsed)) {
        throw new Error(i18n.t('bi.bi_dashboard_page.import_invalid'));
      }
      const rec = parsed as Record<string, unknown>;
      const name = typeof rec.name === 'string' ? rec.name.trim() : '';
      const ownerId = typeof rec.owner_id === 'string' ? rec.owner_id.trim() : '';
      const layout = rec.layout;
      if (!name || !ownerId || !layout || typeof layout !== 'object') {
        throw new Error(i18n.t('bi.bi_dashboard_page.import_invalid'));
      }
      const res = (await importDashboard({
        name,
        description: typeof rec.description === 'string' ? rec.description : undefined,
        layout: layout as Record<string, unknown>,
        owner_id: ownerId,
        is_public: typeof rec.is_public === 'boolean' ? rec.is_public : undefined,
      })) as unknown as { success?: boolean; message?: string };
      if (!res?.success)
        throw new Error(res?.message ?? i18n.t('bi.bi_dashboard_page.import_failed'));
      return res;
    },
    onSuccess: () => {
      addNotification({ type: 'success', message: i18n.t('bi.bi_dashboard_page.import_ok') });
      setImportDialog({ open: false, json: '', error: null });
      queryClient.invalidateQueries({
        queryKey: QUERY_KEYS.AD_HOC.BI_DASHBOARDS_BASE,
        exact: false,
        refetchType: 'active',
      });
    },
    onError: (error) => {
      setImportDialog((prev) => ({ ...prev, error: extractErrorMessage(error) }));
    },
  });

  const handleOpenEditor = async (dashboard?: Dashboard) => {
    if (dashboard?.id) {
      try {
        const res = await fetchDashboard(dashboard.id);
        if (res.success && res.data) {
          // 先把联动配置读回来；读不到就不进编辑态（否则保存会把服务端的规则整块覆盖成空）
          const linkRes = await chartLinkApi.list(dashboard.id);
          if (!linkRes.success || !linkRes.data) {
            addNotification({
              type: 'error',
              message: linkRes.message ?? i18n.t('bi.bi_dashboard_page.links_load_failed'),
            });
            return;
          }
          setEditorLinks(linkRes.data.links ?? []);
          setSelectedDashboard({ ...dashboard, ...(res.data as Dashboard) });
          setViewMode('editor');
          return;
        }
      } catch (error: unknown) {
        logger.error('Failed to load dashboard detail:', error);
        addNotification({
          type: 'error',
          message: extractErrorMessage(error, i18n.t('bi.bi_dashboard_page.links_load_failed')),
        });
        return;
      }
    }
    setEditorLinks([]);
    setSelectedDashboard(dashboard || null);
    setViewMode('editor');
  };
  const handleSaveDashboard = (config: DashboardConfig, links: ChartLinkRule[]) => {
    saveMutation.mutate({ config, links, selectedDashboard });
  };
  const filteredDashboards = dashboards.filter(
    (d) =>
      d.name.toLowerCase().includes(searchTerm.toLowerCase()) ||
      d.description?.toLowerCase().includes(searchTerm.toLowerCase())
  );

  if (viewMode === 'editor') {
    return (
      <DashboardEditor
        initialConfig={
          selectedDashboard?.layout
            ? {
                id: selectedDashboard.id,
                name: selectedDashboard.name,
                description: selectedDashboard.description || '',
                widgets: (selectedDashboard.layout?.widgets as DashboardWidget[]) || [],
              }
            : undefined
        }
        initialLinks={editorLinks}
        onSave={handleSaveDashboard}
        onCancel={() => {
          setViewMode('list');
          setSelectedDashboard(null);
        }}
      />
    );
  }

  // CardListTemplate 配置
  const cardConfig: CardRenderConfig = {
    title: (item) => (item as unknown as Dashboard).name,
    description: (item) => (item as unknown as Dashboard).description || '',
    icon: <LayoutDashboard />,
    iconBgColor: 'indigo.light',
    meta: [
      {
        field: 'created_at',
        label: '',
        format: (value) => new Date(value as string).toLocaleDateString(),
      },
    ],
    status: {
      field: 'is_public',
      options: {
        true: { label: i18n.t('bi.bi_dashboard_page.public_badge'), color: 'primary' },
      },
    },
  };

  const cardActions: CardAction[] = [
    {
      label: i18n.t('bi.bi_dashboard_page.edit'),
      icon: <Edit2 />,
      onClick: (item) => handleOpenEditor(item as unknown as Dashboard),
    },
    {
      label: i18n.t('bi.bi_dashboard_page.refresh_action'),
      icon: <RefreshCw />,
      onClick: (item) => refreshMutation.mutate((item as unknown as Dashboard).id),
    },
    {
      label: i18n.t('bi.bi_dashboard_page.share_action'),
      icon: <Share2 />,
      onClick: (item) => {
        setShareDialog({ open: true, dashboard: item as unknown as Dashboard });
        setSharedWithText('');
        setSharePermission('view');
        setShareExpiresAt('');
        setShareError(null);
        setCreatedShareUrl(null);
      },
    },
    {
      label: i18n.t('bi.bi_dashboard_page.clone'),
      icon: <Copy />,
      onClick: (item) => handleCloneDashboard((item as unknown as Dashboard).id),
    },
    {
      label: i18n.t('bi.bi_dashboard_page.visibility'),
      icon: (item) => ((item as unknown as Dashboard).is_public ? <Eye /> : <EyeOff />),
      onClick: (item) => handleTogglePublic(item as unknown as Dashboard),
    },
    {
      label: i18n.t('bi.bi_dashboard_page.delete'),
      icon: <Trash2 />,
      color: 'error',
      onClick: (item) => handleDeleteDashboard((item as unknown as Dashboard).id),
    },
  ];

  return (
    <PageContainer
      title={i18n.t('bi.bi_dashboard_page.bi_heading')}
      subtitle={i18n.t('bi.bi_dashboard_page.subtitle')}
      headerProps={{
        pageIcon: <BarChart3 className={styles.il1} />,
        pageGradient: `linear-gradient(135deg, ${theme.palette.secondary[400]} 0%, ${theme.palette.secondary[600]} 100%)`,
      }}
      padding={false}
      maxWidth={false}
    >
      <Box sx={{ p: 3 }}>
        {/* Tab 栏 */}
        <Box
          sx={{
            display: 'flex',
            justifyContent: 'space-between',
            alignItems: 'center',
            mb: 3,
          }}
        >
          <Tabs
            value={activeTab}
            onChange={(_, newValue) => setActiveTab(newValue)}
            sx={{ minWidth: 200 }}
          >
            <Tab
              value='dashboards'
              label={i18n.t('bi.bi_dashboard_page.dashboard_tab')}
              icon={<LayoutDashboard size={18} />}
              iconPosition='start'
            />
            <Tab
              value='templates'
              label={i18n.t('bi.bi_dashboard_page.template_tab')}
              icon={<FolderOpen size={18} />}
              iconPosition='start'
            />
            <Tab
              value='public'
              label={i18n.t('bi.bi_dashboard_page.k24')}
              icon={<Users size={18} />}
              iconPosition='start'
            />
          </Tabs>
          {activeTab === 'dashboards' && (
            <Button
              size='small'
              variant='outlined'
              startIcon={<Upload size={16} />}
              onClick={() => setImportDialog({ open: true, json: '', error: null })}
            >
              {i18n.t('bi.bi_dashboard_page.import_action')}
            </Button>
          )}
        </Box>

        {activeTab === 'public' ? (
          <Box>
            <Typography
              variant='body2'
              color='text.secondary'
              sx={{ mb: 2 }}
            >
              {i18n.t('bi.bi_dashboard_page.k20')}
            </Typography>
            <CardListTemplate
              title=''
              subtitle=''
              data={(publicDashboardsQuery.data ?? []) as unknown as Record<string, unknown>[]}
              cardConfig={cardConfig}
              cardActions={[
                {
                  label: i18n.t('bi.bi_dashboard_page.k21'),
                  icon: <Users />,
                  onClick: (item) =>
                    setPublicOwnerId((item as unknown as Dashboard).owner_id ?? null),
                },
              ]}
              loading={publicDashboardsQuery.isLoading}
              gridColumns={{ xs: 1, sm: 1, md: 1, lg: 1, xl: 3 }}
              showStatsOverview={false}
              showViewToggle={false}
            />
            {publicOwnerId && (
              <Box sx={{ mt: 4 }}>
                <Box
                  sx={{
                    display: 'flex',
                    alignItems: 'center',
                    justifyContent: 'space-between',
                    mb: 2,
                  }}
                >
                  <Typography
                    variant='subtitle1'
                    sx={{ fontWeight: 600 }}
                  >
                    {i18n.t('bi.bi_dashboard_page.k22')}: {publicOwnerId}
                  </Typography>
                  <Button
                    size='small'
                    onClick={() => setPublicOwnerId(null)}
                  >
                    {i18n.t('bi.bi_dashboard_page.k23')}
                  </Button>
                </Box>
                <CardListTemplate
                  title=''
                  subtitle=''
                  data={(userDashboardsQuery.data ?? []) as unknown as Record<string, unknown>[]}
                  cardConfig={cardConfig}
                  cardActions={[]}
                  loading={userDashboardsQuery.isLoading}
                  gridColumns={{ xs: 1, sm: 1, md: 1, lg: 1, xl: 3 }}
                  showStatsOverview={false}
                  showViewToggle={false}
                />
              </Box>
            )}
          </Box>
        ) : activeTab === 'templates' ? (
          <DashboardTemplateManager
            onDashboardCreated={() => {
              setActiveTab('dashboards');
              queryClient.invalidateQueries({
                queryKey: QUERY_KEYS.AD_HOC.BI_DASHBOARDS_BASE,
                exact: false,
                refetchType: 'active',
              });
            }}
          />
        ) : (
          <CardListTemplate
            title=''
            subtitle=''
            data={filteredDashboards as unknown as Record<string, unknown>[]}
            cardConfig={cardConfig}
            cardActions={cardActions}
            loading={loading}
            search={{
              value: searchTerm,
              onChange: setSearchTerm,
              placeholder: i18n.t('bi.bi_dashboard_page.search'),
            }}
            addButton={{
              text: i18n.t('pages.bi_dashboard_page.k0'),
              icon: <Plus />,
              onClick: () => setCreateDialog({ ...createDialog, open: true }),
            }}
            emptyState={{
              title: i18n.t('bi.bi_dashboard_page.k0'),
              description: i18n.t('bi.bi_dashboard_page.k1'),
              actionLabel: i18n.t('pages.bi_dashboard_page.k3'),
              onAction: () => setCreateDialog({ ...createDialog, open: true }),
            }}
            onCardClick={(item) => handleOpenEditor(item as unknown as Dashboard)}
            gridColumns={{ xs: 1, sm: 1, md: 1, lg: 1, xl: 3 }}
            showStatsOverview={false}
            showViewToggle={false}
          />
        )}
      </Box>

      {/* 创建 Dialog（保留：含模板单选列表，模板不提供） */}
      <Dialog
        open={createDialog.open}
        onClose={() => setCreateDialog({ ...createDialog, open: false })}
        maxWidth='sm'
        fullWidth
      >
        <DialogTitle>{i18n.t('bi.bi_dashboard_page.k6')}</DialogTitle>
        <DialogContent sx={{ mt: 2 }}>
          <TextField
            label={i18n.t('bi.bi_dashboard_page.name')}
            fullWidth
            value={createDialog.name}
            onChange={(e) => setCreateDialog({ ...createDialog, name: e.target.value })}
            sx={{ mb: 3 }}
          />
          <TextField
            label={i18n.t('bi.bi_dashboard_page.description')}
            multiline
            rows={2}
            fullWidth
            value={createDialog.description}
            onChange={(e) =>
              setCreateDialog({
                ...createDialog,
                description: e.target.value,
              })
            }
            sx={{ mb: 3 }}
          />
          <Box sx={{ display: 'flex', alignItems: 'center', gap: 2, mb: 3 }}>
            <input
              type='checkbox'
              checked={createDialog.useTemplate}
              onChange={(e) =>
                setCreateDialog({
                  ...createDialog,
                  useTemplate: e.target.checked,
                  selectedTemplateId: null,
                })
              }
            />
            <Typography variant='body1'>{i18n.t('bi.bi_dashboard_page.k7')}</Typography>
          </Box>
          {createDialog.useTemplate && templates.length > 0 && (
            <Box
              sx={{
                border: `1px solid ${theme.palette.action.selected}`,
                borderRadius: 'var(--radius-sm, 4px)',
                p: 2,
              }}
            >
              <Typography
                variant='body2'
                sx={{ mb: 2, fontWeight: 500 }}
              >
                {i18n.t('pages.bi_dashboard_page.k4')}
              </Typography>
              <Box sx={{ display: 'flex', flexDirection: 'column', gap: 2 }}>
                {templates.map((template) => (
                  <Box
                    key={template.id}
                    sx={{
                      display: 'flex',
                      alignItems: 'center',
                      gap: 2,
                      p: 2,
                      borderRadius: 'var(--radius-sm, 4px)',
                      cursor: 'pointer',
                      backgroundColor:
                        createDialog.selectedTemplateId === template.id
                          ? 'indigo.light'
                          : 'transparent',
                      '&:hover': { backgroundColor: 'action.hover' },
                    }}
                    onClick={() =>
                      setCreateDialog({
                        ...createDialog,
                        selectedTemplateId: template.id,
                      })
                    }
                  >
                    <input
                      type='radio'
                      checked={createDialog.selectedTemplateId === template.id}
                      onChange={() =>
                        setCreateDialog({
                          ...createDialog,
                          selectedTemplateId: template.id,
                        })
                      }
                    />
                    <FolderOpen sx={{ color: 'indigo.main' }} />
                    <div>
                      <Typography
                        variant='body1'
                        sx={{ fontWeight: 500 }}
                      >
                        {template.name}
                      </Typography>
                      {template.description && (
                        <Typography
                          variant='caption'
                          sx={{ color: 'text.secondary' }}
                        >
                          {template.description}
                        </Typography>
                      )}
                    </div>
                  </Box>
                ))}
              </Box>
            </Box>
          )}
        </DialogContent>
        <DialogActions>
          <Button onClick={() => setCreateDialog({ ...createDialog, open: false })}>
            {i18n.t('pages.bi_dashboard_page.k5')}
          </Button>
          <Button
            variant='contained'
            onClick={handleCreateDashboard}
            disabled={
              !createDialog.name || (createDialog.useTemplate && !createDialog.selectedTemplateId)
            }
          >
            {i18n.t('pages.bi_dashboard_page.k6')}
          </Button>
        </DialogActions>
      </Dialog>

      <Dialog
        open={importDialog.open}
        onClose={() => setImportDialog({ open: false, json: '', error: null })}
        maxWidth='sm'
        fullWidth
      >
        <DialogTitle>{i18n.t('bi.bi_dashboard_page.import_title')}</DialogTitle>
        <DialogContent>
          <Typography
            variant='caption'
            color='text.secondary'
            sx={{ display: 'block', mb: 1 }}
          >
            {i18n.t('bi.bi_dashboard_page.import_json_hint')}
          </Typography>
          <TextField
            fullWidth
            multiline
            minRows={8}
            size='small'
            label={i18n.t('bi.bi_dashboard_page.import_json_label')}
            placeholder={i18n.t('bi.bi_dashboard_page.import_json_placeholder')}
            value={importDialog.json}
            onChange={(e) =>
              setImportDialog((prev) => ({ ...prev, json: e.target.value, error: null }))
            }
          />
          {importDialog.error && (
            <Alert
              severity='error'
              sx={{ mt: 2 }}
            >
              {importDialog.error}
            </Alert>
          )}
        </DialogContent>
        <DialogActions>
          <Button onClick={() => setImportDialog({ open: false, json: '', error: null })}>
            {i18n.t('bi.bi_dashboard_page.close')}
          </Button>
          <Button
            variant='contained'
            disabled={importMutation.isPending}
            onClick={() => importMutation.mutate()}
          >
            {i18n.t('bi.bi_dashboard_page.import_submit')}
          </Button>
        </DialogActions>
      </Dialog>

      <Dialog
        open={shareDialog.open}
        onClose={() => setShareDialog({ open: false, dashboard: null })}
        maxWidth='sm'
        fullWidth
      >
        <DialogTitle>
          {i18n.t('bi.bi_dashboard_page.share_title')}
          {shareDialog.dashboard ? ` · ${shareDialog.dashboard.name}` : ''}
        </DialogTitle>
        <DialogContent>
          <TextField
            fullWidth
            size='small'
            label={i18n.t('bi.bi_dashboard_page.shared_with_label')}
            value={sharedWithText}
            onChange={(e) => setSharedWithText(e.target.value)}
            sx={{ mt: 1 }}
          />
          <TextField
            fullWidth
            size='small'
            select
            label={i18n.t('bi.bi_dashboard_page.permission_label')}
            value={sharePermission}
            onChange={(e) => setSharePermission(e.target.value)}
            sx={{ mt: 2 }}
          >
            <MenuItem value='view'>{i18n.t('bi.bi_dashboard_page.permission_view')}</MenuItem>
            <MenuItem value='edit'>{i18n.t('bi.bi_dashboard_page.permission_edit')}</MenuItem>
          </TextField>
          <TextField
            fullWidth
            size='small'
            type='datetime-local'
            label={i18n.t('bi.bi_dashboard_page.expires_label')}
            value={shareExpiresAt}
            onChange={(e) => setShareExpiresAt(e.target.value)}
            slotProps={{ inputLabel: { shrink: true } }}
            sx={{ mt: 2 }}
          />
          {shareError && (
            <Alert
              severity='error'
              sx={{ mt: 2 }}
            >
              {shareError}
            </Alert>
          )}
          {createdShareUrl && (
            <Alert
              severity='success'
              sx={{ mt: 2 }}
            >
              <Typography
                variant='caption'
                sx={{ display: 'block', wordBreak: 'break-all' }}
              >
                {i18n.t('bi.bi_dashboard_page.share_url_label')}: {createdShareUrl}
              </Typography>
              <Button
                size='small'
                onClick={() => {
                  void navigator.clipboard?.writeText(createdShareUrl);
                  addNotification({
                    type: 'success',
                    message: i18n.t('bi.bi_dashboard_page.copied'),
                  });
                }}
              >
                {i18n.t('bi.bi_dashboard_page.copy')}
              </Button>
            </Alert>
          )}
          <Typography
            variant='subtitle2'
            sx={{ mt: 3, mb: 1 }}
          >
            {i18n.t('bi.bi_dashboard_page.existing_shares')}
          </Typography>
          {sharesQuery.isLoading ? (
            <Typography
              variant='caption'
              color='text.secondary'
            >
              …
            </Typography>
          ) : (sharesQuery.data ?? []).length === 0 ? (
            <Typography
              variant='caption'
              color='text.secondary'
            >
              {i18n.t('bi.bi_dashboard_page.no_shares')}
            </Typography>
          ) : (
            <Box sx={{ display: 'flex', flexDirection: 'column', gap: 1 }}>
              {(sharesQuery.data ?? []).map((share) => (
                <Box
                  key={share.id}
                  sx={{
                    display: 'flex',
                    alignItems: 'center',
                    justifyContent: 'space-between',
                    gap: 2,
                    border: `1px solid ${theme.palette.action.selected}`,
                    borderRadius: 'var(--radius-sm, 4px)',
                    px: 1.5,
                    py: 1,
                  }}
                >
                  <Box sx={{ minWidth: 0 }}>
                    <Typography
                      variant='caption'
                      sx={{ display: 'block', wordBreak: 'break-all' }}
                    >
                      {share.share_url}
                    </Typography>
                    <Typography
                      variant='caption'
                      color='text.secondary'
                    >
                      {share.permission}
                      {share.expires_at ? ` · ${new Date(share.expires_at).toLocaleString()}` : ''}
                    </Typography>
                  </Box>
                  <Button
                    size='small'
                    color='error'
                    disabled={revokeMutation.isPending}
                    onClick={() => revokeMutation.mutate(share.id)}
                  >
                    {i18n.t('bi.bi_dashboard_page.revoke')}
                  </Button>
                </Box>
              ))}
            </Box>
          )}
        </DialogContent>
        <DialogActions>
          <Button onClick={() => setShareDialog({ open: false, dashboard: null })}>
            {i18n.t('bi.bi_dashboard_page.close')}
          </Button>
          <Button
            variant='contained'
            disabled={shareMutation.isPending || !shareDialog.dashboard}
            onClick={() => {
              if (shareDialog.dashboard) shareMutation.mutate(shareDialog.dashboard.id);
            }}
          >
            {i18n.t('bi.bi_dashboard_page.share_submit')}
          </Button>
        </DialogActions>
      </Dialog>
    </PageContainer>
  );
};
export default BIDashboardPage;
