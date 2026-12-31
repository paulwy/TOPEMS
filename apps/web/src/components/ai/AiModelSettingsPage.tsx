import { designTokens } from '@topems/tokens';
import React, { useEffect, useMemo, useState } from 'react';
import styles from './AiModelSettingsPage.module.css';
import { useQuery, useQueryClient } from '@tanstack/react-query';
import {
  Box,
  Typography,
  Button,
  Paper,
  Card,
  CardContent,
  Avatar,
  Divider,
  Chip,
  Switch,
  Slider,
  TextField,
  List,
  ListItem,
  ListItemIcon,
  ListItemText,
  Table,
  TableBody,
  TableCell,
  TableContainer,
  TableHead,
  TableRow,
  useTheme,
} from '@mui/material';
import {
  Settings,
  BarChart3,
  Cpu,
  CheckCircle2,
  AlertCircle,
  Clock,
  Zap,
  DollarSign,
  Database,
  RefreshCw,
  Save,
  TrendingUp,
  Activity,
  Layers,
  Server,
} from 'lucide-react';
import { useTranslation } from 'react-i18next';
import { Grid } from '@/components/common';
import { useNotificationStore } from '@/store';
import { LazyChart } from '@/components/charts';
import i18n from '@/i18n';
import { aiApi } from '@/api/ai';
import { SettingsPageTemplate } from '@/components/templates';
import type { SettingTab, SettingSection } from '@/components/templates/SettingsPageTemplate';

interface AIModel {
  id: string;
  name: string;
  provider: string;
  type: 'chat' | 'embedding' | 'image' | 'audio';
  description: string;
  status: 'active' | 'inactive' | 'maintenance';
  max_tokens: number;
  capabilities: string[];
  pricing: {
    input_per_1k: number;
    output_per_1k: number;
  };
}

/** 后端 `GET /ai/models` 的元素（id 为 uuid 字符串，pricing/capabilities 为 JSON）。 */
interface ApiModelItem {
  id: string;
  name: string;
  provider: string;
  type: string;
  status: string;
  description?: string | null;
  max_tokens?: number | null;
  pricing?: { input_per_1k?: number; output_per_1k?: number } | null;
  capabilities?: string[] | null;
}

const MODEL_TYPES: AIModel['type'][] = ['chat', 'embedding', 'image', 'audio'];
const MODEL_STATUSES: AIModel['status'][] = ['active', 'inactive', 'maintenance'];

const asModelType = (v: string): AIModel['type'] =>
  (MODEL_TYPES as string[]).includes(v) ? (v as AIModel['type']) : 'chat';

const asModelStatus = (v: string): AIModel['status'] =>
  (MODEL_STATUSES as string[]).includes(v) ? (v as AIModel['status']) : 'inactive';

/** 后端字段 → 页面模型；不做任何「补一个默认模型」的兜底，缺字段就显示「-」。 */
const mapModel = (item: ApiModelItem): AIModel => ({
  id: item.id,
  name: item.name,
  provider: item.provider,
  type: asModelType(item.type),
  status: asModelStatus(item.status),
  description: item.description ?? '',
  max_tokens: item.max_tokens ?? 0,
  capabilities: item.capabilities ?? [],
  pricing: {
    input_per_1k: item.pricing?.input_per_1k ?? 0,
    output_per_1k: item.pricing?.output_per_1k ?? 0,
  },
});

interface UsageRow {
  date: string;
  tokens: number;
  cost: number;
  requests: number;
}

interface ModelUsageRow {
  name: string;
  value: number;
}

