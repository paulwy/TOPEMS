import React, { useEffect, useState, useRef } from 'react';
import styles from './MetricCard.module.css';
import { TrendingUp, TrendingDown, Minus, Activity } from 'lucide-react';
import type { LucideIcon } from 'lucide-react';
import { Box, Typography, useTheme } from '@mui/material';
import { useCountUp, countUpEasings } from '@/hooks/useCountUp';
import { designTokens } from '@topems/tokens';
import i18n from '@/i18n';

interface SparklineProps {
  data: number[];
  color?: string;
  width?: number;
  height?: number;
  strokeWidth?: number;
  isAnimated?: boolean;
}

const Sparkline: React.FC<SparklineProps> = ({
  data,
  color = 'primary.main',
  width = 80,
  height = 32,
  strokeWidth = 2,
  isAnimated = false,
}) => {
  if (!data || data.length < 2) return null;

  const min = Math.min(...data);
  const max = Math.max(...data);
  const range = max - min || 1;

  const points = data.map((value, index) => {
    const x = (index / (data.length - 1)) * width;
    const y = height - ((value - min) / range) * (height - strokeWidth * 2) - strokeWidth;
    return `${x},${y}`;
  });

  const pathD = `M ${points.join(' L ')}`;
  const areaD = `${pathD} L ${width},${height} L 0,${height} Z`;

  const pathLength = data.reduce((acc, _, i) => {
    if (i === 0) return 0;
    const prev = points[i - 1].split(',').map(Number);
    const curr = points[i].split(',').map(Number);
    return acc + Math.sqrt(Math.pow(curr[0] - prev[0], 2) + Math.pow(curr[1] - prev[1], 2));
  }, 0);

  return (
    <svg
      width={width}
      height={height}
      className={styles.il1}
    >
      <defs>
        <linearGradient
          id={`gradient-${color.replace('#', '')}`}
          x1='0%'
          y1='0%'
          x2='0%'
          y2='100%'
        >
          <stop
            offset='0%'
            stopColor={color}
            stopOpacity='0.3'
          />
          <stop
            offset='100%'
            stopColor={color}
            stopOpacity='0'
          />
        </linearGradient>
      </defs>
      <path
        d={areaD}
        fill={`url(#gradient-${color.replace('#', '')})`}
      />
      <path
        d={pathD}
        fill='none'
        stroke={color}
        strokeWidth={strokeWidth}
        strokeLinecap='round'
        strokeLinejoin='round'
        style={
          isAnimated
            ? {
                strokeDasharray: pathLength,
                strokeDashoffset: pathLength,
                animation: 'drawLine 1s ease-out forwards',
              }
            : {}
        }
      />
      <circle
        cx={width}
        cy={parseFloat(points[points.length - 1].split(',')[1])}
        r={isAnimated ? 0 : 3}
        fill={color}
        style={
          isAnimated
            ? {
                animation: 'pulseDot 0.5s ease-out 0.8s forwards',
              }
            : {}
        }
      />
      <style>{`
        @keyframes drawLine {
          to { stroke-dashoffset: 0; }
        }
        @keyframes pulseDot {
          0% { r: 0; opacity: 0; }
          50% { r: 5; opacity: 1; }
          100% { r: 3; opacity: 1; }
        }
      `}</style>
    </svg>
  );
};

interface MetricCardProps {
  title: string;
  value: string | number;
  subtitle?: string;
  unit?: string;
  suffix?: string;
  change?: number;
  icon?: LucideIcon | React.ReactNode;
  color?: string;
  gradient?: [string, string];
  trend?: 'up' | 'down' | 'stable' | 'neutral' | null;
  sparklineData?: number[];
  animate?: boolean;
}

