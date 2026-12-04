import React, { useEffect, useMemo, useState } from 'react';
import styles from './AiModelSettingsPage.module.css';
import { useQuery } from '@tanstack/react-query';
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
  Alert,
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
  Edit3,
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
  is_default: boolean;
}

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
  const { data: modelsRes, isLoading: modelsLoading } = useQuery({
    queryKey: ['ai', 'models'],
    queryFn: () => aiApi.listModels(),
    staleTime: 5 * 60 * 1000,
  });
  const models: AIModel[] = useMemo(
    () =>
      (modelsRes?.data ?? []).map((m) => ({
        id: m.id,
        name: m.name,
        provider: m.provider,
        type: m.type,
        description: m.description ?? '',
        status: m.status,
        max_tokens: m.max_tokens ?? 0,
        capabilities: m.capabilities ?? [],
        pricing: {
          input_per_1k: m.pricing?.input_per_1k ?? 0,
          output_per_1k: m.pricing?.output_per_1k ?? 0,
        },
        is_default: false,
      })),
    [modelsRes]
  );
  const addNotification = useNotificationStore((state) => state.addNotification);
  const { t } = useTranslation();
  const [selectedModelId, setSelectedModelId] = useState<string | null>(null);
  const selectedModel = useMemo(
    () => models.find((m) => m.id === selectedModelId) ?? models[0],
    [models, selectedModelId]
  );
  useEffect(() => {
    if (!models.length) return;
    setSelectedModelId((prev) =>
      prev && models.some((m) => m.id === prev) ? prev : (models[0]?.id ?? null)
    );
  }, [models]);
  const { data: modelConfigRes } = useQuery({
    queryKey: ['ai', 'modelConfig', selectedModel?.id],
    queryFn: () => aiApi.getModelConfig(selectedModel!.id),
    enabled: !!selectedModel?.id,
  });
  useEffect(() => {
    const c = modelConfigRes?.data;
    if (!c) return;
    setTemperature(c.temperature);
    setMaxTokens(c.max_tokens);
    setTopP(c.top_p);
    if (c.system_prompt) setSystemPrompt(c.system_prompt);
  }, [modelConfigRes]);
  const { data: usageRes } = useQuery({
    queryKey: ['ai', 'usage'],
    queryFn: () => aiApi.getUsageStats({ group_by: 'day' }),
    staleTime: 5 * 60 * 1000,
  });
  const [temperature, setTemperature] = useState(0.7);
  const [maxTokens, setMaxTokens] = useState(2048);
  const [topP, setTopP] = useState(1);
  const [systemPrompt, setSystemPrompt] = useState(t('ai.ai_model_settings_page.k29'));
  const [saving, setSaving] = useState(false);

  const handleSaveConfig = async () => {
    if (!selectedModel) return;
    setSaving(true);
    try {
      await aiApi.updateModelConfig(selectedModel.id, {
        temperature,
        max_tokens: maxTokens,
        top_p: topP,
        system_prompt: systemPrompt,
      });
      addNotification({
        title: t('ai.model_settings.message.save_success_title'),
        message: t('ai.model_settings.message.save_success_body'),
        type: 'success',
      });
    } catch {
      addNotification({
        title: t('ai.model_settings.message.save_failed_title'),
        message: t('ai.model_settings.message.save_failed_body'),
        type: 'error',
      });
    } finally {
      setSaving(false);
    }
  };

  const usageData = useMemo(() => {
    const map = new Map<string, { date: string; tokens: number; cost: number; requests: number }>();
    for (const b of usageRes?.data?.breakdown ?? []) {
      const row = map.get(b.date) ?? { date: b.date, tokens: 0, cost: 0, requests: 0 };
      row.tokens += b.tokens;
      row.cost += b.cost;
      row.requests += b.requests;
      map.set(b.date, row);
    }
    return [...map.values()].sort((a, b) => a.date.localeCompare(b.date));
  }, [usageRes]);

  const modelUsageData = useMemo(() => {
    const map = new Map<string, number>();
    for (const b of usageRes?.data?.breakdown ?? []) {
      map.set(b.model_id, (map.get(b.model_id) ?? 0) + b.tokens);
    }
    const total = [...map.values()].reduce((a, b) => a + b, 0);
    if (!total) return [];
    return [...map.entries()].map(([id, tokens]) => ({
      name: models.find((m) => m.id === id)?.name ?? id,
      value: Math.round((tokens / total) * 100),
    }));
  }, [usageRes, models]);

  const totalUsage = {
    tokens: usageRes?.data?.total_tokens ?? 0,
    cost: usageRes?.data?.total_cost ?? 0,
    requests: usageRes?.data?.total_requests ?? 0,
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
              {!modelsLoading && models.length === 0 ? (
                <Alert
                  severity='info'
                  sx={{ mb: 2 }}
                >
                  {t('ai.model_settings.list.empty', {
                    defaultValue: '后端尚未返回可用模型，请先在 AI 服务配置中接入模型供应商。',
                  })}
                </Alert>
              ) : null}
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
                        borderRadius: 3,
                        borderColor: selectedModel?.id === model.id ? 'primary.main' : 'divider',
                        cursor: 'pointer',
                        transition: 'all 0.2s',
                        '&:hover': {
                          boxShadow: 2,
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
                            {model.is_default && (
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
                              sx={{ fontSize: 11 }}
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
                              {model.max_tokens.toLocaleString()}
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
                              ${model.pricing.input_per_1k}/1K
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
                  sx={{ p: 3, borderRadius: 3 }}
                >
                  <Typography
                    variant='h6'
                    sx={{ fontWeight: 600, mb: 2 }}
                  >
                    {t('ai.model_settings.label.current_model')}
                    {selectedModel?.name ?? '-'}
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
                      max={selectedModel?.max_tokens ?? 4096}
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
                  sx={{ p: 3, borderRadius: 3 }}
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
                      <Switch defaultChecked />
                    </ListItem>
                    <ListItem sx={{ px: 0 }}>
                      <ListItemIcon sx={{ minWidth: 36 }}>
                        <Activity size={18} />
                      </ListItemIcon>
                      <ListItemText
                        primary={t('ai.model_settings.setting.history')}
                        secondary={t('ai.model_settings.setting.history_desc')}
                      />
                      <Switch defaultChecked />
                    </ListItem>
                    <ListItem sx={{ px: 0 }}>
                      <ListItemIcon sx={{ minWidth: 36 }}>
                        <Zap size={18} />
                      </ListItemIcon>
                      <ListItemText
                        primary={t('ai.model_settings.setting.retry')}
                        secondary={t('ai.model_settings.setting.retry_desc')}
                      />
                      <Switch defaultChecked />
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
                  <Paper sx={{ p: 2.5, borderRadius: 3 }}>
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
                  <Paper sx={{ p: 2.5, borderRadius: 3 }}>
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
                  <Paper sx={{ p: 2.5, borderRadius: 3 }}>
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
                    sx={{ p: 3, borderRadius: 3 }}
                  >
                    <Typography
                      variant='subtitle1'
                      sx={{ fontWeight: 600, mb: 2 }}
                    >
                      {t('ai.model_settings.usage.trend_7days')}
                    </Typography>
                    <Box sx={{ height: 300 }}>
                      <LazyChart
                        type='line'
                        data={usageData}
                        xKey='date'
                        yKey='tokens'
                      />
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
                    sx={{ p: 3, borderRadius: 3 }}
                  >
                    <Typography
                      variant='subtitle1'
                      sx={{ fontWeight: 600, mb: 2 }}
                    >
                      {t('ai.model_settings.usage.model_ratio')}
                    </Typography>
                    <Box sx={{ height: 300 }}>
                      <LazyChart
                        type='pie'
                        data={modelUsageData}
                      />
                    </Box>
                  </Paper>
                </Grid>
              </Grid>

              <Box sx={{ mt: 3 }}>
                <Paper
                  variant='outlined'
                  sx={{ borderRadius: 3, overflow: 'hidden' }}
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
                sx={{ p: 3, borderRadius: 3, mb: 3 }}
              >
                <Box
                  sx={{
                    display: 'flex',
                    justifyContent: 'space-between',
                    alignItems: 'center',
                    mb: 2,
                  }}
                >
                  <Typography
                    variant='subtitle1'
                    sx={{ fontWeight: 600 }}
                  >
                    {t('ai.model_settings.api.key_management')}
                  </Typography>
                  <Button
                    variant='contained'
                    startIcon={<Edit3 size={16} />}
                    size='small'
                    disabled
                  >
                    {t('ai.model_settings.api.add_key')}
                  </Button>
                </Box>
                <Divider sx={{ mb: 2 }} />

                <TableContainer>
                  <Table size='small'>
                    <TableHead>
                      <TableRow>
                        <TableCell>{t('ai.model_settings.api.table.name')}</TableCell>
                        <TableCell>{t('ai.model_settings.api.table.key')}</TableCell>
                        <TableCell>{t('ai.model_settings.api.table.provider')}</TableCell>
                        <TableCell>{t('ai.model_settings.api.table.status')}</TableCell>
                        <TableCell>{t('ai.model_settings.api.table.created')}</TableCell>
                        <TableCell align='right'>
                          {t('ai.model_settings.api.table.actions')}
                        </TableCell>
                      </TableRow>
                    </TableHead>
                    <TableBody>
                      <TableRow>
                        <TableCell
                          colSpan={6}
                          sx={{ py: 4, textAlign: 'center' }}
                        >
                          <Typography
                            variant='body2'
                            color='text.secondary'
                          >
                            {t('ai.model_settings.api.not_available', {
                              defaultValue:
                                '后端尚未提供 API 密钥管理接口，密钥请在部署环境变量中配置。',
                            })}
                          </Typography>
                        </TableCell>
                      </TableRow>
                    </TableBody>
                  </Table>
                </TableContainer>
              </Paper>

              <Paper
                variant='outlined'
                sx={{ p: 3, borderRadius: 3 }}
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
