import React, { useState } from 'react';
import {
  Box,
  TextField,
  MenuItem,
  FormControl,
  InputLabel,
  Select,
  Chip,
  IconButton,
  Button,
  Typography,
  Paper,
} from '@mui/material';
import i18n from '@/i18n';
import { Filter, RefreshCw, ChevronDown } from 'lucide-react';
import type { FilterConfig } from '@/api/bi';

interface FilterBarProps {
  filters: FilterConfig[];
  values: Record<string, unknown>;
  onChange: (values: Record<string, unknown>) => void;
  onReset?: () => void;
  onApply?: () => void;
}

export const FilterBar: React.FC<FilterBarProps> = ({
  filters,
  values,
  onChange,
  onReset,
  onApply,
}) => {
  const [expanded, setExpanded] = useState(true);

  const handleFilterChange = (id: string, value: unknown) => {
    onChange({ ...values, [id]: value });
  };

  const handleReset = () => {
    const resetValues: Record<string, unknown> = {};
    filters.forEach((f) => {
      resetValues[f.id] = f.default_value ?? '';
    });
    onChange(resetValues);
    onReset?.();
  };

  const renderFilter = (filter: FilterConfig) => {
    const value = values[filter.id] ?? '';

    switch (filter.type) {
      case 'select':
        return (
          <FormControl
            key={filter.id}
            size='small'
            sx={{ minWidth: 180 }}
          >
            <InputLabel>{filter.label}</InputLabel>
            <Select
              value={value as string}
              label={filter.label}
              onChange={(e) => handleFilterChange(filter.id, e.target.value)}
            >
              <MenuItem value=''>
                <em>{i18n.t('shared.filter_bar.k0')}</em>
              </MenuItem>
              {filter.options?.map((opt) => (
                <MenuItem
                  key={String(opt.value)}
                  value={opt.value}
                >
                  {opt.label}
                </MenuItem>
              ))}
            </Select>
          </FormControl>
        );

      case 'date':
      case 'date_range':
      case 'number':
      case 'input':
      default:
        return (
          <TextField
            key={filter.id}
            label={filter.label}
            size='small'
            value={value as string}
            onChange={(e) => handleFilterChange(filter.id, e.target.value)}
            placeholder={filter.placeholder}
            type={filter.type === 'number' ? 'number' : 'text'}
            sx={{ minWidth: 180 }}
          />
        );
    }
  };

  const activeFilters = filters.filter(
    (f) => values[f.id] !== undefined && values[f.id] !== '' && values[f.id] !== null
  );

  return (
    <Paper
      elevation={0}
      sx={{
        p: 2,
        mb: 3,
        border: '1px solid',
        borderColor: 'divider',
        borderRadius: 'var(--radius-lg, 12px)',
      }}
    >
      <Box
        sx={{
          display: 'flex',
          alignItems: 'center',
          justifyContent: 'space-between',
          mb: expanded ? 2 : 0,
        }}
      >
        <Box sx={{ display: 'flex', alignItems: 'center', gap: 2 }}>
          <Filter
            size={18}
            color='text.secondary'
          />
          <Typography
            variant='subtitle2'
            sx={{ fontWeight: 600 }}
          >
            {i18n.t('components.filter_bar.k0')}
          </Typography>
          {activeFilters.length > 0 && (
            <Chip
              label={`${activeFilters.length}${i18n.t('components.filter_bar.k0')}`}
              size='small'
              color='primary'
              variant='outlined'
            />
          )}
        </Box>
        <Box sx={{ display: 'flex', alignItems: 'center', gap: 1 }}>
          <Button
            size='small'
            startIcon={<RefreshCw size={16} />}
            onClick={handleReset}
          >
            {i18n.t('components.filter_bar.k1')}
          </Button>
          {onApply && (
            <Button
              size='small'
              variant='contained'
              onClick={onApply}
            >
              {i18n.t('components.filter_bar.k2')}
            </Button>
          )}
          <IconButton
            size='small'
            onClick={() => setExpanded(!expanded)}
            aria-label={i18n.t('shared.filter_bar.k1')}
          >
            <ChevronDown
              size={18}
              style={{
                transform: expanded ? 'rotate(180deg)' : 'rotate(0deg)',
                transition: 'transform var(--duration-slow)',
              }}
            />
          </IconButton>
        </Box>
      </Box>

      {expanded && (
        <Box
          sx={{
            display: 'flex',
            flexDirection: 'row',
            gap: 2,
            alignItems: 'center',
            flexWrap: 'wrap',
          }}
        >
          {filters.map(renderFilter)}
        </Box>
      )}
    </Paper>
  );
};

export default FilterBar;
