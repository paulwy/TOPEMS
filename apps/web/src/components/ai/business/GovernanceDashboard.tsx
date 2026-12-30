import React from 'react';
import {
  Box,
  Card,
  CardContent,
  Chip,
  Divider,
  LinearProgress,
  Paper,
  Stack,
  Typography,
  useTheme,
} from '@mui/material';
import { useTranslation } from 'react-i18next';
import { Grid } from '@/components/common';
import { formatNumber, EMPTY_DISPLAY } from '@/utils/format';
import {
  AlertTriangle,
  CheckCircle,
  Clock,
  DollarSign,
  Gauge,
  Shield,
  TrendingUp,
  Users,
  XCircle,
} from 'lucide-react';

export interface GovernanceDashboardData {
  overall_score: number;
  governance_level: string;
  key_metrics: {
    total_requests: number;
    successful_requests: number;
    failed_requests: number;
    success_rate: number;
    total_tokens: number;
    average_response_ms: number;
    p95_response_ms: number;
    active_users: number;
    active_agents: number;
    total_tool_calls: number;
    cache_hit_rate: number;
  };
  risk_assessment: {
    overall_risk_level: string;
    risk_score: number;
    high_risk_items: Array<{
      risk_id: string;
      category: string;
      description: string;
      level: string;
      impact: string;
      recommendation: string;
    }>;
  };
  compliance_status: {
    overall_compliance_rate: number;
    total_checks: number;
    passed_checks: number;
    failed_checks: number;
  };
  cost_analysis: {
    total_cost: number;
    currency: string;
    llm_cost: number;
    tool_cost: number;
    budget_usage: {
      total_budget: number;
      used_amount: number;
      usage_percent: number;
      is_over_budget: boolean;
    };
  };
}

interface GovernanceDashboardProps {
  data: GovernanceDashboardData;
  compact?: boolean;
}

const formatCompactCount = (num: unknown): string => {
  const n = typeof num === 'string' ? parseFloat(num) : typeof num === 'number' ? num : NaN;
  if (!Number.isFinite(n)) return EMPTY_DISPLAY;
  if (n >= 1000000) return `${(n / 1000000).toFixed(1)}M`;
  if (n >= 1000) return `${(n / 1000).toFixed(1)}K`;
  return n.toString();
};

