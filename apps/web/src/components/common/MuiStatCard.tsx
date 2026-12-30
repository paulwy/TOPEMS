/**
 * 统一的统计卡片组件库
 * 提供 StatCard、StatCardGroup 等统计展示组件
 * 支持丰富的交互和动画效果
 */
import React from 'react';
import { Box, Typography, Card, CardContent, Tooltip, useTheme } from '@mui/material';
import { SkeletonLine, SkeletonStatValue } from './SkeletonPrimitives';
import { TrendingUp, TrendingDown, Minus } from 'lucide-react';
import { designTokens, LINE_HEIGHT } from '@topems/tokens';

// ============ 类型定义 ============

export interface StatCardProps {
  // 基本信息
  title: string;
  value: string | number;
  unit?: string;

  // 变化趋势
  change?: number;
  changeLabel?: string;
  changeDirection?: 'up' | 'down' | 'neutral';

  // 样式
  icon?: React.ReactNode;
  color?: 'primary' | 'secondary' | 'success' | 'warning' | 'error' | 'info';
  gradient?: boolean;
  customGradient?: string;

  // 交互
  onClick?: () => void;
  tooltip?: string;

  // 状态
  loading?: boolean;

  // 子内容
  children?: React.ReactNode;
}

export interface StatCardGroupProps {
  stats: Omit<StatCardProps, ''>[];
  loading?: boolean;
  columns?: number;
}

// ============ StatCard 组件 ============

