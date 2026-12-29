import { designTokens } from '@topems/tokens';
import styles from './StatCardComponent.module.css';
import React from 'react';
import { Box, Card, CardContent, Typography, Chip, Stack } from '@mui/material';
import { SkeletonLine, SkeletonStatValue } from '../../common/SkeletonPrimitives';
import { TrendingUp, TrendingDown, Minus } from 'lucide-react';
import type { StatCard as StatCardType } from './types';
import i18n from '@/i18n';
import { semanticTileSx } from '@/theme/semanticTile';

const colorMap: Record<string, string> = {
  primary: 'primary.main',
  secondary: 'secondary.main',
  success: 'success.dark',
  warning: 'warning.main',
  error: 'error.main',
  info: 'info.main',
};

const sizeStyles = {
  small: { padding: 1.5, iconSize: 36, titleSize: 'body2' as const, valueSize: 'h5' as const },
  medium: { padding: 2, iconSize: 48, titleSize: 'body2' as const, valueSize: 'h4' as const },
  large: { padding: 3, iconSize: 56, titleSize: 'body1' as const, valueSize: 'h3' as const },
};

const MiniTrendChart: React.FC<{ data: number[]; color: string }> = ({ data, color }) => {
  if (!data || data.length === 0) return null;
  const safeData = data.map((v) => Number(v) || 0);
  const max = Math.max(...safeData);
  const min = Math.min(...safeData);
  const range = max - min || 1;
  const points = safeData
    .map((value, index) => {
      const x = (index / Math.max(safeData.length - 1, 1)) * 100;
      const y = Math.min(100, Math.max(0, 100 - ((value - min) / range) * 100));
      return `${x},${y}`;
    })
    .join(' ');
  return (
    <svg
      width='100%'
      height='100%'
      preserveAspectRatio='none'
    >
      <polyline
        points={points}
        fill='none'
        stroke={color}
        strokeWidth='2'
        strokeLinecap='round'
        strokeLinejoin='round'
      />
    </svg>
  );
};

