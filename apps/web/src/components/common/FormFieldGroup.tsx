import React from 'react';
import { Box, Typography, IconButton, Tooltip } from '@mui/material';
import type { SxProps, Theme } from '@mui/material/styles';
import { ChevronDown, Info } from 'lucide-react';
import i18n from '@/i18n';

interface FormFieldGroupProps {
  title: string;
  description?: string;
  tooltip?: string;
  children: React.ReactNode;
  collapsible?: boolean;
  defaultExpanded?: boolean;
  columns?: number;
  gap?: number;
  required?: boolean;
  sx?: SxProps<Theme>;
}

const FormFieldGroup: React.FC<FormFieldGroupProps> = ({
  title,
  description,
  tooltip,
  children,
  collapsible = false,
  defaultExpanded = true,
  columns,
  gap = 2,
  required,
  sx,
}) => {
  const [expanded, setExpanded] = React.useState(defaultExpanded);

  return (
    <Box
      component='fieldset'
      sx={{
        border: '1px solid',
        borderColor: 'divider',
        borderRadius: 'var(--radius-lg, 12px)',
        p: 0,
        m: 0,
        overflow: 'hidden',
        ...sx,
      }}
    >
      <Box
        component='legend'
        sx={{
          display: 'flex',
          alignItems: 'center',
          gap: 1,
          px: 2,
          py: 1.5,
          bgcolor: 'var(--surface-2)',
          borderBottom: expanded ? 1 : 0,
          borderColor: 'divider',
          width: '100%',
        }}
      >
        {required && (
          <Typography
            component='span'
            color='error'
            sx={{ fontWeight: 700 }}
          >
            *
          </Typography>
        )}
        <Typography
          variant='subtitle2'
          sx={{ fontWeight: 600, flex: 1 }}
        >
          {title}
        </Typography>
        {description && (
          <Typography
            variant='caption'
            color='text.secondary'
            sx={{ display: { xs: 'none', sm: 'block' } }}
          >
            {description}
          </Typography>
        )}
        {tooltip && (
          <Tooltip title={tooltip}>
            <IconButton
              size='small'
              aria-label={i18n.t('shared.form_field_group.k0')}
            >
              <Info size={16} />
            </IconButton>
          </Tooltip>
        )}
        {collapsible && (
          <IconButton
            size='small'
            onClick={() => setExpanded(!expanded)}
            aria-label={i18n.t('shared.form_field_group.k1')}
          >
            <ChevronDown
              size={16}
              style={{
                transform: expanded ? 'rotate(0deg)' : 'rotate(-90deg)',
                transition: 'transform var(--duration-normal)',
              }}
            />
          </IconButton>
        )}
      </Box>
      <Box
        sx={{
          px: 2,
          py: 2,
          display: columns ? 'grid' : 'flex',
          flexDirection: columns ? undefined : 'column',
          gridTemplateColumns: columns ? `repeat(${columns}, 1fr)` : undefined,
          gap,
          ...(collapsible ? { display: expanded ? (columns ? 'grid' : 'flex') : 'none' } : {}),
        }}
      >
        {children}
      </Box>
    </Box>
  );
};

export default FormFieldGroup;