export const StatCard: React.FC<StatCardProps> = ({
  title,
  value,
  unit,
  change,
  changeLabel,
  changeDirection,
  icon,
  color = 'primary',
  gradient = false,
  customGradient,
  onClick,
  tooltip,
  loading,
  children,
}) => {
  const theme = useTheme();

  // 颜色映射
  const colorMap: Record<string, { main: string; light: string; dark: string }> = {
    primary: { main: 'primary.main', light: 'primary.light', dark: 'primary.dark' },
    secondary: { main: 'secondary.main', light: 'secondary.light', dark: 'secondary.dark' },
    success: { main: 'success.dark', light: 'success.400', dark: 'success.dark' },
    warning: { main: 'warning.main', light: 'warning.light', dark: 'warning.dark' },
    error: { main: 'error.main', light: 'error.light', dark: 'error.dark' },
    info: {
      main: 'info.main',
      light: designTokens.colors.cyan[400],
      dark: designTokens.colors.cyan[600],
    },
  };

  const colors = colorMap[color];

  // 趋势方向
  const trend =
    changeDirection || (change && change > 0 ? 'up' : change && change < 0 ? 'down' : 'neutral');

  // 趋势图标
  const TrendIcon = trend === 'up' ? TrendingUp : trend === 'down' ? TrendingDown : Minus;

  // 趋势颜色
  const trendColor =
    trend === 'up'
      ? theme.palette.success.main
      : trend === 'down'
        ? theme.palette.error.main
        : theme.palette.text.secondary;

  const content = (
    <Card
      sx={{
        borderRadius: 'var(--radius-md, 8px)',
        cursor: onClick ? 'pointer' : 'default',
        transition: 'all var(--duration-normal) ease-in-out',
        overflow: 'hidden',
        position: 'relative',
        '&:hover': onClick
          ? {
              transform: 'translateY(-2px)',
              boxShadow: 'var(--elevation-card-hover)',
            }
          : {},
        ...(gradient && {
          background:
            customGradient || `linear-gradient(135deg, ${colors.main} 0%, ${colors.dark} 100%)`,
          color: 'common.white',
        }),
      }}
      onClick={onClick}
    >
      {gradient && (
        <Box
          sx={{
            position: 'absolute',
            top: -50,
            right: -50,
            width: 150,
            height: 150,
            borderRadius: '50%',
            background: 'action.disabledBackground',
          }}
        />
      )}

      <CardContent sx={{ p: 3 }}>
        <Box
          sx={{
            display: 'flex',
            alignItems: 'flex-start',
            justifyContent: 'space-between',
          }}
        >
          <Box sx={{ flex: 1, minWidth: 0 }}>
            {/* 标题 */}
            <Typography
              variant='body2'
              sx={{
                color: gradient ? 'glass.topLight' : 'text.secondary',
                mb: 1,
                fontWeight: 500,
                whiteSpace: 'nowrap',
                overflow: 'hidden',
                textOverflow: 'ellipsis',
              }}
            >
              {title}
            </Typography>

            {/* 数值 */}
            {loading ? (
              <>
                <SkeletonStatValue
                  width={100}
                  height={40}
                />
                <SkeletonLine
                  width={60}
                  height={20}
                  sx={{ mt: 0.5 }}
                />
              </>
            ) : (
              <>
                <Box
                  sx={{
                    display: 'flex',
                    alignItems: 'baseline',
                    gap: 0.5,
                    whiteSpace: 'nowrap',
                  }}
                >
                  <Typography
                    variant='h4'
                    sx={{
                      fontWeight: 700,
                      color: gradient ? 'var(--color-primary-foreground)' : 'text.primary',
                      lineHeight: LINE_HEIGHT.tight,
                      whiteSpace: 'nowrap',
                    }}
                  >
                    {typeof value === 'number' ? value.toLocaleString() : value || '–'}
                  </Typography>
                  {unit && (
                    <Typography
                      variant='body2'
                      sx={{
                        color: gradient ? 'glass.topLight' : 'text.secondary',
                      }}
                    >
                      {unit}
                    </Typography>
                  )}
                </Box>

                {/* 变化趋势 */}
                {change !== undefined && (
                  <Box
                    sx={{
                      display: 'flex',
                      alignItems: 'center',
                      gap: 0.5,
                      mt: 1,
                    }}
                  >
                    <TrendIcon style={{ width: 14, height: 14, color: trendColor }} />
                    <Typography
                      variant='caption'
                      sx={{
                        color: gradient ? designTokens.colors.cyber.metal.topLight : trendColor,
                        fontWeight: 500,
                      }}
                    >
                      {change > 0 ? '+' : ''}
                      {change}%{changeLabel && ` ${changeLabel}`}
                    </Typography>
                  </Box>
                )}
              </>
            )}
          </Box>

          {/* 图标 */}
          {icon && (
            <Box
              sx={{
                width: 48,
                height: 48,
                flexShrink: 0,
                borderRadius: 'var(--radius-md, 8px)',
                display: 'flex',
                alignItems: 'center',
                justifyContent: 'center',
                bgcolor: gradient
                  ? 'glass.topLight'
                  : customGradient
                    ? undefined
                    : `${colors.main}15`,
                color: gradient ? 'var(--color-primary-foreground)' : colors.main,
                ...(customGradient &&
                  !gradient && {
                    background: customGradient,
                    color: 'common.white',
                  }),
              }}
            >
              {icon}
            </Box>
          )}
        </Box>

        {/* 子内容 */}
        {children && <Box sx={{ mt: 2 }}>{children}</Box>}
      </CardContent>
    </Card>
  );

  // 包装 Tooltip
  if (tooltip) {
    return (
      <Tooltip
        title={tooltip}
        placement='top'
      >
        {content}
      </Tooltip>
    );
  }

  return content;
};

// ============ StatCardGroup 组件 ============

export const StatCardGroup: React.FC<StatCardGroupProps> = ({ stats, loading, columns = 4 }) => {
  return (
    <Box
      sx={{
        display: 'grid',
        gridTemplateColumns: {
          xs: 'repeat(1, 1fr)',
          sm: 'repeat(2, 1fr)',
          md: `repeat(${Math.min(columns, 4)}, 1fr)`,
        },
        gap: 2,
      }}
    >
      {stats.map((stat, index) => (
        <StatCard
          key={stat.title + index}
          {...stat}
          loading={loading}
        />
      ))}
    </Box>
  );
};

export default StatCard;
