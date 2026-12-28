import React from 'react';
import { Box, Typography, useTheme } from '@mui/material';
import { designTokens } from '@topems/tokens';
import { alpha } from '@mui/material/styles';

interface CustomTooltipProps {
  active?: boolean;
  payload?: Array<{
    name: string;
    value: number | string;
    color: string;
    dataKey: string;
  }>;
  label?: string;
  formatter?: (value: number | string, name: string) => [string, string];
}

export const CustomTooltip: React.FC<CustomTooltipProps> = ({
  active,
  payload,
  label,
  formatter,
}) => {
  const theme = useTheme();
  if (!active || !payload || payload.length === 0) return null;

  // 全部改走 palette：图表浮层在暗色下要与页面底色一致，
  // 原先 isDark 分支写死亮色灰阶常量，暗色里浮层和文字几乎同色。
  const bgColor = alpha(theme.palette.background.paper, 0.95);
  const borderColor = theme.palette.divider;
  const labelColor = theme.palette.text.secondary;
  const labelBorder = theme.palette.divider;
  const nameColor = theme.palette.text.secondary;
  const valueColor = theme.palette.text.primary;

  return (
    <Box
      sx={{
        backgroundColor: bgColor,
        backdropFilter: 'blur(4px)',
        border: `1px solid ${borderColor}`,
        borderRadius: 'var(--radius-lg, 12px)',
        boxShadow: 'var(--elevation-tooltip)',
        px: 4,
        py: 3,
        minWidth: 140,
      }}
    >
      {label && (
        <Typography
          sx={{
            fontSize: designTokens.typography.fontSize.scale['0.75rem'],
            fontWeight: 500,
            color: labelColor,
            mb: 2,
            pb: 2,
            borderBottom: `1px solid ${labelBorder}`,
          }}
        >
          {label}
        </Typography>
      )}
      <Box sx={{ display: 'flex', flexDirection: 'column', gap: 1.5 }}>
        {payload.map((entry, index) => {
          const [displayValue, displayName] = formatter
            ? formatter(entry.value, entry.name)
            : [
                typeof entry.value === 'number' ? entry.value.toLocaleString() : entry.value,
                entry.name,
              ];

          return (
            <Box
              key={index}
              sx={{
                display: 'flex',
                alignItems: 'center',
                justifyContent: 'space-between',
                gap: 4,
              }}
            >
              <Box sx={{ display: 'flex', alignItems: 'center', gap: 2 }}>
                <Box
                  sx={{
                    width: 10,
                    height: 10,
                    borderRadius: '50%',
                    backgroundColor: entry.color,
                  }}
                />
                <Typography
                  sx={{
                    fontSize: designTokens.typography.fontSize.scale['0.875rem'],
                    color: nameColor,
                  }}
                >
                  {displayName}
                </Typography>
              </Box>
              <Typography
                sx={{
                  fontSize: designTokens.typography.fontSize.scale['0.875rem'],
                  fontWeight: 600,
                  color: valueColor,
                }}
              >
                {displayValue}
              </Typography>
            </Box>
          );
        })}
      </Box>
    </Box>
  );
};

// Percentage formatter
export const formatPercent = (value: number): string => {
  return `${value.toFixed(1)}%`;
};

// Currency formatter (CNY)
export const formatCurrency = (value: number): string => {
  return `¥${value.toLocaleString()}`;
};

// Number with unit formatter

export default CustomTooltip;
