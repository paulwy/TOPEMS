import React from 'react';
import { Box as MuiBox, Typography, Paper, Button, useTheme } from '@mui/material';
import { Layers, ChevronUp, ChevronDown, MapPin, Navigation, Info, Pencil } from 'lucide-react';
import LayerToggle from './LayerToggle';
import type { VisibleLayers } from '../types';
import { designTokens } from '@/theme/tokens';
import i18n from '@/i18n';

const ct = designTokens.colors;

interface LayerPanelProps {
  showLayerPanel: boolean;
  setShowLayerPanel: (show: boolean) => void;
  visibleLayers: VisibleLayers;
  toggleLayer: (layer: 'devices' | 'pipelines' | 'storage') => void;
  drawFeaturesLength: number;
  showDrawFeatures: boolean;
  onToggleDrawFeatures: () => void;
}

const LayerPanel: React.FC<LayerPanelProps> = ({
  showLayerPanel,
  setShowLayerPanel,
  visibleLayers,
  toggleLayer,
  drawFeaturesLength,
  showDrawFeatures,
  onToggleDrawFeatures,
}) => {
  const theme = useTheme();

  return (
    <Paper
      sx={{
        position: 'absolute',
        top: 16,
        right: 16,
        backgroundColor: 'background.paper',
        borderRadius: 'var(--radius-md, 8px)',
        boxShadow: designTokens.shadows.md,
        overflow: 'hidden',
      }}
    >
      <Button
        fullWidth
        onClick={() => setShowLayerPanel(!showLayerPanel)}
        sx={{
          padding: `${designTokens.spacing.sm} ${designTokens.spacing.md}px`,
          display: 'flex',
          alignItems: 'center',
          justifyContent: 'space-between',
          '&:hover': {
            backgroundColor: 'var(--surface-2)',
          },
        }}
      >
        <MuiBox sx={{ display: 'flex', alignItems: 'center', gap: 1 }}>
          <Layers
            size={20}
            style={{ color: 'var(--mui-palette-text-secondary)' }}
          />
          <Typography
            variant='body2'
            sx={{ fontWeight: 'medium', color: 'grey.700' }}
          >
            {i18n.t('components.layer_panel.k0')}
          </Typography>
        </MuiBox>
        {showLayerPanel ? (
          <ChevronUp
            size={16}
            style={{ color: theme.palette.text.secondary }}
          />
        ) : (
          <ChevronDown
            size={16}
            style={{ color: theme.palette.text.secondary }}
          />
        )}
      </Button>
      {showLayerPanel && (
        <MuiBox
          sx={{
            padding: 1.5,
            display: 'flex',
            flexDirection: 'column',
            gap: 1,
            borderTop: '1px solid var(--divider)',
          }}
        >
          <LayerToggle
            label={i18n.t('gis.layer_panel.k0')}
            icon={<MapPin size={16} />}
            checked={visibleLayers.devices}
            onChange={() => toggleLayer('devices')}
            color={ct.success.main}
          />
          <LayerToggle
            label={i18n.t('gis.layer_panel.k1')}
            icon={<Navigation size={16} />}
            checked={visibleLayers.pipelines}
            onChange={() => toggleLayer('pipelines')}
            color={ct.secondary[400]}
          />
          <LayerToggle
            label={i18n.t('gis.layer_panel.k2')}
            icon={<Info size={16} />}
            checked={visibleLayers.storage}
            onChange={() => toggleLayer('storage')}
            color='warning.main'
          />
          {drawFeaturesLength > 0 && (
            <MuiBox
              sx={{
                borderTop: '1px solid var(--divider)',
                paddingTop: 1,
                marginTop: 1,
              }}
            >
              <LayerToggle
                label={i18n.t('gis.layer_panel.k3')}
                icon={<Pencil size={16} />}
                checked={showDrawFeatures}
                onChange={onToggleDrawFeatures}
                color='error.main'
              />
            </MuiBox>
          )}
        </MuiBox>
      )}
    </Paper>
  );
};

export default LayerPanel;