const colorMap: Record<string, { bg: string; gradient: string }> = {
  green: {
    bg: 'success.main',
    gradient: `linear-gradient(135deg, ${designTokens.colors.success.main}, ${designTokens.colors.success.dark})`,
  },
  purple: {
    bg: 'secondary.main',
    gradient: `linear-gradient(135deg, ${designTokens.colors.secondary.main}, ${designTokens.colors.secondary.dark})`,
  },
  blue: {
    bg: 'primary.main',
    gradient: `linear-gradient(135deg, ${designTokens.colors.primary.main}, ${designTokens.colors.primary.dark})`,
  },
  orange: {
    bg: 'warning.main',
    gradient: `linear-gradient(135deg, ${designTokens.colors.warning.main}, ${designTokens.colors.warning.dark})`,
  },
  red: {
    bg: designTokens.colors.error.main,
    gradient: `linear-gradient(135deg, ${designTokens.colors.error.main}, ${designTokens.colors.error.dark})`,
  },
  cyan: {
    bg: `${designTokens.colors.cyan['500']}`,
    gradient: `linear-gradient(135deg, ${designTokens.colors.cyan['500']}, ${designTokens.colors.cyan['600']})`,
  },
};

export const MetricCard: React.FC<MetricCardProps> = ({
  title,
  value,
  subtitle,
  unit = '',
  suffix,
  change,
  icon,
  color = 'blue',
  gradient,
  trend,
  sparklineData,
  animate = true,
}) => {
  const theme = useTheme();
  const [isHovered, setIsHovered] = useState(false);
  const [isVisible, setIsVisible] = useState(false);
  const cardRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    const observer = new IntersectionObserver(
      ([entry]) => {
        if (entry.isIntersecting) {
          setIsVisible(true);
          observer.disconnect();
        }
      },
      { threshold: 0.1 }
    );

    if (cardRef.current) {
      observer.observe(cardRef.current);
    }

    return () => observer.disconnect();
  }, []);

  // 数字滚动 — 使用 useCountUp hook（可见时启动）
  const numericValue = typeof value === 'number' ? value : 0;
  const { displayValue: animatedDisplay } = useCountUp(numericValue, {
    duration: 1200,
    enabled: animate && typeof value === 'number' && isVisible,
    easing: countUpEasings.easeOutQuart,
  });

  const displayValue =
    animate && typeof value === 'number'
      ? isVisible
        ? animatedDisplay.toLocaleString()
        : '0'
      : value;

  const computedTrend = trend ?? (change !== undefined ? (change >= 0 ? 'up' : 'down') : null);

  const getTrendIcon = () => {
    if (!computedTrend || computedTrend === 'neutral' || computedTrend === 'stable') {
      return (
        <Minus
          size={16}
          color='var(--text-tertiary)'
        />
      );
    }
    return computedTrend === 'up' ? (
      <TrendingUp
        size={16}
        color='success.main'
      />
    ) : (
      <TrendingDown
        size={16}
        color='error.main'
      />
    );
  };

  const getTrendColor = () => {
    // 涨跌是"小字正文"，不能直接用 main（亮色主色在白底只有 2.2:1）；
    // .700 在亮色是深色、在暗色反相后是浅色，两种模式都可读。
    if (!computedTrend || computedTrend === 'neutral' || computedTrend === 'stable')
      return 'text.secondary';
    return computedTrend === 'up' ? 'success.700' : 'error.700';
  };

  const renderIcon = () => {
    if (!icon) {
      return (
        <Activity
          size={24}
          color='var(--color-primary-foreground)'
        />
      );
    }
    if (React.isValidElement(icon)) {
      return React.cloneElement(icon as React.ReactElement<{ size?: number; color?: string }>, {
        size: 24,
        color: theme.palette.common.white,
      });
    }
    const IconComponent = icon as LucideIcon;
    return (
      <IconComponent
        size={24}
        color='var(--color-primary-foreground)'
      />
    );
  };

  const getIconGradient = () => {
    if (gradient) {
      return `linear-gradient(135deg, ${gradient[0]}, ${gradient[1]})`;
    }
    const colorInfo = colorMap[color];
    return colorInfo ? colorInfo.gradient : colorMap.blue.gradient;
  };

  const getSparklineColor = () => {
    if (!computedTrend || computedTrend === 'neutral' || computedTrend === 'stable')
      return `${designTokens.colors.grey['500']}`;
    return computedTrend === 'up' ? 'success.main' : 'error.main';
  };

  return (
    <Box
      ref={cardRef}
      className='bi-metric-card'
      sx={{
        position: 'relative',
        backgroundColor: 'background.paper',
        borderRadius: 'var(--radius-lg, 12px)',
        padding: 3,
        border: '1px solid',
        borderColor: 'divider',
        overflow: 'hidden',
        transition: 'all 0.4s cubic-bezier(0.175, 0.885, 0.32, 1.275)',
        boxShadow: isHovered
          ? `0 20px 50px ${designTokens.colors.action.selected}, 0 0 0 1px ${designTokens.colors.cyber.grid.line}`
          : `0 1px 3px ${designTokens.colors.action.hover}`,
        transform: isHovered ? 'scale(1.03) translateY(-4px)' : 'scale(1) translateY(0)',
        opacity: isVisible ? 1 : 0,
        animation: isVisible ? 'fadeInUp 0.6s ease-out forwards' : 'none',
      }}
      onMouseEnter={() => setIsHovered(true)}
      onMouseLeave={() => setIsHovered(false)}
    >
      <Box
        sx={{
          position: 'absolute',
          top: -64,
          right: -64,
          width: 128,
          height: 128,
          opacity: isHovered ? 0.15 : 0.05,
          transition: 'opacity var(--duration-slow) ease-out',
        }}
      >
        <Box
          sx={{
            width: '100%',
            height: '100%',
            background: getIconGradient(),
            borderRadius: '50%',
            filter: 'blur(40px)',
          }}
        />
      </Box>

      <Box
        sx={{
          position: 'absolute',
          inset: 0,
          background: `linear-gradient(135deg, ${designTokens.colors.primary[50]} 0%, transparent 50%)`,
          opacity: isHovered ? 1 : 0,
          transition: 'opacity var(--duration-slow)',
        }}
      />

      <Box
        sx={{
          position: 'absolute',
          top: 0,
          left: 0,
          right: 0,
          height: 3,
          background: getIconGradient(),
          transform: isHovered ? 'scaleX(1)' : 'scaleX(0)',
          transformOrigin: 'left',
          transition: 'transform 0.4s cubic-bezier(0.175, 0.885, 0.32, 1.275)',
        }}
      />

      <Box sx={{ position: 'relative', zIndex: (theme) => theme.zIndex.contentLayer }}>
        <Box
          sx={{
            display: 'flex',
            alignItems: 'flex-start',
            justifyContent: 'space-between',
            marginBottom: 2,
          }}
        >
          <Box sx={{ flex: 1 }}>
            <Typography
              variant='body2'
              sx={{
                color: 'text.secondary',
                fontWeight: 500,
                marginBottom: 0.5,
                letterSpacing: '0.05em',
                fontSize: designTokens.typography.fontSize.xs,
                textTransform: 'uppercase',
              }}
            >
              {title}
            </Typography>
            <Box sx={{ display: 'flex', alignItems: 'baseline', gap: 1 }}>
              <Typography
                variant='h3'
                sx={{
                  fontWeight: 800,
                  color: 'text.primary',
                  fontSize: designTokens.typography.fontSize.scale['2rem'],
                  lineHeight: 1.2,
                }}
              >
                {displayValue}
              </Typography>
              {unit && (
                <Typography
                  variant='body1'
                  sx={{
                    color: 'text.secondary',
                    fontWeight: 600,
                    fontSize: designTokens.typography.fontSize.base,
                  }}
                >
                  {unit}
                </Typography>
              )}
              {suffix && (
                <Typography
                  variant='body2'
                  sx={{
                    color: 'text.secondary',
                    fontSize: designTokens.typography.fontSize.sm,
                  }}
                >
                  {suffix}
                </Typography>
              )}
            </Box>
            {subtitle && (
              <Typography
                variant='caption'
                sx={{ color: 'text.secondary', marginTop: 0.5, display: 'block' }}
              >
                {subtitle}
              </Typography>
            )}
          </Box>

          <Box
            sx={{
              width: 52,
              height: 52,
              borderRadius: 'var(--radius-md, 8px)',
              display: 'flex',
              alignItems: 'center',
              justifyContent: 'center',
              boxShadow: isHovered
                ? `0 8px 25px ${designTokens.colors.action.selected}`
                : `0 4px 15px ${designTokens.colors.action.selected}`,
              transition: 'all var(--duration-slow) cubic-bezier(0.175, 0.885, 0.32, 1.275)',
              transform: isHovered ? 'scale(1.15) rotate(5deg)' : 'scale(1) rotate(0deg)',
            }}
          >
            <Box
              sx={{
                width: '100%',
                height: '100%',
                borderRadius: 'var(--radius-md, 8px)',
                display: 'flex',
                alignItems: 'center',
                justifyContent: 'center',
                background: getIconGradient(),
                transition: 'box-shadow var(--duration-slow)',
                boxShadow: isHovered
                  ? `inset 0 2px 4px ${designTokens.colors.cyber.glass.divider}`
                  : 'none',
              }}
            >
              {renderIcon()}
            </Box>
          </Box>
        </Box>

        <Box
          sx={{
            display: 'flex',
            alignItems: 'center',
            justifyContent: 'space-between',
          }}
        >
          <Box sx={{ display: 'flex', alignItems: 'center', gap: 1.5 }}>
            <Box
              sx={{
                width: 28,
                height: 28,
                borderRadius: '50%',
                display: 'flex',
                alignItems: 'center',
                justifyContent: 'center',
                backgroundColor:
                  computedTrend === 'up'
                    ? 'success.100'
                    : computedTrend === 'down'
                      ? 'error.100'
                      : 'grey.100',
                transition: 'all var(--duration-slow)',
                transform: isHovered ? 'scale(1.1)' : 'scale(1)',
              }}
            >
              {getTrendIcon()}
            </Box>
            <Box>
              <Typography
                variant='body2'
                sx={{
                  fontWeight: 700,
                  color: getTrendColor(),
                  fontSize: designTokens.typography.fontSize.sm,
                }}
              >
                {change !== undefined ? `${change > 0 ? '+' : ''}${change}%` : '——'}
              </Typography>
              {(computedTrend && computedTrend !== 'neutral' && computedTrend !== 'stable') ||
              change !== undefined ? (
                <Typography
                  variant='caption'
                  sx={{
                    color: 'text.secondary',
                    fontSize: designTokens.typography.fontSize.scale['0.7rem'],
                  }}
                >
                  {i18n.t('components.metric_card.vs_last_period')}
                </Typography>
              ) : null}
            </Box>
          </Box>

          {sparklineData && sparklineData.length > 0 && (
            <Box
              sx={{
                transition: 'transform 0.4s cubic-bezier(0.175, 0.885, 0.32, 1.275)',
                transform: isHovered ? 'scale(1.15)' : 'scale(1)',
              }}
            >
              <Sparkline
                data={sparklineData}
                color={getSparklineColor()}
                width={85}
                height={34}
                isAnimated={isVisible}
              />
            </Box>
          )}
        </Box>
      </Box>

      <style>{`
        @keyframes fadeInUp {
          from {
            opacity: 0;
            transform: translateY(20px);
          }
          to {
            opacity: 1;
            transform: translateY(0);
          }
        }
      `}</style>
    </Box>
  );
};

export default MetricCard;
