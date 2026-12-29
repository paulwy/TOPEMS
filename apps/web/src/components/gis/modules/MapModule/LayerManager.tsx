// modules/MapModule/LayerManager.tsx
import React from 'react';
import styles from './LayerManager.module.css';
import { Layers, ChevronDown, ChevronUp, MapPin, Navigation, Info, Pencil } from 'lucide-react';
import { Box, Typography, Paper, Button } from '@mui/material';
import { designTokens } from '@topems/tokens';
import i18n from '@/i18n';

interface LayerToggleProps {
  label: string;
  icon?: React.ReactNode;
  checked: boolean;
  onChange: (checked: boolean) => void;
  color: string;
}

const LayerToggle: React.FC<LayerToggleProps> = ({ label, icon: _, checked, onChange, color }) => (
  <Box
    sx={{
      display: 'flex',
      alignItems: 'center',
      gap: 2,
      cursor: 'pointer',
      '&:hover': { bgcolor: 'var(--surface-2)' },
      px: 2,
      py: 1,
      borderRadius: 'var(--radius-sm, 4px)',
    }}
    onClick={() => onChange(!checked)}
  >
    <Box
      sx={{
        width: 12,
        height: 12,
        borderRadius: '50%',
        bgcolor: checked ? color : 'grey.300',
      }}
    />
    <Typography
      variant='body2'
      sx={{ color: 'grey.700' }}
    >
      {label}
    </Typography>
  </Box>
);

interface LayerManagerProps {
  visibleLayers: {
    devices: boolean;
    pipelines: boolean;
    storage: boolean;
  };
  onToggleLayer: (layer: 'devices' | 'pipelines' | 'storage') => void;
  showPanel: boolean;
  onTogglePanel: () => void;
  drawFeaturesLength?: number;
  showDrawFeatures?: boolean;
  onToggleDrawFeatures: () => void;
}

const LayerManager: React.FC<LayerManagerProps> = ({
  visibleLayers,
  onToggleLayer,
  showPanel,
  onTogglePanel,
  drawFeaturesLength = 0,
  showDrawFeatures = true,
  onToggleDrawFeatures,
}) => {
  return (
    <Paper
      sx={{
        position: 'absolute',
        top: 16,
        right: 16,
        borderRadius: 'var(--radius-md, 8px)',
        boxShadow: 'var(--elevation-panel)',
        overflow: 'hidden',
      }}
    >
      <Button
        onClick={onTogglePanel}
        sx={{
          width: '100%',
          px: 4,
          py: 2,
          display: 'flex',
          alignItems: 'center',
          justifyContent: 'space-between',
          '&:hover': { bgcolor: 'var(--surface-2)' },
          textTransform: 'none',
          bgcolor: 'transparent',
        }}
      >
        <Box sx={{ display: 'flex', alignItems: 'center', gap: 2 }}>
          <Layers
            size={20}
            style={{ color: 'var(--text-secondary)' }}
          />
          <Typography
            variant='body2'
            sx={{ fontWeight: 500, color: 'grey.700' }}
          >
            {i18n.t('components.layer_manager.k0')}
          </Typography>
        </Box>
        {showPanel ? (
          <ChevronUp
            size={16}
            className={styles.il1}
          />
        ) : (
          <ChevronDown
            size={16}
            className={styles.il2}
          />
        )}
      </Button>
      {showPanel && (
        <Box sx={{ px: 3, py: 3, borderTop: 1, borderColor: 'grey.200' }}>
          <LayerToggle
            label={i18n.t('gis.layer_manager.k0')}
            icon={<MapPin size={16} />}
            checked={visibleLayers.devices}
            onChange={() => onToggleLayer('devices')}
            color='var(--color-blue-500)'
          />
          <LayerToggle
            label={i18n.t('gis.layer_manager.k1')}
            icon={<Navigation size={16} />}
            checked={visibleLayers.pipelines}
            onChange={() => onToggleLayer('pipelines')}
            color={designTokens.colors.secondary.dark}
          />
          <LayerToggle
            label={i18n.t('gis.layer_manager.k2')}
            icon={<Info size={16} />}
            checked={visibleLayers.storage}
            onChange={() => onToggleLayer('storage')}
            color='warning.main'
          />
          {drawFeaturesLength > 0 && (
            <Box sx={{ borderTop: 1, borderColor: 'grey.200', pt: 2, mt: 2 }}>
              <LayerToggle
                label={i18n.t('gis.layer_manager.k3')}
                icon={<Pencil size={16} />}
                checked={showDrawFeatures}
                onChange={onToggleDrawFeatures}
                color='error.main'
              />
            </Box>
          )}
        </Box>
      )}
    </Paper>
  );
};

export default LayerManager;
