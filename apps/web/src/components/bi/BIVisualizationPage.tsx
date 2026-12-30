import { designTokens } from '@topems/tokens';
import { useState, useEffect } from 'react';
import { useQuery, useMutation, useQueryClient } from '@tanstack/react-query';
import {
  Search,
  BarChart3,
  LineChart,
  PieChart,
  TrendingUp,
  TrendingDown,
  Trash2,
  Grid3X3,
  List,
  Settings,
  MousePointer,
  Type,
  Image,
  Table,
  Box as BoxIcon,
  Save,
  Play,
  RefreshCw,
} from 'lucide-react';
import i18n from '@/i18n';
import {
  Card,
  CardContent,
  CardHeader,
  TextField,
  Box,
  Typography,
  IconButton,
  FormControl,
  InputLabel,
  Select,
  MenuItem,
  Tooltip,
  Divider,
  Button,
  Alert,
  Chip,
  Switch,
} from '@mui/material';
import { DesignerTemplate } from '@/components/templates';
import {
  fetchWidgets,
  fetchWidgetsByDashboard,
  fetchWidget,
  fetchWidgetData,
  fetchWidgetRealtimeData,
  updateWidget,
  createWidget,
  deleteWidget,
  fetchDashboards,
  generateGaugeChart,
  annotationApi,
  widgetDrilldownApi,
  drilldownApi,
  type Widget,
  type GaugeChartResult,
  type ChartAnnotation,
  type ChartAnnotationType,
  type WidgetDrilldownConfig,
  type WidgetRealtimeData,
  type DrilldownPath,
} from '@/api/bi';
import { logger } from '@/utils/logger';
import { QUERY_KEYS } from '@/lib/reactQuery';
import { useNotificationStore } from '@/store';
import { extractErrorMessage } from '@/utils/errors';

