import React, { useCallback } from 'react';
import { IconButton } from '@mui/material';
import { Maximize2 } from 'lucide-react';
import { designTokens } from '@topems/tokens';
import type L from 'leaflet';
import i18n from '@/i18n';

const FitBoundsControl: React.FC<{
  bounds: [number, number][] | undefined;
  mapRef: React.RefObject<L.Map | null>;
}> = ({ bounds, mapRef }) => {
  const fitBounds = useCallback(() => {
    const map = mapRef.current;
    if (map && bounds && bounds.length >= 2) {
      map.fitBounds(bounds, { padding: [50, 50] });
    }
  }, [mapRef, bounds]);

  return (
    <IconButton
      onClick={fitBounds}
      aria-label={i18n.t('gis.fit_bounds_control.k0')}
      title={i18n.t('gis.fit_bounds_control.k1')}
      sx={{
        padding: 1,
        backgroundColor: 'background.paper',
        borderRadius: 'var(--radius-md, 8px)',
        boxShadow: 'var(--elevation-control)',
        '&:hover': {
          backgroundColor: 'var(--surface-2)',
        },
        transition: 'background-color var(--duration-normal)',
      }}
    >
      <Maximize2
        size={20}
        style={{ color: 'var(--text-secondary)' }}
      />
    </IconButton>
  );
};

export default FitBoundsControl;
