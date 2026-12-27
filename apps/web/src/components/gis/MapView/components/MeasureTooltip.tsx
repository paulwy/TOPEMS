import React from 'react';
import { Paper } from '@mui/material';
import { designTokens } from '@topems/tokens';

const MeasureTooltip: React.FC<{
  position: [number, number];
  content: string;
}> = ({ position, content }) => {
  return (
    <Paper
      sx={{
        position: 'absolute',
        backgroundColor: 'text.primary',
        color: 'common.white',
        fontSize: designTokens.typography.fontSize.scale['0.75rem'],
        padding: `${designTokens.spacing.xs} ${designTokens.spacing.sm}px`,
        borderRadius: 'var(--radius-sm, 4px)',
        boxShadow: 'var(--elevation-tooltip)',
        pointerEvents: 'none',
        zIndex: (theme) => theme.zIndex.overlay,
        left: position[1] + 10,
        top: position[0] - 20,
        transform: 'translateX(-50%)',
      }}
    >
      {content}
    </Paper>
  );
};

export default MeasureTooltip;