interface VisualizationComponent {
  id: string;
  type: 'bar' | 'line' | 'pie' | 'gauge' | 'table' | 'text' | 'image' | 'metric';
  name: string;
  icon: React.ReactNode;
  description: string;
}
interface CanvasComponent {
  id: string;
  type: string;
  x: number;
  y: number;
  width: number;
  height: number;
  config: Record<string, unknown>;
}
const componentList: VisualizationComponent[] = [
  {
    id: 'bar',
    type: 'bar',
    name: i18n.t('bi.bi_visualization_page.k0'),
    icon: <BarChart3 size={20} />,
    description: i18n.t('bi.bi_visualization_page.k1'),
  },
  {
    id: 'line',
    type: 'line',
    name: i18n.t('bi.bi_visualization_page.k2'),
    icon: <LineChart size={20} />,
    description: i18n.t('bi.bi_visualization_page.k3'),
  },
  {
    id: 'pie',
    type: 'pie',
    name: i18n.t('bi.bi_visualization_page.k4'),
    icon: <PieChart size={20} />,
    description: i18n.t('bi.bi_visualization_page.k5'),
  },
  {
    id: 'gauge',
    type: 'gauge',
    name: i18n.t('bi.bi_visualization_page.k6'),
    icon: <TrendingUp size={20} />,
    description: i18n.t('bi.bi_visualization_page.k7'),
  },
  {
    id: 'table',
    type: 'table',
    name: i18n.t('bi.bi_visualization_page.k8'),
    icon: <Table size={20} />,
    description: i18n.t('bi.bi_visualization_page.k9'),
  },
  {
    id: 'text',
    type: 'text',
    name: i18n.t('bi.bi_visualization_page.k10'),
    icon: <Type size={20} />,
    description: i18n.t('bi.bi_visualization_page.k11'),
  },
  {
    id: 'image',
    type: 'image',
    name: i18n.t('bi.bi_visualization_page.k12'),
    icon: <Image size={20} />,
    description: i18n.t('bi.bi_visualization_page.k13'),
  },
  {
    id: 'metric',
    type: 'metric',
    name: i18n.t('bi.bi_visualization_page.k14'),
    icon: <TrendingDown size={20} />,
    description: i18n.t('bi.bi_visualization_page.k15'),
  },
];
const widgetToCanvasComponent = (widget: Widget): CanvasComponent => ({
  id: widget.id,
  type: widget.widget_type,
  x: widget.position?.x || 50,
  y: widget.position?.y || 50,
  width: widget.position?.w || 200,
  height: widget.position?.h || 150,
  config: widget.config || {},
});
const annotationTypeLabel = (type: string): string => {
  if (type === 'text') return i18n.t('bi.bi_visualization_page.annotation_type_text');
  if (type === 'marker') return i18n.t('bi.bi_visualization_page.annotation_type_marker');
  if (type === 'region') return i18n.t('bi.bi_visualization_page.annotation_type_region');
  return type;
};
const BIVisualizationPage = () => {
  const queryClient = useQueryClient();
  const [searchTerm, setSearchTerm] = useState('');
  const [filterType, setFilterType] = useState<string>('all');
  const [viewMode, setViewMode] = useState<'grid' | 'list'>('list');
  const [canvasComponents, setCanvasComponents] = useState<CanvasComponent[]>([]);
  const [selectedComponent, setSelectedComponent] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [, setIsDragging] = useState(false);
  const [dashboardId, setDashboardId] = useState<string>('');
  const [previewData, setPreviewData] = useState<unknown>(null);
  const [realtimeData, setRealtimeData] = useState<WidgetRealtimeData | null>(null);
  const [realtimeLoading, setRealtimeLoading] = useState(false);
  const [gaugeError, setGaugeError] = useState<string | null>(null);

  const dashboardsQuery = useQuery<Array<{ id: string; name?: string }>>({
    queryKey: QUERY_KEYS.AD_HOC.BI_DASHBOARDS_BASE,
    queryFn: async () => {
      const res = await fetchDashboards();
      if (res.success && res.data) {
        return (res.data.items || res.data || []) as Array<{ id: string; name?: string }>;
      }
      return [];
    },
    staleTime: 5 * 60 * 1000,
  });
  const widgetsQuery = useQuery<CanvasComponent[]>({
    queryKey: [...QUERY_KEYS.AD_HOC.BI_WIDGETS_BASE, dashboardId || 'all'],
    queryFn: async () => {
      // 选了仪表盘就按仪表盘拉，否则拉全部组件
      const res = dashboardId ? await fetchWidgetsByDashboard(dashboardId) : await fetchWidgets();
      if (res.success && res.data) {
        const widgets: Widget[] = res.data.items || res.data || [];
        return widgets.map(widgetToCanvasComponent);
      }
      return [];
    },
    staleTime: 5 * 60 * 1000,
  });
  useEffect(() => {
    if (widgetsQuery.data) {
      setCanvasComponents(widgetsQuery.data);
    }
  }, [widgetsQuery.data]);
  const loading = widgetsQuery.isLoading;
  useEffect(() => {
    if (widgetsQuery.isError) {
      logger.error('Failed to load widgets:', widgetsQuery.error);
      setError(i18n.t('bi.bi_visualization_page.fail'));
    } else {
      setError(null);
    }
  }, [widgetsQuery.isError, widgetsQuery.error]);
  const handleRefresh = () => {
    widgetsQuery.refetch();
  };
  const createMutation = useMutation({
    mutationFn: (data: Partial<Widget>) => createWidget(data),
    onSuccess: () => {
      queryClient.invalidateQueries({
        queryKey: QUERY_KEYS.AD_HOC.BI_WIDGETS_BASE,
        exact: false,
        refetchType: 'active',
      });
    },
    onError: (e: unknown) => {
      logger.error('Failed to create widget:', e);
    },
  });
  const deleteMutation = useMutation({
    mutationFn: (id: string) => deleteWidget(id),
    onSuccess: () => {
      queryClient.invalidateQueries({
        queryKey: QUERY_KEYS.AD_HOC.BI_WIDGETS_BASE,
        exact: false,
        refetchType: 'active',
      });
    },
    onError: (e: unknown) => {
      logger.error('Failed to delete widget:', e);
    },
  });
  const updateMutation = useMutation({
    mutationFn: ({ id, data }: { id: string; data: Partial<Widget> }) => updateWidget(id, data),
    onSuccess: () => {
      queryClient.invalidateQueries({
        queryKey: QUERY_KEYS.AD_HOC.BI_WIDGETS_BASE,
        exact: false,
        refetchType: 'active',
      });
      setError(null);
    },
    onError: (e: unknown) => {
      logger.error('Failed to update widget:', e);
      setError(i18n.t('bi.bi_visualization_page.fail'));
    },
  });
  const addNotification = useNotificationStore((state) => state.addNotification);

  const gaugeMutation = useMutation({
    mutationFn: async (componentId: string) => {
      const comp = canvasComponents.find((c) => c.id === componentId);
      if (!comp) throw new Error(i18n.t('bi.bi_visualization_page.gauge_invalid'));
      const value = Number(comp.config.gauge_value);
      const min = Number(comp.config.gauge_min);
      const max = Number(comp.config.gauge_max);
      if (
        !Number.isFinite(value) ||
        !Number.isFinite(min) ||
        !Number.isFinite(max) ||
        max <= min ||
        value < min ||
        value > max
      ) {
        throw new Error(i18n.t('bi.bi_visualization_page.gauge_invalid'));
      }
      const rawTitle = comp.config.title;
      const title = typeof rawTitle === 'string' && rawTitle.trim() ? rawTitle.trim() : undefined;
      const res = (await generateGaugeChart({ value, min, max, title })) as unknown as {
        success?: boolean;
        message?: string;
        data?: GaugeChartResult;
      };
      if (!res?.success || !res.data) {
        throw new Error(res?.message ?? i18n.t('bi.bi_visualization_page.gauge_generate_failed'));
      }
      return { componentId, result: res.data };
    },
    onSuccess: ({ componentId, result }) => {
      setCanvasComponents((prev) =>
        prev.map((c) =>
          c.id === componentId ? { ...c, config: { ...c.config, gauge_result: result } } : c
        )
      );
      setGaugeError(null);
      addNotification({
        type: 'success',
        message: i18n.t('bi.bi_visualization_page.gauge_generate_ok'),
      });
    },
    onError: (e: unknown) => {
      setGaugeError(extractErrorMessage(e));
    },
  });

  // 切换选中组件时清掉上一个组件的实时结果，避免面板串数据
  useEffect(() => {
    setRealtimeData(null);
  }, [selectedComponent]);

  // 选中组件时拉一次服务端详情，面板显示服务端记录而不是只靠本地状态
  const widgetDetailQuery = useQuery<Widget | null>({
    queryKey: ['ad-hoc', 'bi_widget_detail', selectedComponent],
    queryFn: async () => {
      const res = await fetchWidget(selectedComponent as string);
      return (res.success ? res.data : null) as Widget | null;
    },
    enabled: !!selectedComponent,
    staleTime: 60 * 1000,
  });

  // 图表注释：真实落库（bi.analytics_chart_annotations）。position 锚定在选中组件坐标，
  // 不在 UI 上做任意坐标拖拽，避免出现「看着能拖、实际只存了一个固定点」的假交互。
  const [annotationType, setAnnotationType] = useState<ChartAnnotationType>('text');
  const [annotationContent, setAnnotationContent] = useState('');
  const annotationsQuery = useQuery<ChartAnnotation[]>({
    queryKey: ['ad-hoc', 'bi_widget_annotations', selectedComponent],
    queryFn: async () => {
      const res = await annotationApi.list(selectedComponent as string);
      return res.success && res.data ? res.data.items : [];
    },
    enabled: !!selectedComponent,
    staleTime: 30 * 1000,
  });
  const createAnnotationMutation = useMutation({
    mutationFn: async () => {
      if (!selectedComponent)
        throw new Error(i18n.t('bi.bi_visualization_page.annotation_no_widget'));
      const content = annotationContent.trim();
      if (!content) throw new Error(i18n.t('bi.bi_visualization_page.annotation_content_required'));
      const comp = canvasComponents.find((c) => c.id === selectedComponent);
      const res = await annotationApi.create(selectedComponent, {
        type: annotationType,
        position: { x: comp?.x ?? 0, y: comp?.y ?? 0 },
        content,
      });
      if (!res.success || !res.data) {
        throw new Error(res.message ?? i18n.t('bi.bi_visualization_page.annotation_add_failed'));
      }
      return res.data;
    },
    onSuccess: () => {
      setAnnotationContent('');
      addNotification({
        type: 'success',
        message: i18n.t('bi.bi_visualization_page.annotation_added'),
      });
      void queryClient.invalidateQueries({
        queryKey: ['ad-hoc', 'bi_widget_annotations', selectedComponent],
        exact: true,
      });
    },
    onError: (e: unknown) => {
      addNotification({
        type: 'error',
        message: extractErrorMessage(e, i18n.t('bi.bi_visualization_page.annotation_add_failed')),
      });
    },
  });
  const deleteAnnotationMutation = useMutation({
    mutationFn: async (annotationId: string) => {
      const res = await annotationApi.remove(annotationId);
      if (!res.success) {
        throw new Error(res.message ?? i18n.t('bi.bi_visualization_page.annotation_remove_failed'));
      }
      return res.data;
    },
    onSuccess: () => {
      addNotification({
        type: 'success',
        message: i18n.t('bi.bi_visualization_page.annotation_removed'),
      });
      void queryClient.invalidateQueries({
        queryKey: ['ad-hoc', 'bi_widget_annotations', selectedComponent],
        exact: true,
      });
    },
    onError: (e: unknown) => {
      addNotification({
        type: 'error',
        message: extractErrorMessage(
          e,
          i18n.t('bi.bi_visualization_page.annotation_remove_failed')
        ),
      });
    },
  });
  // 组件级下钻配置：真实落库（bi.analytics_widgets.drilldown_config）。
  // 这里只做「是否启用 + 引用哪条下钻路径」，层级仍在 /drilldown/path 端点维护，不复制 levels。
  const [drilldownEnabled, setDrilldownEnabled] = useState(false);
  const [drilldownPathId, setDrilldownPathId] = useState('');
  const drilldownConfigQuery = useQuery<WidgetDrilldownConfig>({
    queryKey: ['ad-hoc', 'bi_widget_drilldown', selectedComponent],
    queryFn: async () => {
      const res = await widgetDrilldownApi.get(selectedComponent as string);
      if (res.success && res.data) return res.data.config;
      return { enabled: false, path_id: null, levels: [] };
    },
    enabled: !!selectedComponent,
    staleTime: 30 * 1000,
  });
  useEffect(() => {
    if (drilldownConfigQuery.data) {
      setDrilldownEnabled(drilldownConfigQuery.data.enabled);
      setDrilldownPathId(drilldownConfigQuery.data.path_id ?? '');
    }
  }, [drilldownConfigQuery.data]);
  const drilldownPathsQuery = useQuery<DrilldownPath[]>({
    queryKey: ['ad-hoc', 'bi_drilldown_paths'],
    queryFn: async () => {
      const res = await drilldownApi.listPaths();
      return res.success && res.data ? res.data.items : [];
    },
    staleTime: 5 * 60 * 1000,
  });
  const saveDrilldownMutation = useMutation({
    mutationFn: async () => {
      if (!selectedComponent)
        throw new Error(i18n.t('bi.bi_visualization_page.annotation_no_widget'));
      const res = await widgetDrilldownApi.save(selectedComponent, {
        enabled: drilldownEnabled,
        path_id: drilldownPathId || null,
        levels: drilldownConfigQuery.data?.levels ?? [],
      });
      if (!res.success || !res.data) {
        throw new Error(res.message ?? i18n.t('bi.bi_visualization_page.drilldown_save_failed'));
      }
      return res.data.config;
    },
    onSuccess: () => {
      addNotification({
        type: 'success',
        message: i18n.t('bi.bi_visualization_page.drilldown_saved'),
      });
      void queryClient.invalidateQueries({
        queryKey: ['ad-hoc', 'bi_widget_drilldown', selectedComponent],
        exact: true,
      });
    },
    onError: (e: unknown) => {
      addNotification({
        type: 'error',
        message: extractErrorMessage(e, i18n.t('bi.bi_visualization_page.drilldown_save_failed')),
      });
    },
  });
  const handleSaveComponent = () => {
    if (!selectedComponent) return;
    const comp = canvasComponents.find((c) => c.id === selectedComponent);
    if (!comp) return;
    updateMutation.mutate({
      id: comp.id,
      data: {
        widget_type: comp.type,
        config: comp.config as Widget['config'],
        position: { x: comp.x, y: comp.y, w: comp.width, h: comp.height },
      },
    });
  };
  const handlePreviewData = async () => {
    if (!selectedComponent) return;
    try {
      const res = await fetchWidgetData(selectedComponent);
      setPreviewData(res.success ? res.data : null);
    } catch (e) {
      logger.error('Failed to load widget data:', e);
      setPreviewData(null);
    }
  };
  // 组件实时数据：GET /widget/{id}/data/realtime，走 ChartService 按 query_config 真实查询，
  // 命中后端进程内缓存时带回 cached=true。手动点击触发，不做自动轮询，避免切组件就压后端。
  const handleLoadRealtimeData = async () => {
    if (!selectedComponent) return;
    setRealtimeLoading(true);
    try {
      const res = await fetchWidgetRealtimeData(selectedComponent);
      if (res.success && res.data) {
        setRealtimeData(res.data);
      } else {
        setRealtimeData(null);
        addNotification({
          type: 'error',
          message: res.message ?? i18n.t('bi.bi_visualization_page.realtime_failed'),
        });
      }
    } catch (e) {
      logger.error('Failed to load widget realtime data:', e);
      setRealtimeData(null);
      addNotification({
        type: 'error',
        message: extractErrorMessage(e, i18n.t('bi.bi_visualization_page.realtime_failed')),
      });
    } finally {
      setRealtimeLoading(false);
    }
  };
  const filteredComponents = componentList.filter((comp) => {
    const matchesSearch = comp.name.toLowerCase().includes(searchTerm.toLowerCase());
    const matchesType = filterType === 'all' || comp.type === filterType;
    return matchesSearch && matchesType;
  });
  const handleDragStart = (e: React.DragEvent, component: VisualizationComponent) => {
    e.dataTransfer.setData('componentType', component.type);
    setIsDragging(true);
  };
  const handleDragEnd = () => {
    setIsDragging(false);
  };
  const handleDrop = (e: React.DragEvent) => {
    e.preventDefault();
    const componentType = e.dataTransfer.getData('componentType');
    if (componentType) {
      const newComponentData: Partial<Widget> = {
        name: i18n.t('bi.bi_visualization_page.new_component'),
        widget_type: componentType,
        config: { title: i18n.t('bi.bi_visualization_page.new_component') },
        position: {
          x: 50,
          y: 50,
          w: 200,
          h: 150,
        },
      };
      createMutation.mutate(newComponentData);
    }
    setIsDragging(false);
  };
  const handleDeleteComponent = (id: string) => {
    deleteMutation.mutate(id);
    if (selectedComponent === id) {
      setSelectedComponent(null);
    }
  };
  const getComponentIcon = (type: string) => {
    const comp = componentList.find((c) => c.type === type);
    return comp?.icon || <BoxIcon size={20} />;
  };

  // 左侧组件库面板
  const palettePanel = (
    <Card
      sx={{ height: '100%', display: 'flex', flexDirection: 'column' }}
      variant='outlined'
    >
      <CardHeader
        title={i18n.t('bi.bi_visualization_page.list')}
        avatar={<Settings size={20} />}
        action={
          <Box sx={{ display: 'flex', gap: 0.5, pr: 1 }}>
            <Tooltip title={i18n.t('bi.bi_visualization_page.preview_tooltip')}>
              <IconButton
                size='small'
                onClick={() => setViewMode('grid')}
                color={viewMode === 'grid' ? 'primary' : 'default'}
                aria-label={i18n.t('bi.bi_visualization_page.k16')}
              >
                <Grid3X3 size={16} />
              </IconButton>
            </Tooltip>
            <Tooltip title={i18n.t('bi.bi_visualization_page.list_1')}>
              <IconButton
                size='small'
                onClick={() => setViewMode('list')}
                color={viewMode === 'list' ? 'primary' : 'default'}
                aria-label={i18n.t('bi.bi_visualization_page.k17')}
              >
                <List size={16} />
              </IconButton>
            </Tooltip>
          </Box>
        }
      />
      <CardContent sx={{ flex: 1, overflow: 'auto' }}>
        <TextField
          placeholder={i18n.t('bi.bi_visualization_page.search')}
          value={searchTerm}
          onChange={(e) => setSearchTerm(e.target.value)}
          size='small'
          fullWidth
          sx={{ mb: 2 }}
          slotProps={{
            input: {
              startAdornment: (
                <Search
                  size={16}
                  color='text.secondary'
                  sx={{ mr: 1 }}
                />
              ),
            },
          }}
        />
        <FormControl
          size='small'
          fullWidth
          sx={{ mb: 2 }}
        >
          <InputLabel>{i18n.t('bi.bi_visualization_page.k18')}</InputLabel>
          <Select
            value={filterType}
            label={i18n.t('bi.bi_visualization_page.type')}
            onChange={(e) => setFilterType(e.target.value)}
          >
            <MenuItem value='all'>{i18n.t('bi.bi_visualization_page.k19')}</MenuItem>
            <MenuItem value='bar'>{i18n.t('bi.bi_visualization_page.k20')}</MenuItem>
            <MenuItem value='line'>{i18n.t('bi.bi_visualization_page.k21')}</MenuItem>
            <MenuItem value='pie'>{i18n.t('bi.bi_visualization_page.k22')}</MenuItem>
            <MenuItem value='gauge'>{i18n.t('bi.bi_visualization_page.k23')}</MenuItem>
            <MenuItem value='table'>{i18n.t('bi.bi_visualization_page.k24')}</MenuItem>
            <MenuItem value='text'>{i18n.t('bi.bi_visualization_page.k25')}</MenuItem>
            <MenuItem value='metric'>{i18n.t('bi.bi_visualization_page.k26')}</MenuItem>
          </Select>
        </FormControl>
        <Divider sx={{ my: 2 }} />
        <Typography
          variant='caption'
          color='text.secondary'
          sx={{ mb: 1, display: 'block' }}
        >
          {i18n.t('pages.bi_visualization_page.k0')}
        </Typography>
        <Box
          sx={{
            display: viewMode === 'grid' ? 'grid' : 'flex',
            flexDirection: 'column',
            gap: 1,
            gridTemplateColumns: viewMode === 'grid' ? 'repeat(2, 1fr)' : undefined,
          }}
        >
          {filteredComponents.map((comp) => (
            <Box
              key={comp.id}
              draggable
              onDragStart={(e) => handleDragStart(e, comp)}
              onDragEnd={handleDragEnd}
              sx={{
                p: 1.5,
                border: '1px solid',
                borderColor: 'divider',
                borderRadius: 'var(--radius-sm, 4px)',
                cursor: 'grab',
                transition: 'all var(--duration-normal)',
                '&:hover': {
                  borderColor: 'primary.main',
                  bgcolor: 'primary.50',
                },
                '&:active': {
                  cursor: 'grabbing',
                },
              }}
            >
              {viewMode === 'list' ? (
                <Box sx={{ display: 'flex', alignItems: 'center', gap: 1.5 }}>
                  <Box sx={{ color: 'primary.main' }}>{comp.icon}</Box>
                  <Box>
                    <Typography
                      variant='body2'
                      sx={{ fontWeight: 500 }}
                    >
                      {comp.name}
                    </Typography>
                    <Typography
                      variant='caption'
                      color='text.secondary'
                    >
                      {comp.description}
                    </Typography>
                  </Box>
                </Box>
              ) : (
                <Box sx={{ textAlign: 'center' }}>
                  <Box sx={{ color: 'primary.main', mb: 0.5 }}>{comp.icon}</Box>
                  <Typography variant='caption'>{comp.name}</Typography>
                </Box>
              )}
            </Box>
          ))}
        </Box>
      </CardContent>
    </Card>
  );

  // 右侧属性面板
  const propsPanel = (
    <Card
      sx={{ height: '100%', display: 'flex', flexDirection: 'column' }}
      variant='outlined'
    >
      <CardHeader title={i18n.t('bi.bi_visualization_page.component_props_panel')} />
      <CardContent sx={{ flex: 1, overflow: 'auto' }}>
        {selectedComponent ? (
          <Box sx={{ display: 'flex', flexDirection: 'column', gap: 2 }}>
            {(() => {
              const comp = canvasComponents.find((c) => c.id === selectedComponent);
              if (!comp) return null;
              return (
                <>
                  <Box>
                    <Typography
                      variant='caption'
                      color='text.secondary'
                    >
                      {i18n.t('pages.bi_visualization_page.k4')}
                    </Typography>
                    <Typography
                      variant='body2'
                      sx={{ fontWeight: 500 }}
                    >
                      {componentList.find((c) => c.type === comp.type)?.name || comp.type}
                    </Typography>
                  </Box>
                  <TextField
                    label={i18n.t('bi.bi_visualization_page.title')}
                    size='small'
                    fullWidth
                    value={comp.config.title || ''}
                    onChange={(e) => {
                      setCanvasComponents(
                        canvasComponents.map((c) =>
                          c.id === selectedComponent
                            ? {
                                ...c,
                                config: {
                                  ...c.config,
                                  title: e.target.value,
                                },
                              }
                            : c
                        )
                      );
                    }}
                  />
                  {comp.type === 'gauge' && (
                    <>
                      <Divider />
                      <Box sx={{ display: 'flex', flexDirection: 'column', gap: 1 }}>
                        <Typography
                          variant='caption'
                          color='text.secondary'
                        >
                          {i18n.t('bi.bi_visualization_page.gauge_section')}
                        </Typography>
                        <TextField
                          size='small'
                          type='number'
                          label={i18n.t('bi.bi_visualization_page.gauge_value_label')}
                          value={comp.config.gauge_value ?? ''}
                          onChange={(e) => {
                            const v = e.target.value;
                            setCanvasComponents(
                              canvasComponents.map((c) =>
                                c.id === selectedComponent
                                  ? {
                                      ...c,
                                      config: {
                                        ...c.config,
                                        gauge_value: v === '' ? '' : Number(v),
                                      },
                                    }
                                  : c
                              )
                            );
                          }}
                        />
                        <Box sx={{ display: 'grid', gridTemplateColumns: '1fr 1fr', gap: 1 }}>
                          <TextField
                            size='small'
                            type='number'
                            label={i18n.t('bi.bi_visualization_page.gauge_min_label')}
                            value={comp.config.gauge_min ?? ''}
                            onChange={(e) => {
                              const v = e.target.value;
                              setCanvasComponents(
                                canvasComponents.map((c) =>
                                  c.id === selectedComponent
                                    ? {
                                        ...c,
                                        config: {
                                          ...c.config,
                                          gauge_min: v === '' ? '' : Number(v),
                                        },
                                      }
                                    : c
                                )
                              );
                            }}
                          />
                          <TextField
                            size='small'
                            type='number'
                            label={i18n.t('bi.bi_visualization_page.gauge_max_label')}
                            value={comp.config.gauge_max ?? ''}
                            onChange={(e) => {
                              const v = e.target.value;
                              setCanvasComponents(
                                canvasComponents.map((c) =>
                                  c.id === selectedComponent
                                    ? {
                                        ...c,
                                        config: {
                                          ...c.config,
                                          gauge_max: v === '' ? '' : Number(v),
                                        },
                                      }
                                    : c
                                )
                              );
                            }}
                          />
                        </Box>
                        <Button
                          size='small'
                          variant='outlined'
                          onClick={() => gaugeMutation.mutate(comp.id)}
                          disabled={gaugeMutation.isPending}
                        >
                          {i18n.t('bi.bi_visualization_page.gauge_generate')}
                        </Button>
                        {comp.config.gauge_result ? (
                          <Box
                            component='pre'
                            sx={{
                              m: 0,
                              p: 1,
                              maxHeight: 140,
                              overflow: 'auto',
                              bgcolor: 'action.hover',
                              borderRadius: 'var(--radius-sm, 4px)',
                              fontSize: 'var(--type-xs)',
                            }}
                          >
                            {JSON.stringify(comp.config.gauge_result, null, 2)}
                          </Box>
                        ) : null}
                        {gaugeError && <Alert severity='error'>{gaugeError}</Alert>}
                      </Box>
                    </>
                  )}
                  <Divider />
                  <Box>
                    <Typography
                      variant='caption'
                      color='text.secondary'
                      sx={{ mb: 1, display: 'block' }}
                    >
                      {i18n.t('pages.bi_visualization_page.k5')}
                    </Typography>
                    <Box
                      sx={{
                        display: 'grid',
                        gridTemplateColumns: '1fr 1fr',
                        gap: 1,
                      }}
                    >
                      <TextField
                        label='X'
                        size='small'
                        type='number'
                        value={comp.x}
                        onChange={(e) => {
                          setCanvasComponents(
                            canvasComponents.map((c) =>
                              c.id === selectedComponent ? { ...c, x: Number(e.target.value) } : c
                            )
                          );
                        }}
                      />
                      <TextField
                        label='Y'
                        size='small'
                        type='number'
                        value={comp.y}
                        onChange={(e) => {
                          setCanvasComponents(
                            canvasComponents.map((c) =>
                              c.id === selectedComponent ? { ...c, y: Number(e.target.value) } : c
                            )
                          );
                        }}
                      />
                      <TextField
                        label={i18n.t('bi.bi_visualization_page.width_label')}
                        size='small'
                        type='number'
                        value={comp.width}
                        onChange={(e) => {
                          setCanvasComponents(
                            canvasComponents.map((c) =>
                              c.id === selectedComponent
                                ? { ...c, width: Number(e.target.value) }
                                : c
                            )
                          );
                        }}
                      />
                      <TextField
                        label={i18n.t('bi.bi_visualization_page.height_label')}
                        size='small'
                        type='number'
                        value={comp.height}
                        onChange={(e) => {
                          setCanvasComponents(
                            canvasComponents.map((c) =>
                              c.id === selectedComponent
                                ? { ...c, height: Number(e.target.value) }
                                : c
                            )
                          );
                        }}
                      />
                    </Box>
                  </Box>
                  <Divider />
                  {widgetDetailQuery.data ? (
                    <Typography
                      variant='caption'
                      color='text.secondary'
                    >
                      {i18n.t('bi.bi_visualization_page.k32')}{' '}
                      {String(
                        (widgetDetailQuery.data as unknown as Record<string, unknown>).updated_at ||
                          ''
                      )}
                    </Typography>
                  ) : null}
                  <Box sx={{ display: 'flex', gap: 1 }}>
                    <Button
                      size='small'
                      variant='contained'
                      startIcon={<Save size={14} />}
                      onClick={handleSaveComponent}
                      disabled={updateMutation.isPending}
                    >
                      {i18n.t('bi.bi_visualization_page.k33')}
                    </Button>
                    <Button
                      size='small'
                      variant='outlined'
                      onClick={() => {
                        void handlePreviewData();
                      }}
                    >
                      {i18n.t('bi.bi_visualization_page.k34')}
                    </Button>
                  </Box>
                  <Divider />
                  <Box sx={{ display: 'flex', flexDirection: 'column', gap: 1 }}>
                    <Typography
                      variant='body2'
                      sx={{ fontWeight: 600 }}
                    >
                      {i18n.t('bi.bi_visualization_page.annotations_title')}
                    </Typography>
                    <Typography
                      variant='caption'
                      color='text.secondary'
                    >
                      {i18n.t('bi.bi_visualization_page.annotation_position_hint')}
                    </Typography>
                    <FormControl
                      size='small'
                      fullWidth
                    >
                      <InputLabel id='bi-annotation-type-label'>
                        {i18n.t('bi.bi_visualization_page.annotation_type')}
                      </InputLabel>
                      <Select
                        labelId='bi-annotation-type-label'
                        label={i18n.t('bi.bi_visualization_page.annotation_type')}
                        value={annotationType}
                        onChange={(e) => setAnnotationType(e.target.value as ChartAnnotationType)}
                      >
                        <MenuItem value='text'>
                          {i18n.t('bi.bi_visualization_page.annotation_type_text')}
                        </MenuItem>
                        <MenuItem value='marker'>
                          {i18n.t('bi.bi_visualization_page.annotation_type_marker')}
                        </MenuItem>
                        <MenuItem value='region'>
                          {i18n.t('bi.bi_visualization_page.annotation_type_region')}
                        </MenuItem>
                      </Select>
                    </FormControl>
                    <TextField
                      size='small'
                      fullWidth
                      multiline
                      minRows={2}
                      label={i18n.t('bi.bi_visualization_page.annotation_content')}
                      value={annotationContent}
                      onChange={(e) => setAnnotationContent(e.target.value)}
                      slotProps={{ htmlInput: { maxLength: 2000 } }}
                    />
                    <Button
                      size='small'
                      variant='outlined'
                      onClick={() => createAnnotationMutation.mutate()}
                      disabled={
                        createAnnotationMutation.isPending || !annotationContent.trim().length
                      }
                    >
                      {i18n.t('bi.bi_visualization_page.annotation_add')}
                    </Button>
                    {annotationsQuery.data && annotationsQuery.data.length > 0 ? (
                      annotationsQuery.data.map((annotation) => (
                        <Box
                          key={annotation.id}
                          sx={{
                            display: 'flex',
                            alignItems: 'flex-start',
                            gap: 1,
                            border: 1,
                            borderColor: 'divider',
                            borderRadius: 'var(--radius-sm, 4px)',
                            p: 1,
                          }}
                        >
                          <Chip
                            size='small'
                            label={annotationTypeLabel(annotation.annotation_type)}
                            sx={{ flexShrink: 0 }}
                          />
                          <Box sx={{ flex: 1, minWidth: 0 }}>
                            <Typography
                              variant='body2'
                              sx={{ wordBreak: 'break-word' }}
                            >
                              {annotation.content}
                            </Typography>
                            <Typography
                              variant='caption'
                              color='text.secondary'
                            >
                              {new Date(annotation.created_at).toLocaleString()}
                            </Typography>
                          </Box>
                          <Tooltip
                            title={i18n.t('bi.bi_visualization_page.annotation_delete_tooltip')}
                          >
                            <IconButton
                              size='small'
                              aria-label={i18n.t(
                                'bi.bi_visualization_page.annotation_delete_tooltip'
                              )}
                              onClick={() => deleteAnnotationMutation.mutate(annotation.id)}
                              disabled={deleteAnnotationMutation.isPending}
                            >
                              <Trash2 size={14} />
                            </IconButton>
                          </Tooltip>
                        </Box>
                      ))
                    ) : (
                      <Typography
                        variant='caption'
                        color='text.secondary'
                      >
                        {i18n.t('bi.bi_visualization_page.annotation_empty')}
                      </Typography>
                    )}
                  </Box>
                  <Divider />
                  <Box sx={{ display: 'flex', flexDirection: 'column', gap: 1 }}>
                    <Typography
                      variant='body2'
                      sx={{ fontWeight: 600 }}
                    >
                      {i18n.t('bi.bi_visualization_page.drilldown_settings')}
                    </Typography>
                    <Box sx={{ display: 'flex', alignItems: 'center', gap: 1 }}>
                      <Switch
                        size='small'
                        checked={drilldownEnabled}
                        onChange={(e) => setDrilldownEnabled(e.target.checked)}
                        slotProps={{
                          input: {
                            'aria-label': i18n.t('bi.bi_visualization_page.drilldown_enabled'),
                          },
                        }}
                      />
                      <Typography variant='body2'>
                        {i18n.t('bi.bi_visualization_page.drilldown_enabled')}
                      </Typography>
                    </Box>
                    <FormControl
                      size='small'
                      fullWidth
                      disabled={!drilldownEnabled}
                    >
                      <InputLabel id='bi-drilldown-path-label'>
                        {i18n.t('bi.bi_visualization_page.drilldown_path')}
                      </InputLabel>
                      <Select
                        labelId='bi-drilldown-path-label'
                        label={i18n.t('bi.bi_visualization_page.drilldown_path')}
                        value={drilldownPathId}
                        onChange={(e) => setDrilldownPathId(e.target.value as string)}
                      >
                        <MenuItem value=''>
                          {i18n.t('bi.bi_visualization_page.drilldown_no_path')}
                        </MenuItem>
                        {(drilldownPathsQuery.data ?? []).map((path) => (
                          <MenuItem
                            key={path.id}
                            value={path.id}
                          >
                            {path.name}
                          </MenuItem>
                        ))}
                      </Select>
                    </FormControl>
                    <Typography
                      variant='caption'
                      color='text.secondary'
                    >
                      {i18n.t('bi.bi_visualization_page.drilldown_hint')}
                    </Typography>
                    <Button
                      size='small'
                      variant='outlined'
                      onClick={() => saveDrilldownMutation.mutate()}
                      disabled={saveDrilldownMutation.isPending}
                    >
                      {i18n.t('bi.bi_visualization_page.drilldown_save')}
                    </Button>
                  </Box>
                  <Divider />
                  <Box sx={{ display: 'flex', flexDirection: 'column', gap: 1 }}>
                    <Typography
                      variant='body2'
                      sx={{ fontWeight: 600 }}
                    >
                      {i18n.t('bi.bi_visualization_page.realtime_title')}
                    </Typography>
                    <Typography
                      variant='caption'
                      color='text.secondary'
                    >
                      {i18n.t('bi.bi_visualization_page.realtime_hint')}
                    </Typography>
                    <Box sx={{ display: 'flex', alignItems: 'center', gap: 1 }}>
                      <Button
                        size='small'
                        variant='outlined'
                        onClick={() => {
                          void handleLoadRealtimeData();
                        }}
                        disabled={realtimeLoading}
                      >
                        {realtimeLoading
                          ? i18n.t('bi.bi_visualization_page.realtime_loading')
                          : realtimeData
                            ? i18n.t('bi.bi_visualization_page.realtime_refresh')
                            : i18n.t('bi.bi_visualization_page.realtime_load')}
                      </Button>
                      {realtimeData?.cached ? (
                        <Chip
                          size='small'
                          label={i18n.t('bi.bi_visualization_page.realtime_cached')}
                        />
                      ) : null}
                      {realtimeData?.cached_at ? (
                        <Typography
                          variant='caption'
                          color='text.secondary'
                        >
                          {realtimeData.cached_at}
                        </Typography>
                      ) : null}
                    </Box>
                    {realtimeData ? (
                      <Box
                        component='pre'
                        sx={{
                          m: 0,
                          p: 1,
                          maxHeight: 160,
                          overflow: 'auto',
                          bgcolor: 'action.hover',
                          borderRadius: 'var(--radius-sm, 4px)',
                          fontSize: designTokens.typography.fontSize.xs,
                        }}
                      >
                        {JSON.stringify(realtimeData.payload, null, 2)}
                      </Box>
                    ) : null}
                  </Box>
                  {previewData ? (
                    <Box
                      component='pre'
                      sx={{
                        m: 0,
                        p: 1,
                        maxHeight: 160,
                        overflow: 'auto',
                        bgcolor: 'action.hover',
                        borderRadius: 'var(--radius-sm, 4px)',
                        fontSize: designTokens.typography.fontSize.xs,
                      }}
                    >
                      {JSON.stringify(previewData, null, 2)}
                    </Box>
                  ) : null}
                </>
              );
            })()}
          </Box>
        ) : (
          <Box
            sx={{
              display: 'flex',
              flexDirection: 'column',
              alignItems: 'center',
              justifyContent: 'center',
              height: '100%',
              color: 'text.secondary',
            }}
          >
            <Settings
              size={32}
              sx={{ mb: 1, opacity: 0.5 }}
            />
            <Typography variant='body2'>{i18n.t('bi.bi_visualization_page.k29')}</Typography>
          </Box>
        )}
      </CardContent>
    </Card>
  );

  return (
    <DesignerTemplate
      mode='fullscreen'
      title={i18n.t('bi.bi_visualization_page.edit')}
      subtitle={i18n.t('bi.bi_visualization_page.create')}
      loading={loading}
      error={error}
      leftPanelWidth={280}
      rightPanelWidth={300}
      leftPanel={palettePanel}
      rightPanel={propsPanel}
      toolbar={
        <Box
          sx={{
            display: 'flex',
            alignItems: 'center',
            gap: 3,
            pb: 1,
          }}
        >
          <Typography variant='body2'>
            {i18n.t('bi.bi_visualization_page.total_components')}:{' '}
            <Box
              component='span'
              sx={{ fontWeight: 600 }}
            >
              {canvasComponents.length}
            </Box>
          </Typography>
          <Typography variant='body2'>
            {i18n.t('bi.bi_visualization_page.type')}:{' '}
            <Box
              component='span'
              sx={{ fontWeight: 600 }}
            >
              {new Set(canvasComponents.map((c) => c.type)).size}
            </Box>
          </Typography>
          <Box sx={{ flex: 1 }} />
          <FormControl
            size='small'
            sx={{ minWidth: 180 }}
          >
            <InputLabel>{i18n.t('bi.bi_visualization_page.k30')}</InputLabel>
            <Select
              value={dashboardId}
              label={i18n.t('bi.bi_visualization_page.k30')}
              onChange={(e) => {
                setDashboardId(e.target.value);
                setSelectedComponent(null);
                setPreviewData(null);
              }}
            >
              <MenuItem value=''>{i18n.t('bi.bi_visualization_page.k31')}</MenuItem>
              {(dashboardsQuery.data || []).map((d) => (
                <MenuItem
                  key={d.id}
                  value={d.id}
                >
                  {d.name || d.id}
                </MenuItem>
              ))}
            </Select>
          </FormControl>
          <Tooltip title={i18n.t('bi.bi_visualization_page.list_1')}>
            <IconButton
              size='small'
              onClick={handleRefresh}
              aria-label={i18n.t('bi.bi_visualization_page.edit')}
            >
              <RefreshCw size={16} />
            </IconButton>
          </Tooltip>
        </Box>
      }
    >
      <Card
        sx={{ flex: 1, height: '100%', display: 'flex', flexDirection: 'column', minHeight: 0 }}
        variant='outlined'
      >
        <CardHeader
          title={i18n.t('bi.bi_visualization_page.edit_component_title')}
          subheader={i18n.t('bi.bi_visualization_page.edit_2')}
          action={
            <Box sx={{ display: 'flex', gap: 1, pr: 2 }}>
              <Button
                variant='outlined'
                size='small'
                startIcon={<Play size={16} />}
              >
                {i18n.t('pages.bi_visualization_page.k1')}
              </Button>
              <Button
                variant='contained'
                size='small'
                startIcon={<Save size={16} />}
              >
                {i18n.t('pages.bi_visualization_page.k2')}
              </Button>
            </Box>
          }
        />
        <CardContent
          sx={{
            flex: 1,
            bgcolor: 'background.paper',
            borderRadius: 'var(--radius-sm, 4px)',
            m: 1,
            overflow: 'auto',
            position: 'relative',
            minHeight: 400,
          }}
          onDragOver={(e) => e.preventDefault()}
          onDrop={handleDrop}
        >
          {canvasComponents.length === 0 ? (
            <Box
              sx={{
                position: 'absolute',
                inset: 0,
                display: 'flex',
                flexDirection: 'column',
                alignItems: 'center',
                justifyContent: 'center',
                color: 'text.secondary',
              }}
            >
              <MousePointer
                size={48}
                sx={{ mb: 2, opacity: 0.5 }}
              />
              <Typography variant='body1'>{i18n.t('bi.bi_visualization_page.k27')}</Typography>
              <Typography
                variant='body2'
                color='text.secondary'
              >
                {i18n.t('pages.bi_visualization_page.k3')}
              </Typography>
            </Box>
          ) : (
            <Box sx={{ position: 'relative', minHeight: '100%' }}>
              {canvasComponents.map((comp) => (
                <Box
                  key={comp.id}
                  onClick={() => setSelectedComponent(comp.id)}
                  sx={{
                    position: 'absolute',
                    left: comp.x,
                    top: comp.y,
                    width: comp.width,
                    height: comp.height,
                    border: '2px solid',
                    borderColor: selectedComponent === comp.id ? 'primary.main' : 'transparent',
                    borderRadius: 'var(--radius-sm, 4px)',
                    bgcolor: 'var(--surface-2)',
                    cursor: 'move',
                    transition: 'border-color var(--duration-normal)',
                    '&:hover': {
                      borderColor: selectedComponent === comp.id ? 'primary.main' : 'grey.300',
                    },
                  }}
                >
                  <Box
                    sx={{
                      display: 'flex',
                      alignItems: 'center',
                      justifyContent: 'space-between',
                      p: 1,
                      borderBottom: '1px solid',
                      borderColor: 'divider',
                      bgcolor: 'background.paper',
                      borderRadius: '2px 2px 0 0',
                    }}
                  >
                    <Box sx={{ display: 'flex', alignItems: 'center', gap: 0.5 }}>
                      {getComponentIcon(comp.type)}
                      <Typography variant='caption'>
                        {(comp.config.title as string) || comp.type}
                      </Typography>
                    </Box>
                    <IconButton
                      size='small'
                      onClick={(e) => {
                        e.stopPropagation();
                        handleDeleteComponent(comp.id);
                      }}
                      aria-label={i18n.t('bi.bi_visualization_page.k28')}
                    >
                      <Trash2 size={14} />
                    </IconButton>
                  </Box>
                  <Box
                    sx={{
                      p: 2,
                      height: 'calc(100% - 40px)',
                      display: 'flex',
                      alignItems: 'center',
                      justifyContent: 'center',
                    }}
                  >
                    <Typography
                      variant='caption'
                      color='text.secondary'
                    >
                      {comp.type === 'bar' && i18n.t('bi.bi_visualization_page.chart_type_bar')}
                      {comp.type === 'line' && i18n.t('bi.bi_visualization_page.chart_type_line')}
                      {comp.type === 'pie' && i18n.t('bi.bi_visualization_page.chart_type_pie')}
                      {comp.type === 'gauge' &&
                        (comp.config.gauge_result ? (
                          <Box sx={{ textAlign: 'center' }}>
                            <Typography
                              variant='h5'
                              sx={{ fontWeight: 600 }}
                            >
                              {String(
                                (comp.config.gauge_result as GaugeChartResult).datasets?.[0]
                                  ?.data?.[0]?.y?.[0] ?? '—'
                              )}
                            </Typography>
                            <Typography
                              variant='caption'
                              color='text.secondary'
                            >
                              {`${
                                (comp.config.gauge_result as GaugeChartResult).summary?.min_value ??
                                ''
                              } ~ ${
                                (comp.config.gauge_result as GaugeChartResult).summary?.max_value ??
                                ''
                              }`}
                            </Typography>
                          </Box>
                        ) : (
                          i18n.t('bi.bi_visualization_page.chart_type_dashboard')
                        ))}
                      {comp.type === 'table' && i18n.t('bi.bi_visualization_page.chart_type_table')}
                      {comp.type === 'text' && i18n.t('bi.bi_visualization_page.content')}
                      {comp.type === 'image' && i18n.t('bi.bi_visualization_page.chart_type_image')}
                      {comp.type === 'metric' &&
                        `${i18n.t('pages.bi_visualization_page.k0')}${comp.config.value || 0}`}
                    </Typography>
                  </Box>
                </Box>
              ))}
            </Box>
          )}
        </CardContent>
      </Card>
    </DesignerTemplate>
  );
};
export default BIVisualizationPage;
