import React from 'react';
import { Box, Typography } from '@mui/material';
import { SkeletonBlock } from './SkeletonPrimitives';
import type { SxProps, Theme } from '@mui/material/styles';

export interface TabPanelProps {
  children?: React.ReactNode;
  index: number;
  value: number;
  loading?: boolean;
  emptyMessage?: string;

  // TOPEMS 设计系统
  sx?: SxProps<Theme>;
}

export const TabPanel: React.FC<TabPanelProps> = ({
  children,
  value,
  index,
  loading,
  emptyMessage,
  sx,
}) => {
  if (value !== index) return null;

  return (
    <Box
      role='tabpanel'
      id={`tabpanel-${index}`}
      aria-labelledby={`tab-${index}`}
      sx={{
        pt: 3,
        ...sx,
      }}
    >
      {loading ? (
        <Box sx={{ display: 'flex', flexDirection: 'column', gap: 2, py: 4 }}>
          <SkeletonBlock
            height={40}
            width='60%'
          />
          <SkeletonBlock height={200} />
          <SkeletonBlock
            height={40}
            width='40%'
          />
          <SkeletonBlock height={200} />
        </Box>
      ) : (
        children ||
        (emptyMessage ? (
          <Typography
            color='text.secondary'
            sx={{ py: 4, textAlign: 'center' }}
          >
            {emptyMessage}
          </Typography>
        ) : null)
      )}
    </Box>
  );
};

export default TabPanel;