/** 用量明细按模型拆行，页面对外是「按日期」与「按模型占比」两种视图。 */
const buildUsageViews = (
  breakdown: Array<{
    date: string;
    model_id: string;
    tokens: number;
    requests: number;
    cost: number;
  }>,
  modelNames: Map<string, string>
): { daily: UsageRow[]; byModel: ModelUsageRow[] } => {
  const dailyMap = new Map<string, UsageRow>();
  const modelMap = new Map<string, number>();
  for (const row of breakdown) {
    const day = dailyMap.get(row.date) ?? { date: row.date, tokens: 0, cost: 0, requests: 0 };
    day.tokens += row.tokens;
    day.cost += row.cost;
    day.requests += row.requests;
    dailyMap.set(row.date, day);
    const label = modelNames.get(row.model_id) ?? row.model_id;
    modelMap.set(label, (modelMap.get(label) ?? 0) + row.tokens);
  }
  return {
    daily: Array.from(dailyMap.values()).sort((a, b) => a.date.localeCompare(b.date)),
    byModel: Array.from(modelMap.entries())
      .map(([name, value]) => ({ name, value }))
      .sort((a, b) => b.value - a.value),
  };
};

const isoDaysAgo = (days: number): string => {
  const d = new Date();
  d.setDate(d.getDate() - days);
  return d.toISOString().slice(0, 10);
};

const getStatusConfig = (status: AIModel['status']) => {
  const configs = {
    active: {
      label: i18n.t('ai.model_settings.status.active'),
      color: 'success' as const,
      icon: <CheckCircle2 size={14} />,
    },
    inactive: {
      label: i18n.t('ai.model_settings.status.inactive'),
      color: 'default' as const,
      icon: <Clock size={14} />,
    },
    maintenance: {
      label: i18n.t('ai.model_settings.status.maintenance'),
      color: 'warning' as const,
      icon: <AlertCircle size={14} />,
    },
  };
  return configs[status];
};

