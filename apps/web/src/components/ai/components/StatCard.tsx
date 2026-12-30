import { designTokens } from '@topems/tokens';
import React from 'react';
import { Paper, Box, Typography, Chip } from '@mui/material';
import type { StatCardData } from '../hooks/UseAiDashboard';

export const StatCard: React.FC<StatCardData> = ({
  title,
  value,
  icon,
  change,
  changeLabel,
  color,
  onClick,
}) => {
  const isPositive = change >= 0;

  const colorMap = {
    primary: { bg: 'primary.50', text: 'primary.main', border: 'primary.main' },
    info: { bg: 'info.50', text: 'info.main', border: 'info.main' },
    success: { bg: 'success.50', text: 'success.main', border: 'success.main' },
    warning: { bg: 'warning.50', text: 'warning.main', border: 'warning.main' },
    secondary: { bg: 'secondary.50', text: 'secondary.main', border: 'secondary.main' },
  };

  const colors = colorMap[color];

  return (
    <Paper
      sx={{
        p: 3,
        borderRadius: 'var(--radius-md, 8px)',
        cursor: onClick ? 'pointer' : 'default',
        transition: 'all var(--duration-normal)',
        '&:hover': onClick
          ? { boxShadow: 'var(--elevation-card-hover)', borderColor: colors.border }
          : {},
        border: 1,
        borderColor: 'divider',
      }}
      onClick={onClick}
    >
      <Box
        sx={{ display: 'flex', alignItems: 'flex-start', justifyContent: 'space-between', mb: 2 }}
      >
        <Box
          sx={{
            width: 44,
            height: 44,
            borderRadius: 'var(--radius-md, 8px)',
            bgcolor: colors.bg,
            display: 'flex',
            alignItems: 'center',
            justifyContent: 'center',
            color: colors.text,
          }}
        >
          {icon as React.ReactNode}
        </Box>
        <Chip
          label={`${isPositive ? '+' : ''}${change}%`}
          size='small'
          color={isPositive ? 'success' : 'error'}
          sx={{ fontSize: 'var(--type-xs)' }}
        />
      </Box>
      <Typography
        variant='h4'
        sx={{ fontWeight: 700, mb: 0.5 }}
      >
        {value}
      </Typography>
      <Typography
        variant='body2'
        color='text.secondary'
      >
        {title}
      </Typography>
      <Typography
        variant='caption'
        color='text.disabled'
        sx={{ mt: 0.5, display: 'block' }}
      >
        {changeLabel}
      </Typography>
    </Paper>
  );
};