export const StatCardComponent: React.FC<StatCardType & { loading?: boolean }> = ({
  title,
  value,
  unit,
  change,
  changeLabel,
  icon,
  color = 'primary',
  onClick,
  loading,
  trend,
  progress,
  progressLabel,
  subtitle,
  tags,
  variant = 'elevation',
  size = 'medium',
  customGradient,
}) => {
  const bgColor = colorMap[color] || colorMap.primary;
  const currentSize = sizeStyles[size];
  // 进度百分比钳制在 0–100，避免后端/计算异常传入负值或超 100 导致非法宽度
  const safeProgress =
    progress === undefined ? undefined : Math.min(100, Math.max(0, Number(progress) || 0));

  return (
    <Card
      variant={variant}
      sx={{
        borderRadius: 'var(--radius-md, 8px)',
        cursor: onClick ? 'pointer' : 'default',
        transition: 'transform var(--duration-normal), box-shadow var(--duration-normal)',
        '&:hover': onClick
          ? { transform: 'translateY(-2px)', boxShadow: 'var(--elevation-card-hover)' }
          : {},
      }}
      onClick={onClick}
    >
      <CardContent sx={{ padding: currentSize.padding }}>
        <Box sx={{ display: 'flex', alignItems: 'flex-start', justifyContent: 'space-between' }}>
          <Box sx={{ flex: 1 }}>
            <Box sx={{ display: 'flex', alignItems: 'center', gap: 1, mb: 0.5 }}>
              <Typography
                variant={currentSize.titleSize}
                color='text.secondary'
              >
                {title}
              </Typography>
              {tags && tags.length > 0 && (
                <Stack
                  direction='row'
                  spacing={0.5}
                >
                  {tags.map((tag, index) => (
                    <Chip
                      key={index}
                      label={tag.label}
                      size='small'
                      sx={{
                        height: 20,
                        fontSize: designTokens.typography.fontSize.scale['0.65rem'],
                        // `${bgColor}20` 这种字符串拼 alpha 对 'success.dark' 之类是非法值，
                        // 会被整条丢弃；改用语义软底瓦片，两种模式下都算得出对比度
                        ...(tag.color
                          ? { bgcolor: 'action.hover', color: tag.color }
                          : semanticTileSx(color, 0.12)),
                      }}
                    />
                  ))}
                </Stack>
              )}
            </Box>
            {subtitle && (
              <Typography
                variant='caption'
                color='text.secondary'
                sx={{ display: 'block', mb: 0.5 }}
              >
                {subtitle}
              </Typography>
            )}
            {loading ? (
              <>
                <SkeletonStatValue
                  width={80}
                  height={32}
                />
                <SkeletonLine
                  width={60}
                  height={20}
                />
              </>
            ) : (
              <>
                <Typography
                  variant={currentSize.valueSize}
                  sx={{ fontWeight: 700 }}
                >
                  {value}
                  {unit && (
                    <Typography
                      component='span'
                      variant='body2'
                      color='text.secondary'
                      sx={{ ml: 0.5 }}
                    >
                      {unit}
                    </Typography>
                  )}
                </Typography>
                {change !== undefined && (
                  <Box sx={{ display: 'flex', alignItems: 'center', gap: 0.5, mt: 0.5 }}>
                    {change > 0 ? (
                      <TrendingUp className={styles.il1} />
                    ) : change < 0 ? (
                      <TrendingDown className={styles.il2} />
                    ) : (
                      <Minus className={styles.il3} />
                    )}
                    <Typography
                      variant='caption'
                      sx={{
                        color:
                          change > 0
                            ? 'success.main'
                            : change < 0
                              ? 'error.main'
                              : 'text.secondary',
                      }}
                    >
                      {change > 0 ? '+' : ''}
                      {change}
                      {changeLabel && ` ${changeLabel}`}
                    </Typography>
                  </Box>
                )}
                {progress !== undefined && (
                  <Box sx={{ mt: 1 }}>
                    <Box sx={{ display: 'flex', justifyContent: 'space-between', mb: 0.5 }}>
                      <Typography
                        variant='caption'
                        color='text.secondary'
                      >
                        {progressLabel || i18n.t('templates.stat_card_component.k0')}
                      </Typography>
                      <Typography
                        variant='caption'
                        color='text.secondary'
                      >
                        {safeProgress}%
                      </Typography>
                    </Box>
                    <Box
                      sx={{
                        width: '100%',
                        height: 6,
                        bgcolor: 'var(--surface-3)',
                        borderRadius: 'var(--radius-lg, 12px)',
                        overflow: 'hidden',
                      }}
                    >
                      <Box
                        sx={{
                          width: `${safeProgress}%`,
                          height: '100%',
                          bgcolor: bgColor,
                          ...(customGradient
                            ? { background: customGradient, bgcolor: 'unset' }
                            : {}),
                          transition: 'width var(--duration-slow) ease',
                        }}
                      />
                    </Box>
                  </Box>
                )}
              </>
            )}
          </Box>
          {icon && (
            <Box
              sx={{
                width: currentSize.iconSize,
                height: currentSize.iconSize,
                borderRadius: 'var(--radius-md, 8px)',
                ...(customGradient
                  ? {
                      background: customGradient,
                      color: 'common.white',
                    }
                  : semanticTileSx(color, 0.14)),
                display: 'flex',
                alignItems: 'center',
                justifyContent: 'center',
              }}
            >
              {icon}
            </Box>
          )}
        </Box>
        {trend && trend.length > 0 && !loading && (
          <Box sx={{ mt: 2, height: 40 }}>
            <MiniTrendChart
              data={trend}
              color={bgColor}
            />
          </Box>
        )}
      </CardContent>
    </Card>
  );
};