export const AiModelSettingsPage: React.FC = () => {
  const theme = useTheme();
  const queryClient = useQueryClient();
  const addNotification = useNotificationStore((state) => state.addNotification);
  const { t } = useTranslation();

  // 模型清单：真实来源 ai.ai_models（租户模型 + 平台只读模型）
  const modelsQuery = useQuery({
    queryKey: ['ai', 'modelSettings', 'models'],
    queryFn: async () => {
      const res = await aiApi.listModels();
      return (res.data ?? []).map(mapModel);
    },
  });
  const models = modelsQuery.data ?? [];
  const modelsError = modelsQuery.isError;

  // 平台默认模型：只用于给卡片标「默认」，不再在本地编一个
  const settingsQuery = useQuery({
    queryKey: ['ai', 'modelSettings', 'settings'],
    queryFn: async () => {
      const res = await aiApi.getSettings();
      return res.data ?? null;
    },
  });

  const [selectedModelId, setSelectedModelId] = useState<string | null>(null);
  const selectedModel = useMemo(
    () => models.find((m) => m.id === selectedModelId) ?? models[0] ?? null,
    [models, selectedModelId]
  );

  // 选中模型的推理参数：从 /models/{id}/config 读，读不到才用本地占位值
  const configQuery = useQuery({
    queryKey: ['ai', 'modelSettings', 'config', selectedModel?.id],
    enabled: Boolean(selectedModel?.id),
    queryFn: async () => {
      const res = await aiApi.getModelConfig(selectedModel?.id as string);
      return res.data;
    },
  });

  const [temperature, setTemperature] = useState(0.7);
  const [maxTokens, setMaxTokens] = useState(2048);
  const [topP, setTopP] = useState(1);
  const [systemPrompt, setSystemPrompt] = useState('');
  const [saving, setSaving] = useState(false);

  const config = configQuery.data;
  useEffect(() => {
    if (!config) return;
    setTemperature(config.temperature ?? 0.7);
    setMaxTokens(config.max_tokens ?? 2048);
    setTopP(config.top_p ?? 1);
    setSystemPrompt(config.system_prompt ?? '');
  }, [config]);

  const handleSaveConfig = async () => {
    if (!selectedModel) return;
    setSaving(true);
    try {
      const res = await aiApi.updateModelConfig(selectedModel.id, {
        temperature,
        max_tokens: maxTokens,
        top_p: topP,
        system_prompt: systemPrompt,
      });
      if (!res.success) throw new Error(res.message || 'save failed');
      await queryClient.invalidateQueries({
        queryKey: ['ai', 'modelSettings', 'config', selectedModel.id],
      });
      addNotification({
        title: t('ai.model_settings.message.save_success_title'),
        message: t('ai.model_settings.message.save_success_body'),
        type: 'success',
      });
    } catch (err) {
      addNotification({
        title: t('ai.model_settings.message.save_failed_title'),
        message: (err as Error)?.message || t('ai.model_settings.message.save_failed_body'),
        type: 'error',
      });
    } finally {
      setSaving(false);
    }
  };

  const handleResetConfig = () => {
    if (!config) return;
    setTemperature(config.temperature ?? 0.7);
    setMaxTokens(config.max_tokens ?? 2048);
    setTopP(config.top_p ?? 1);
    setSystemPrompt(config.system_prompt ?? '');
  };

  const [updatingSettings, setUpdatingSettings] = useState(false);
  const handleUpdateSettings = async (patch: {
    enable_streaming?: boolean;
    enable_function_calling?: boolean;
  }) => {
    setUpdatingSettings(true);
    try {
      await aiApi.updateSettings(patch);
      await queryClient.invalidateQueries({ queryKey: ['ai', 'modelSettings', 'settings'] });
    } catch (err) {
      addNotification({
        title: t('ai.model_settings.message.save_failed_title'),
        message: (err as Error)?.message || t('ai.model_settings.message.save_failed_body'),
        type: 'error',
      });
    } finally {
      setUpdatingSettings(false);
    }
  };

  // 用量：ai.model_usage_stats 真实聚合
  const usageQuery = useQuery({
    queryKey: ['ai', 'modelSettings', 'usage'],
    queryFn: async () => {
      const res = await aiApi.getUsageStats({
        start_date: isoDaysAgo(30),
        end_date: isoDaysAgo(0),
        group_by: 'day',
      });
      return res.data;
    },
  });
  const usage = usageQuery.data;
  const { daily: usageData, byModel: modelUsageData } = useMemo(() => {
    const modelNames = new Map(models.map((m) => [m.id, m.name]));
    return buildUsageViews(usage?.breakdown ?? [], modelNames);
  }, [usage, models]);

  // LazyChart 的数据类型要求 { [k: string]: unknown } 索引签名，这里显式宽化一次
  const usageChartData = useMemo<Array<{ [k: string]: unknown }>>(
    () => usageData.map((row) => ({ ...row })),
    [usageData]
  );

  const totalUsage = {
    tokens: usage?.total_tokens ?? 0,
    cost: usage?.total_cost ?? 0,
    requests: usage?.total_requests ?? 0,
  };

  const tabs: SettingTab[] = [
    {
      id: 'models',
      label: t('ai.model_settings.tab.models'),
      icon: <Cpu size={18} />,
      sections: [
        {
          id: 'models-section',
          title: t('ai.model_settings.tab.models'),
          content: (
            <Box>
              {models.length === 0 && (
                <Paper
                  variant='outlined'
                  sx={{ p: 4, borderRadius: 'var(--radius-3xl)', textAlign: 'center' }}
                >
                  <Typography
                    variant='subtitle1'
                    sx={{ fontWeight: 600, mb: 1 }}
                  >
                    {modelsError
                      ? t('ai.model_settings.empty.load_failed_title')
                      : t('ai.model_settings.empty.title')}
                  </Typography>
                  <Typography
                    variant='body2'
                    color='text.secondary'
                  >
                    {modelsError
                      ? t('ai.model_settings.empty.load_failed_desc')
                      : t('ai.model_settings.empty.desc')}
                  </Typography>
                </Paper>
              )}
              <Grid
                container
                spacing={2}
              >
                {models.map((model) => (
                  <Grid
                    item
                    xs={12}
                    md={6}
                    lg={4}
                    key={model.id}
                  >
                    <Card
                      variant='outlined'
                      sx={{
                        borderRadius: 'var(--radius-lg, 12px)',
                        borderColor: selectedModel?.id === model.id ? 'primary.main' : 'divider',
                        cursor: 'pointer',
                        transition: 'all var(--duration-normal)',
                        '&:hover': {
                          boxShadow: 'var(--elevation-card-hover)',
                        },
                      }}
                      onClick={() => setSelectedModelId(model.id)}
                    >
                      <CardContent sx={{ p: 2.5, '&:last-child': { pb: 2.5 } }}>
                        <Box
                          sx={{
                            display: 'flex',
                            justifyContent: 'space-between',
                            alignItems: 'flex-start',
                            mb: 2,
                          }}
                        >
                          <Avatar
                            sx={{
                              width: 48,
                              height: 48,
                              bgcolor: model.type === 'chat' ? 'primary.50' : 'success.50',
                              color: model.type === 'chat' ? 'primary.main' : 'success.main',
                            }}
                          >
                            {model.type === 'chat' ? <Cpu size={24} /> : <Layers size={24} />}
                          </Avatar>
                          <Chip
                            icon={getStatusConfig(model.status).icon}
                            label={getStatusConfig(model.status).label}
                            size='small'
                            color={getStatusConfig(model.status).color}
                            sx={{ height: 24 }}
                          />
                        </Box>

                        <Box sx={{ mb: 1 }}>
                          <Typography
                            variant='subtitle1'
                            sx={{ fontWeight: 600 }}
                          >
                            {model.name}
                            {settingsQuery.data?.default_model === model.id && (
                              <Chip
                                label={t('ai.model_settings.label.default')}
                                size='small'
                                color='primary'
                                sx={{ ml: 1, height: 20 }}
                              />
                            )}
                          </Typography>
                          <Typography
                            variant='caption'
                            color='text.secondary'
                          >
                            {model.provider}
                          </Typography>
                        </Box>

                        <Typography
                          variant='body2'
                          color='text.secondary'
                          sx={{ mb: 2, minHeight: 40 }}
                        >
                          {model.description}
                        </Typography>

                        <Box sx={{ display: 'flex', flexWrap: 'wrap', gap: 0.5, mb: 2 }}>
                          {model.capabilities.map((cap) => (
                            <Chip
                              key={cap}
                              label={cap}
                              size='small'
                              variant='outlined'
                              sx={{ fontSize: 'var(--type-xs)' }}
                            />
                          ))}
                        </Box>

                        <Divider sx={{ mb: 1.5 }} />

                        <Grid
                          container
                          spacing={1}
                        >
                          <Grid
                            item
                            xs={6}
                          >
                            <Typography
                              variant='caption'
                              color='text.secondary'
                            >
                              {t('ai.model_settings.label.max_token')}
                            </Typography>
                            <Typography
                              variant='body2'
                              sx={{ fontWeight: 500 }}
                            >
                              {model.max_tokens ? model.max_tokens.toLocaleString() : '-'}
                            </Typography>
                          </Grid>
                          <Grid
                            item
                            xs={6}
                          >
                            <Typography
                              variant='caption'
                              color='text.secondary'
                            >
                              {t('ai.model_settings.label.input_price')}
                            </Typography>
                            <Typography
                              variant='body2'
                              sx={{ fontWeight: 500 }}
                            >
                              {model.pricing.input_per_1k
                                ? `$${model.pricing.input_per_1k}/1K`
                                : '-'}
                            </Typography>
                          </Grid>
                        </Grid>
                      </CardContent>
                    </Card>
                  </Grid>
                ))}
              </Grid>
            </Box>
          ),
        } as SettingSection,
      ],
    },
    {
      id: 'config',
      label: t('ai.model_settings.tab.config'),
      icon: <Settings size={18} />,
      sections: [
        {
          id: 'config-section',
          title: t('ai.model_settings.tab.config'),
          content: (
            <Grid
              container
              spacing={3}
            >
              <Grid
                item
                xs={12}
                md={8}
              >
                <Paper
                  variant='outlined'
                  sx={{ p: 3, borderRadius: 'var(--radius-lg, 12px)' }}
                >
                  <Typography
                    variant='h6'
                    sx={{ fontWeight: 600, mb: 2 }}
                  >
                    {t('ai.model_settings.label.current_model')}
                    {selectedModel?.name ?? t('ai.model_settings.empty.no_model')}
                  </Typography>
                  <Divider sx={{ mb: 3 }} />

                  <Box sx={{ mb: 3 }}>
                    <Box sx={{ display: 'flex', justifyContent: 'space-between', mb: 1 }}>
                      <Typography
                        variant='body2'
                        sx={{ fontWeight: 500 }}
                      >
                        {t('ai.model_settings.param.temperature')}
                      </Typography>
                      <Typography
                        variant='body2'
                        color='primary.main'
                        sx={{ fontWeight: 600 }}
                      >
                        {temperature.toFixed(1)}
                      </Typography>
                    </Box>
                    <Slider
                      value={temperature}
                      onChange={(_, v) => setTemperature(v as number)}
                      step={0.1}
                      min={0}
                      max={2}
                      valueLabelDisplay='auto'
                    />
                    <Typography
                      variant='caption'
                      color='text.secondary'
                    >
                      {t('ai.model_settings.param.temperature_desc')}
                    </Typography>
                  </Box>

                  <Box sx={{ mb: 3 }}>
                    <Box sx={{ display: 'flex', justifyContent: 'space-between', mb: 1 }}>
                      <Typography
                        variant='body2'
                        sx={{ fontWeight: 500 }}
                      >
                        {t('ai.model_settings.param.max_tokens')}
                      </Typography>
                      <Typography
                        variant='body2'
                        color='primary.main'
                        sx={{ fontWeight: 600 }}
                      >
                        {maxTokens}
                      </Typography>
                    </Box>
                    <Slider
                      value={maxTokens}
                      onChange={(_, v) => setMaxTokens(v as number)}
                      step={128}
                      min={256}
                      max={selectedModel?.max_tokens || 8192}
                      valueLabelDisplay='auto'
                    />
                    <Typography
                      variant='caption'
                      color='text.secondary'
                    >
                      {t('ai.model_settings.param.max_tokens_desc')}
                    </Typography>
                  </Box>

                  <Box sx={{ mb: 3 }}>
                    <Box sx={{ display: 'flex', justifyContent: 'space-between', mb: 1 }}>
                      <Typography
                        variant='body2'
                        sx={{ fontWeight: 500 }}
                      >
                        {t('ai.model_settings.param.top_p')}
                      </Typography>
                      <Typography
                        variant='body2'
                        color='primary.main'
                        sx={{ fontWeight: 600 }}
                      >
                        {topP.toFixed(1)}
                      </Typography>
                    </Box>
                    <Slider
                      value={topP}
                      onChange={(_, v) => setTopP(v as number)}
                      step={0.1}
                      min={0}
                      max={1}
                      valueLabelDisplay='auto'
                    />
                    <Typography
                      variant='caption'
                      color='text.secondary'
                    >
                      {t('ai.model_settings.param.top_p_desc')}
                    </Typography>
                  </Box>

                  <Box sx={{ mb: 3 }}>
                    <Typography
                      variant='body2'
                      sx={{ fontWeight: 500, mb: 1 }}
                    >
                      {t('ai.model_settings.param.system_prompt')}
                    </Typography>
                    <TextField
                      fullWidth
                      multiline
                      rows={4}
                      value={systemPrompt}
                      onChange={(e) => setSystemPrompt(e.target.value)}
                      placeholder={t('ai.model_settings.placeholder.system_prompt')}
                    />
                  </Box>

                  <Box sx={{ display: 'flex', justifyContent: 'flex-end', gap: 1 }}>
                    <Button
                      variant='outlined'
                      startIcon={<RefreshCw size={16} />}
                      onClick={handleResetConfig}
                      disabled={!config}
                    >
                      {t('ai.model_settings.action.reset_default')}
                    </Button>
                    <Button
                      variant='contained'
                      startIcon={
                        saving ? (
                          <RefreshCw
                            size={16}
                            className='animate-spin'
                          />
                        ) : (
                          <Save size={16} />
                        )
                      }
                      onClick={handleSaveConfig}
                      disabled={saving}
                    >
                      {saving
                        ? t('ai.model_settings.status.saving')
                        : t('ai.model_settings.action.save_config')}
                    </Button>
                  </Box>
                </Paper>
              </Grid>

              <Grid
                item
                xs={12}
                md={4}
              >
                <Paper
                  variant='outlined'
                  sx={{ p: 3, borderRadius: 'var(--radius-lg, 12px)' }}
                >
                  <Typography
                    variant='subtitle1'
                    sx={{ fontWeight: 600, mb: 2 }}
                  >
                    {t('ai.model_settings.label.other_settings')}
                  </Typography>
                  <Divider sx={{ mb: 2 }} />

                  <List disablePadding>
                    <ListItem sx={{ px: 0 }}>
                      <ListItemIcon sx={{ minWidth: 36 }}>
                        <Server size={18} />
                      </ListItemIcon>
                      <ListItemText
                        primary={t('ai.model_settings.setting.stream')}
                        secondary={t('ai.model_settings.setting.stream_desc')}
                      />
                      <Switch
                        checked={settingsQuery.data?.enable_streaming ?? false}
                        disabled={!settingsQuery.data || updatingSettings}
                        onChange={(e) =>
                          handleUpdateSettings({ enable_streaming: e.target.checked })
                        }
                      />
                    </ListItem>
                    <ListItem sx={{ px: 0 }}>
                      <ListItemIcon sx={{ minWidth: 36 }}>
                        <Activity size={18} />
                      </ListItemIcon>
                      <ListItemText
                        primary={t('ai.model_settings.setting.function_calling')}
                        secondary={t('ai.model_settings.setting.function_calling_desc')}
                      />
                      <Switch
                        checked={settingsQuery.data?.enable_function_calling ?? false}
                        disabled={!settingsQuery.data || updatingSettings}
                        onChange={(e) =>
                          handleUpdateSettings({ enable_function_calling: e.target.checked })
                        }
                      />
                    </ListItem>
                  </List>
                </Paper>
              </Grid>
            </Grid>
          ),
        } as SettingSection,
      ],
    },
    {
      id: 'usage',
      label: t('ai.model_settings.tab.usage'),
      icon: <BarChart3 size={18} />,
      sections: [
        {
          id: 'usage-section',
          title: t('ai.model_settings.tab.usage'),
          content: (
            <Box>
              {/* 统计卡片 */}
              <Grid
                container
                spacing={2}
                sx={{ mb: 3 }}
              >
                <Grid
                  item
                  xs={12}
                  sm={4}
                >
                  <Paper sx={{ p: 2.5, borderRadius: 'var(--radius-lg, 12px)' }}>
                    <Box sx={{ display: 'flex', alignItems: 'center', gap: 2 }}>
                      <Avatar sx={{ bgcolor: 'primary.50', color: 'primary.main' }}>
                        <Zap size={22} />
                      </Avatar>
                      <Box>
                        <Typography
                          variant='h5'
                          sx={{ fontWeight: 700 }}
                        >
                          {Math.round(totalUsage.tokens / 1000)}K
                        </Typography>
                        <Typography
                          variant='body2'
                          color='text.secondary'
                        >
                          {t('ai.model_settings.usage.total_tokens')}
                        </Typography>
                      </Box>
                    </Box>
                  </Paper>
                </Grid>
                <Grid
                  item
                  xs={12}
                  sm={4}
                >
                  <Paper sx={{ p: 2.5, borderRadius: 'var(--radius-lg, 12px)' }}>
                    <Box sx={{ display: 'flex', alignItems: 'center', gap: 2 }}>
                      <Avatar sx={{ bgcolor: 'success.50', color: 'success.main' }}>
                        <TrendingUp size={22} />
                      </Avatar>
                      <Box>
                        <Typography
                          variant='h5'
                          sx={{ fontWeight: 700 }}
                        >
                          {totalUsage.requests}
                        </Typography>
                        <Typography
                          variant='body2'
                          color='text.secondary'
                        >
                          {t('ai.model_settings.usage.total_requests')}
                        </Typography>
                      </Box>
                    </Box>
                  </Paper>
                </Grid>
                <Grid
                  item
                  xs={12}
                  sm={4}
                >
                  <Paper sx={{ p: 2.5, borderRadius: 'var(--radius-lg, 12px)' }}>
                    <Box sx={{ display: 'flex', alignItems: 'center', gap: 2 }}>
                      <Avatar sx={{ bgcolor: 'warning.50', color: 'warning.main' }}>
                        <DollarSign size={22} />
                      </Avatar>
                      <Box>
                        <Typography
                          variant='h5'
                          sx={{ fontWeight: 700 }}
                        >
                          ${totalUsage.cost.toFixed(2)}
                        </Typography>
                        <Typography
                          variant='body2'
                          color='text.secondary'
                        >
                          {t('ai.model_settings.usage.total_cost')}
                        </Typography>
                      </Box>
                    </Box>
                  </Paper>
                </Grid>
              </Grid>

              <Grid
                container
                spacing={3}
              >
                <Grid
                  item
                  xs={12}
                  md={8}
                >
                  <Paper
                    variant='outlined'
                    sx={{ p: 3, borderRadius: 'var(--radius-lg, 12px)' }}
                  >
                    <Typography
                      variant='subtitle1'
                      sx={{ fontWeight: 600, mb: 2 }}
                    >
                      {t('ai.model_settings.usage.trend_7days')}
                    </Typography>
                    <Box sx={{ height: 300 }}>
                      {usageData.length > 0 ? (
                        <LazyChart
                          type='line'
                          data={usageChartData}
                          xKey='date'
                          yKey='tokens'
                        />
                      ) : (
                        <Box
                          sx={{
                            height: '100%',
                            display: 'flex',
                            alignItems: 'center',
                            justifyContent: 'center',
                          }}
                        >
                          <Typography
                            variant='body2'
                            color='text.secondary'
                          >
                            {t('ai.model_settings.usage.empty')}
                          </Typography>
                        </Box>
                      )}
                    </Box>
                  </Paper>
                </Grid>
                <Grid
                  item
                  xs={12}
                  md={4}
                >
                  <Paper
                    variant='outlined'
                    sx={{ p: 3, borderRadius: 'var(--radius-lg, 12px)' }}
                  >
                    <Typography
                      variant='subtitle1'
                      sx={{ fontWeight: 600, mb: 2 }}
                    >
                      {t('ai.model_settings.usage.model_ratio')}
                    </Typography>
                    <Box sx={{ height: 300 }}>
                      {modelUsageData.length > 0 ? (
                        <LazyChart
                          type='pie'
                          data={modelUsageData}
                        />
                      ) : (
                        <Box
                          sx={{
                            height: '100%',
                            display: 'flex',
                            alignItems: 'center',
                            justifyContent: 'center',
                          }}
                        >
                          <Typography
                            variant='body2'
                            color='text.secondary'
                          >
                            {t('ai.model_settings.usage.empty')}
                          </Typography>
                        </Box>
                      )}
                    </Box>
                  </Paper>
                </Grid>
              </Grid>

              <Box sx={{ mt: 3 }}>
                <Paper
                  variant='outlined'
                  sx={{ borderRadius: 'var(--radius-lg, 12px)', overflow: 'hidden' }}
                >
                  <Box sx={{ p: 2, borderBottom: 1, borderColor: 'divider' }}>
                    <Typography
                      variant='subtitle1'
                      sx={{ fontWeight: 600 }}
                    >
                      {t('ai.model_settings.usage.daily_detail')}
                    </Typography>
                  </Box>
                  <TableContainer>
                    <Table size='small'>
                      <TableHead>
                        <TableRow>
                          <TableCell>{t('ai.model_settings.table.date')}</TableCell>
                          <TableCell align='right'>
                            {t('ai.model_settings.table.requests')}
                          </TableCell>
                          <TableCell align='right'>{t('ai.model_settings.table.tokens')}</TableCell>
                          <TableCell align='right'>{t('ai.model_settings.table.cost')}</TableCell>
                        </TableRow>
                      </TableHead>
                      <TableBody>
                        {usageData.length === 0 && (
                          <TableRow>
                            <TableCell
                              colSpan={4}
                              align='center'
                            >
                              <Typography
                                variant='body2'
                                color='text.secondary'
                              >
                                {t('ai.model_settings.usage.empty')}
                              </Typography>
                            </TableCell>
                          </TableRow>
                        )}
                        {usageData.map((row) => (
                          <TableRow key={row.date}>
                            <TableCell>{row.date}</TableCell>
                            <TableCell align='right'>{row.requests}</TableCell>
                            <TableCell align='right'>{row.tokens.toLocaleString()}</TableCell>
                            <TableCell align='right'>${row.cost.toFixed(2)}</TableCell>
                          </TableRow>
                        ))}
                      </TableBody>
                    </Table>
                  </TableContainer>
                </Paper>
              </Box>
            </Box>
          ),
        } as SettingSection,
      ],
    },
    {
      id: 'api',
      label: t('ai.model_settings.tab.api'),
      icon: <Database size={18} />,
      sections: [
        {
          id: 'api-section',
          title: t('ai.model_settings.tab.api'),
          content: (
            <Box>
              <Paper
                variant='outlined'
                sx={{ p: 3, borderRadius: 'var(--radius-lg, 12px)', mb: 3 }}
              >
                <Typography
                  variant='subtitle1'
                  sx={{ fontWeight: 600, mb: 1 }}
                >
                  {t('ai.model_settings.api.key_management')}
                </Typography>
                <Typography
                  variant='body2'
                  color='text.secondary'
                >
                  {t('ai.model_settings.api.managed_by_deploy')}
                </Typography>
              </Paper>

              <Paper
                variant='outlined'
                sx={{ p: 3, borderRadius: 'var(--radius-lg, 12px)' }}
              >
                <Typography
                  variant='subtitle1'
                  sx={{ fontWeight: 600, mb: 2 }}
                >
                  {t('ai.model_settings.api.usage_tips')}
                </Typography>
                <List disablePadding>
                  <ListItem sx={{ px: 0, py: 1 }}>
                    <ListItemIcon sx={{ minWidth: 32 }}>
                      <AlertCircle
                        size={16}
                        style={{ color: theme.palette.warning[700] }}
                      />
                    </ListItemIcon>
                    <ListItemText
                      primary={
                        <Typography variant='body2'>
                          {t('ai.model_settings.api.tip_keep_safe')}
                        </Typography>
                      }
                    />
                  </ListItem>
                  <ListItem sx={{ px: 0, py: 1 }}>
                    <ListItemIcon sx={{ minWidth: 32 }}>
                      <AlertCircle
                        size={16}
                        style={{ color: theme.palette.warning[700] }}
                      />
                    </ListItemIcon>
                    <ListItemText
                      primary={
                        <Typography variant='body2'>
                          {t('ai.model_settings.api.tip_rotate_keys')}
                        </Typography>
                      }
                    />
                  </ListItem>
                  <ListItem sx={{ px: 0, py: 1 }}>
                    <ListItemIcon sx={{ minWidth: 32 }}>
                      <AlertCircle
                        size={16}
                        style={{ color: theme.palette.warning[700] }}
                      />
                    </ListItemIcon>
                    <ListItemText
                      primary={
                        <Typography variant='body2'>
                          {t('ai.model_settings.api.tip_multi_env')}
                        </Typography>
                      }
                    />
                  </ListItem>
                </List>
              </Paper>
            </Box>
          ),
        } as SettingSection,
      ],
    },
  ];

  return (
    <SettingsPageTemplate
      title={t('ai.model_settings.title')}
      subtitle={t('ai.model_settings.subtitle')}
      icon={<Settings className={styles.il1} />}
      tabs={tabs}
      showSaveButton={false}
      showResetButton={false}
    />
  );
};

export default AiModelSettingsPage;