export const GovernanceDashboard: React.FC<GovernanceDashboardProps> = ({
  data,
  compact = false,
}) => {
  const theme = useTheme();
  const { t } = useTranslation();

  const getScoreColor = (score: number): string => {
    const { success, warning, error } = theme.palette;
    if (score >= 90) return success.dark;
    if (score >= 75) return success.main;
    if (score >= 60) return warning.main;
    if (score >= 40) return warning.dark;
    return error.main;
  };

  const getRiskColor = (level: string): string => {
    const { success, warning, error, grey } = theme.palette;
    switch (level) {
      case 'low':
        return success.main;
      case 'medium':
        return warning.main;
      case 'high':
        return warning.dark;
      case 'critical':
        return error.main;
      default:
        return grey[600];
    }
  };

  const MetricCard: React.FC<{
    title: string;
    value: string | number;
    subtitle?: string;
    icon: React.ReactNode;
    color: string;
    progress?: number;
  }> = ({ title, value, subtitle, icon, color, progress }) => (
    <Card sx={{ boxShadow: 'var(--elevation-card-flat)', height: '100%' }}>
      <CardContent sx={{ p: 2 }}>
        <Box sx={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', mb: 1 }}>
          <Typography
            variant='caption'
            color='text.secondary'
          >
            {title}
          </Typography>
          <Box sx={{ color, display: 'flex' }}>{icon}</Box>
        </Box>
        <Typography
          variant='h5'
          sx={{ fontWeight: 700, mb: 0.5 }}
        >
          {value}
        </Typography>
        {subtitle && (
          <Typography
            variant='caption'
            color='text.secondary'
          >
            {subtitle}
          </Typography>
        )}
        {progress !== undefined && (
          <LinearProgress
            variant='determinate'
            value={Math.min(progress, 100)}
            sx={{
              mt: 1,
              height: 4,
              borderRadius: 'var(--radius-md, 8px)',
              bgcolor: `${color}20`,
              '& .MuiLinearProgress-bar': { bgcolor: color },
            }}
          />
        )}
      </CardContent>
    </Card>
  );

  return (
    <Box>
      {/* 总体评分 */}
      <Paper
        sx={{
          boxShadow: 'var(--elevation-card-flat)',
          p: 3,
          mb: 3,
          borderRadius: 'var(--radius-md, 8px)',
          background: `linear-gradient(135deg, ${getScoreColor(data.overall_score)}15 0%, ${theme.palette.background.paper} 100%)`,
        }}
      >
        <Box
          sx={{
            display: 'flex',
            alignItems: 'center',
            justifyContent: 'space-between',
            flexWrap: 'wrap',
            gap: 2,
          }}
        >
          <Box>
            <Typography
              variant='h6'
              sx={{ fontWeight: 600, mb: 0.5 }}
            >
              {t('ai.governance_dashboard.title')}
            </Typography>
            <Typography
              variant='body2'
              color='text.secondary'
            >
              {t('ai.governance_dashboard.subtitle')}
            </Typography>
          </Box>
          <Box sx={{ display: 'flex', alignItems: 'center', gap: 3 }}>
            <Box sx={{ textAlign: 'center' }}>
              <Typography
                variant='h3'
                sx={{ fontWeight: 800, color: getScoreColor(data.overall_score) }}
              >
                {formatNumber(data.overall_score, 1)}
              </Typography>
              <Typography
                variant='caption'
                color='text.secondary'
              >
                {t('ai.governance_dashboard.score')}
              </Typography>
            </Box>
            <Chip
              label={data.governance_level}
              sx={{
                // 白字压 success/warning/grey.300 只有 1.5~1.8:1，改中性底 + 语义描边
                bgcolor: 'var(--surface-3)',
                color: 'text.primary',
                border: '1px solid',
                borderColor: getScoreColor(data.overall_score),
                fontWeight: 600,
                px: 1,
              }}
            />
          </Box>
        </Box>
      </Paper>

      {/* 关键指标 */}
      <Grid
        container
        spacing={2}
        sx={{ mb: 3 }}
      >
        <Grid
          xs={6}
          sm={4}
          md={2}
        >
          <MetricCard
            title={t('ai.governance_dashboard.stat_total_requests')}
            value={formatCompactCount(data.key_metrics.total_requests)}
            icon={<Gauge size={18} />}
            color='primary'
          />
        </Grid>
        <Grid
          xs={6}
          sm={4}
          md={2}
        >
          <MetricCard
            title={t('ai.governance_dashboard.stat_success_rate')}
            value={`${formatNumber(data.key_metrics.success_rate, 1)}%`}
            icon={<CheckCircle size={18} />}
            color='success.700'
            progress={data.key_metrics.success_rate}
          />
        </Grid>
        <Grid
          xs={6}
          sm={4}
          md={2}
        >
          <MetricCard
            title={t('ai.governance_dashboard.stat_avg_response')}
            value={`${formatNumber(data.key_metrics.average_response_ms, 0)}ms`}
            subtitle={`P95: ${formatNumber(data.key_metrics.p95_response_ms, 0)}ms`}
            icon={<Clock size={18} />}
            color={theme.palette.warning.main}
          />
        </Grid>
        <Grid
          xs={6}
          sm={4}
          md={2}
        >
          <MetricCard
            title={t('ai.governance_dashboard.stat_token_usage')}
            value={formatCompactCount(data.key_metrics.total_tokens)}
            icon={<TrendingUp size={18} />}
            color={theme.palette.secondary.dark}
          />
        </Grid>
        <Grid
          xs={6}
          sm={4}
          md={2}
        >
          <MetricCard
            title={t('ai.governance_dashboard.stat_active_users')}
            value={formatCompactCount(data.key_metrics.active_users)}
            icon={<Users size={18} />}
            color={theme.palette.info.main}
          />
        </Grid>
        <Grid
          xs={6}
          sm={4}
          md={2}
        >
          <MetricCard
            title={t('ai.governance_dashboard.stat_cache_hit')}
            value={`${formatNumber(data.key_metrics.cache_hit_rate, 1)}%`}
            icon={<Shield size={18} />}
            color='success.main'
            progress={data.key_metrics.cache_hit_rate}
          />
        </Grid>
      </Grid>

      {!compact && (
        <Grid
          container
          spacing={2}
        >
          {/* 风险评估 */}
          <Grid
            xs={12}
            md={6}
          >
            <Card sx={{ boxShadow: 'var(--elevation-card-flat)', height: '100%' }}>
              <CardContent sx={{ p: 2.5 }}>
                <Box sx={{ display: 'flex', alignItems: 'center', gap: 1, mb: 2 }}>
                  <AlertTriangle
                    size={20}
                    style={{ color: getRiskColor(data.risk_assessment.overall_risk_level) }}
                  />
                  <Typography
                    variant='subtitle1'
                    sx={{ fontWeight: 600 }}
                  >
                    {t('ai.governance_dashboard.risk_title')}
                  </Typography>
                  <Chip
                    label={data.risk_assessment.overall_risk_level}
                    size='small'
                    sx={{
                      ml: 'auto',
                      bgcolor: 'var(--surface-3)',
                      color: 'text.primary',
                      border: '1px solid',
                      borderColor: getRiskColor(data.risk_assessment.overall_risk_level),
                    }}
                  />
                </Box>

                <Box sx={{ mb: 2 }}>
                  <Box sx={{ display: 'flex', justifyContent: 'space-between', mb: 0.5 }}>
                    <Typography
                      variant='caption'
                      color='text.secondary'
                    >
                      {t('ai.governance_dashboard.risk_score')}
                    </Typography>
                    <Typography
                      variant='caption'
                      sx={{ fontWeight: 600 }}
                    >
                      {`${formatNumber(data.risk_assessment.risk_score, 1)}/100`}
                    </Typography>
                  </Box>
                  <LinearProgress
                    variant='determinate'
                    value={data.risk_assessment.risk_score}
                    sx={{
                      height: 6,
                      borderRadius: 'var(--radius-lg, 12px)',
                      bgcolor: `${getRiskColor(data.risk_assessment.overall_risk_level)}20`,
                      '& .MuiLinearProgress-bar': {
                        bgcolor: getRiskColor(data.risk_assessment.overall_risk_level),
                      },
                    }}
                  />
                </Box>

                <Divider sx={{ my: 1.5 }} />

                <Typography
                  variant='caption'
                  color='text.secondary'
                  sx={{ display: 'block', mb: 1 }}
                >
                  {t('ai.governance_dashboard.risk_high_items', {
                    count: data.risk_assessment.high_risk_items.length,
                  })}
                </Typography>

                <Stack spacing={1}>
                  {data.risk_assessment.high_risk_items.slice(0, 3).map((item) => (
                    <Paper
                      key={item.risk_id}
                      variant='outlined'
                      sx={{ p: 1.5, borderRadius: 'var(--radius-sm, 4px)' }}
                    >
                      <Box sx={{ display: 'flex', alignItems: 'flex-start', gap: 1 }}>
                        <XCircle
                          size={16}
                          style={{
                            color: getRiskColor(item.level),
                            marginTop: 'var(--space-0-5)',
                            flexShrink: 0,
                          }}
                        />
                        <Box sx={{ flex: 1, minWidth: 0 }}>
                          <Typography
                            variant='body2'
                            sx={{ fontWeight: 500, mb: 0.25 }}
                          >
                            {item.description}
                          </Typography>
                          <Typography
                            variant='caption'
                            color='text.secondary'
                          >
                            {item.category} · {item.impact}
                          </Typography>
                        </Box>
                      </Box>
                    </Paper>
                  ))}
                </Stack>
              </CardContent>
            </Card>
          </Grid>

          {/* 合规与成本 */}
          <Grid
            xs={12}
            md={6}
          >
            <Stack
              spacing={2}
              sx={{ height: '100%' }}
            >
              {/* 合规状态 */}
              <Card sx={{ boxShadow: 'var(--elevation-card-flat)' }}>
                <CardContent sx={{ p: 2.5 }}>
                  <Box sx={{ display: 'flex', alignItems: 'center', gap: 1, mb: 2 }}>
                    <Shield
                      size={20}
                      style={{ color: theme.palette.primary.main }}
                    />
                    <Typography
                      variant='subtitle1'
                      sx={{ fontWeight: 600 }}
                    >
                      {t('ai.governance_dashboard.compliance_title')}
                    </Typography>
                  </Box>

                  <Box sx={{ display: 'flex', alignItems: 'center', gap: 2, mb: 2 }}>
                    <Box sx={{ flex: 1 }}>
                      <Box sx={{ display: 'flex', justifyContent: 'space-between', mb: 0.5 }}>
                        <Typography
                          variant='caption'
                          color='text.secondary'
                        >
                          {t('ai.governance_dashboard.compliance_rate')}
                        </Typography>
                        <Typography
                          variant='caption'
                          sx={{ fontWeight: 600 }}
                        >
                          {`${formatNumber(data.compliance_status.overall_compliance_rate, 1)}%`}
                        </Typography>
                      </Box>
                      <LinearProgress
                        variant='determinate'
                        value={data.compliance_status.overall_compliance_rate}
                        sx={(theme) => ({
                          height: 8,
                          borderRadius: 'var(--radius-xl, 16px)',
                          bgcolor: `${theme.palette.primary.main}20`,
                          '& .MuiLinearProgress-bar': { bgcolor: theme.palette.primary.main },
                        })}
                      />
                    </Box>
                  </Box>

                  <Grid
                    container
                    spacing={1}
                  >
                    <Grid xs={4}>
                      <Paper
                        variant='outlined'
                        sx={{ p: 1, textAlign: 'center', borderRadius: 'var(--radius-sm, 4px)' }}
                      >
                        <Typography
                          variant='h6'
                          sx={{ fontWeight: 700, color: 'text.primary' }}
                        >
                          {data.compliance_status.total_checks}
                        </Typography>
                        <Typography
                          variant='caption'
                          color='text.secondary'
                        >
                          {t('ai.governance_dashboard.compliance_checks')}
                        </Typography>
                      </Paper>
                    </Grid>
                    <Grid xs={4}>
                      <Paper
                        variant='outlined'
                        sx={(theme) => ({
                          p: 1,
                          textAlign: 'center',
                          borderRadius: 'var(--radius-sm, 4px)',
                          borderColor: `${theme.palette.success[800]}50`,
                        })}
                      >
                        <Typography
                          variant='h6'
                          sx={(theme) => ({ fontWeight: 700, color: theme.palette.success[800] })}
                        >
                          {data.compliance_status.passed_checks}
                        </Typography>
                        <Typography
                          variant='caption'
                          color='text.secondary'
                        >
                          {t('ai.governance_dashboard.compliance_passed')}
                        </Typography>
                      </Paper>
                    </Grid>
                    <Grid xs={4}>
                      <Paper
                        variant='outlined'
                        sx={(theme) => ({
                          p: 1,
                          textAlign: 'center',
                          borderRadius: 'var(--radius-sm, 4px)',
                          borderColor: `${theme.palette.error[800]}50`,
                        })}
                      >
                        <Typography
                          variant='h6'
                          sx={(theme) => ({ fontWeight: 700, color: theme.palette.error[800] })}
                        >
                          {data.compliance_status.failed_checks}
                        </Typography>
                        <Typography
                          variant='caption'
                          color='text.secondary'
                        >
                          {t('ai.governance_dashboard.compliance_failed')}
                        </Typography>
                      </Paper>
                    </Grid>
                  </Grid>
                </CardContent>
              </Card>

              {/* 成本分析 */}
              <Card sx={{ boxShadow: 'var(--elevation-card-flat)' }}>
                <CardContent sx={{ p: 2.5 }}>
                  <Box sx={{ display: 'flex', alignItems: 'center', gap: 1, mb: 2 }}>
                    <DollarSign
                      size={20}
                      style={{ color: theme.palette.success[700] }}
                    />
                    <Typography
                      variant='subtitle1'
                      sx={{ fontWeight: 600 }}
                    >
                      {t('ai.governance_dashboard.cost_title')}
                    </Typography>
                  </Box>

                  <Box sx={{ display: 'flex', alignItems: 'baseline', gap: 1, mb: 2 }}>
                    <Typography
                      variant='h4'
                      sx={{ fontWeight: 700 }}
                    >
                      {formatNumber(data.cost_analysis.total_cost, 2)}
                    </Typography>
                    <Typography
                      variant='body1'
                      color='text.secondary'
                    >
                      {data.cost_analysis.currency}
                    </Typography>
                  </Box>

                  <Grid
                    container
                    spacing={1}
                    sx={{ mb: 2 }}
                  >
                    <Grid xs={6}>
                      <Typography
                        variant='caption'
                        color='text.secondary'
                      >
                        {t('ai.governance_dashboard.cost_llm')}
                      </Typography>
                      <Typography
                        variant='body2'
                        sx={{ fontWeight: 600 }}
                      >
                        {formatNumber(data.cost_analysis.llm_cost, 2)} {data.cost_analysis.currency}
                      </Typography>
                    </Grid>
                    <Grid xs={6}>
                      <Typography
                        variant='caption'
                        color='text.secondary'
                      >
                        {t('ai.governance_dashboard.cost_tools')}
                      </Typography>
                      <Typography
                        variant='body2'
                        sx={{ fontWeight: 600 }}
                      >
                        {formatNumber(data.cost_analysis.tool_cost, 2)}{' '}
                        {data.cost_analysis.currency}
                      </Typography>
                    </Grid>
                  </Grid>

                  <Divider sx={{ my: 1.5 }} />

                  <Box>
                    <Box sx={{ display: 'flex', justifyContent: 'space-between', mb: 0.5 }}>
                      <Typography
                        variant='caption'
                        color='text.secondary'
                      >
                        {t('ai.governance_dashboard.cost_budget', {
                          used: formatNumber(data.cost_analysis.budget_usage.used_amount, 2),
                          total: formatNumber(data.cost_analysis.budget_usage.total_budget, 2),
                        })}
                      </Typography>
                      <Typography
                        variant='caption'
                        sx={{ fontWeight: 600 }}
                        color={data.cost_analysis.budget_usage.is_over_budget ? 'error' : 'primary'}
                      >
                        {`${formatNumber(data.cost_analysis.budget_usage.usage_percent, 1)}%`}
                      </Typography>
                    </Box>
                    <LinearProgress
                      variant='determinate'
                      value={Math.min(data.cost_analysis.budget_usage.usage_percent, 100)}
                      sx={{
                        height: 6,
                        borderRadius: 'var(--radius-lg, 12px)',
                        bgcolor: data.cost_analysis.budget_usage.is_over_budget
                          ? `${theme.palette.error[800]}20`
                          : `${theme.palette.success[700]}20`,
                        '& .MuiLinearProgress-bar': {
                          bgcolor: data.cost_analysis.budget_usage.is_over_budget
                            ? theme.palette.error[800]
                            : theme.palette.success[700],
                        },
                      }}
                    />
                  </Box>
                </CardContent>
              </Card>
            </Stack>
          </Grid>
        </Grid>
      )}
    </Box>
  );
};

export default GovernanceDashboard;
