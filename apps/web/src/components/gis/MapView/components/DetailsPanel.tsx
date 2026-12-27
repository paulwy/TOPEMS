import React from 'react';
import { Box as MuiBox, Typography, Paper, IconButton, Chip } from '@mui/material';
import { X } from 'lucide-react';
import type { DevicePoint, StorageLocation } from '../../../../api/gis';
import { designTokens } from '@/theme/tokens';
import i18n from '@/i18n';

const ct = designTokens.colors;

interface DetailsPanelProps {
  selectedItem: DevicePoint | StorageLocation;
  onClose: () => void;
}

const formatCoordinate = (value: number) => {
  return value.toFixed(6);
};

const DetailsPanel: React.FC<DetailsPanelProps> = ({ selectedItem, onClose }) => {
  return (
    <Paper
      sx={{
        position: 'absolute',
        bottom: 16,
        left: 16,
        width: '320px',
        backgroundColor: 'background.paper',
        borderRadius: 'var(--radius-lg, 12px)',
        boxShadow: 'var(--elevation-panel)',
        overflow: 'hidden',
        border: '1px solid var(--divider)',
      }}
    >
      <MuiBox
        sx={{
          display: 'flex',
          alignItems: 'center',
          justifyContent: 'space-between',
          padding: `${designTokens.spacing.md} ${designTokens.spacing.md}px`,
          background: `linear-gradient(to right, ${ct.info[400]}, ${ct.primary.main})`,
        }}
      >
        <Typography
          variant='h6'
          sx={{ fontWeight: 'semibold', color: 'common.white' }}
        >
          {i18n.t('components.details_panel.k0')}
        </Typography>
        <IconButton
          onClick={onClose}
          sx={{
            padding: 0.5,
            '&:hover': {
              backgroundColor: 'action.disabledBackground',
            },
            borderRadius: 'var(--radius-sm, 4px)',
          }}
          aria-label={i18n.t('gis.details_panel.k0')}
        >
          <X
            size={20}
            style={{ color: `${designTokens.colors.common.white}` }}
          />
        </IconButton>
      </MuiBox>
      <MuiBox
        sx={{
          padding: 2,
          display: 'flex',
          flexDirection: 'column',
          gap: 2,
        }}
      >
        <MuiBox>
          <Typography
            variant='caption'
            sx={{ color: 'text.secondary', marginBottom: 0.5 }}
          >
            {i18n.t('components.details_panel.k1')}
          </Typography>
          <Typography
            variant='body1'
            sx={{ fontWeight: 'medium', color: 'text.primary' }}
          >
            {selectedItem.name}
          </Typography>
        </MuiBox>
        {'device_type' in selectedItem && (
          <MuiBox>
            <Typography
              variant='caption'
              sx={{ color: 'text.secondary', marginBottom: 0.5 }}
            >
              {i18n.t('components.details_panel.k2')}
            </Typography>
            <Typography
              variant='body2'
              sx={{ color: 'grey.700' }}
            >
              {selectedItem.device_type}
            </Typography>
          </MuiBox>
        )}
        {'location_type' in selectedItem && (
          <MuiBox>
            <Typography
              variant='caption'
              sx={{ color: 'text.secondary', marginBottom: 0.5 }}
            >
              {i18n.t('components.details_panel.k3')}
            </Typography>
            <Typography
              variant='body2'
              sx={{ color: 'grey.700' }}
            >
              {selectedItem.location_type}
            </Typography>
          </MuiBox>
        )}
        {'status' in selectedItem && (
          <MuiBox>
            <Typography
              variant='caption'
              sx={{ color: 'text.secondary', marginBottom: 0.5 }}
            >
              {i18n.t('components.details_panel.k4')}
            </Typography>
            <Chip
              label={selectedItem.status}
              size='small'
              sx={{
                backgroundColor:
                  selectedItem.status.toLowerCase().includes('active') ||
                  selectedItem.status.includes(i18n.t('gis.details_panel.k1'))
                    ? ct.success[50]
                    : selectedItem.status.toLowerCase().includes('pending') ||
                        selectedItem.status.includes(i18n.t('gis.details_panel.k2'))
                      ? ct.warning[100]
                      : ct.error[50],
                color:
                  selectedItem.status.toLowerCase().includes('active') ||
                  selectedItem.status.includes(i18n.t('gis.details_panel.k3'))
                    ? ct.success[800]
                    : selectedItem.status.toLowerCase().includes('pending') ||
                        selectedItem.status.includes(i18n.t('gis.details_panel.k4'))
                      ? ct.warning[800]
                      : ct.error[800],
                fontWeight: 'medium',
              }}
            />
          </MuiBox>
        )}
        {'capacity' in selectedItem && selectedItem.capacity !== undefined && (
          <MuiBox>
            <Typography
              variant='caption'
              sx={{ color: 'text.secondary', marginBottom: 0.5 }}
            >
              {i18n.t('components.details_panel.k5')}
            </Typography>
            <Typography
              variant='body2'
              sx={{ color: 'grey.700' }}
            >
              {selectedItem.capacity}
            </Typography>
          </MuiBox>
        )}
        {'current_usage' in selectedItem && selectedItem.current_usage !== undefined && (
          <MuiBox>
            <Typography
              variant='caption'
              sx={{ color: 'text.secondary', marginBottom: 0.5 }}
            >
              {i18n.t('components.details_panel.k6')}
            </Typography>
            <Typography
              variant='body2'
              sx={{ color: 'grey.700' }}
            >
              {selectedItem.current_usage}
            </Typography>
          </MuiBox>
        )}
        {'description' in selectedItem && selectedItem.description && (
          <MuiBox>
            <Typography
              variant='caption'
              sx={{ color: 'text.secondary', marginBottom: 0.5 }}
            >
              {i18n.t('components.details_panel.k7')}
            </Typography>
            <Typography
              variant='body2'
              sx={{ color: 'text.secondary' }}
            >
              {selectedItem.description}
            </Typography>
          </MuiBox>
        )}
        <MuiBox sx={{ paddingTop: 1, borderTop: '1px solid var(--divider)' }}>
          <Typography
            variant='caption'
            sx={{ color: 'text.secondary', marginBottom: 0.5 }}
          >
            {i18n.t('components.details_panel.k8')}
          </Typography>
          <Typography
            variant='body2'
            sx={{ color: 'grey.700', fontFamily: 'monospace' }}
          >
            {formatCoordinate(selectedItem.latitude)}, {formatCoordinate(selectedItem.longitude)}
          </Typography>
        </MuiBox>
      </MuiBox>
    </Paper>
  );
};

export default DetailsPanel;
