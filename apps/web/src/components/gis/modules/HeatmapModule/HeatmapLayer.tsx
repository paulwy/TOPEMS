/**
 * GIS 热力图图层（径向渐变点版，模块化 MapView 用）
 *
 * 实现方式：每个数据点独立绘制 radial gradient circle（半径随缩放变化），
 *          叠加为 leaflet Layer。
 * 使用方：`components/gis/modules/MapModule/MapView.tsx`（新版模块化 MapView）。
 *
 * 注意：本文件与 `components/gis/HeatmapLayer.tsx` 是**两种不同算法**，
 *      不是重复代码（2026-10-27 UI 审计曾误判为重复，diff 后确认算法不同）。
 *      前者为网格密度版，由旧版 MapView 使用。
 *      两份均在被活跃引用，请勿合并或删除。
 */
import React, { useEffect, useRef, useMemo } from 'react';
import { useMap } from 'react-leaflet';
import L from 'leaflet';
import { Box, Typography, Paper } from '@mui/material';
import type { DevicePoint, StorageLocation } from '../../../../api/gis';
import i18n from '@/i18n';
import { designTokens } from '@topems/tokens';

interface HeatmapLayerProps {
  devicePoints: DevicePoint[];
  storageLocations: StorageLocation[];
  mapRef?: unknown;
  visible: boolean;
  intensityMode: 'density' | 'status';
}

// Simple heatmap implementation using Canvas
const HeatmapLayer: React.FC<HeatmapLayerProps> = ({
  devicePoints,
  storageLocations,
  visible,
  intensityMode,
}) => {
  const map = useMap();
  const canvasRef = useRef<HTMLCanvasElement | null>(null);
  const overlayRef = useRef<L.Layer | null>(null);

  // Generate heatmap data points
  const heatmapData = useMemo(() => {
    const points: Array<{ lat: number; lng: number; intensity: number }> = [];

    devicePoints.forEach((point) => {
      let intensity = 0.5;
      if (intensityMode === 'status') {
        if (
          point.status?.toLowerCase().includes('active') ||
          point.status?.includes(i18n.t('gis.heatmap_layer.k0'))
        ) {
          intensity = 1.0;
        } else if (
          point.status?.toLowerCase().includes('pending') ||
          point.status?.includes(i18n.t('gis.heatmap_layer.k1'))
        ) {
          intensity = 0.6;
        } else {
          intensity = 0.3;
        }
      }
      points.push({
        lat: point.latitude,
        lng: point.longitude,
        intensity,
      });
    });

    storageLocations.forEach((location) => {
      points.push({
        lat: location.latitude,
        lng: location.longitude,
        intensity: 0.7,
      });
    });

    return points;
  }, [devicePoints, storageLocations, intensityMode]);

  // Render heatmap
  useEffect(() => {
    if (!visible || !map) return;

    const canvas = document.createElement('canvas');
    canvas.width = map.getSize().x;
    canvas.height = map.getSize().y;
    canvas.style.position = 'absolute';
    canvas.style.top = '0';
    canvas.style.left = '0';
    canvas.style.pointerEvents = 'none';
    canvas.style.zIndex = '400';
    canvasRef.current = canvas;

    const ctx = canvas.getContext('2d');
    if (!ctx) return;

    // Draw heatmap
    const bounds = map.getBounds();
    const zoom = map.getZoom();

    heatmapData.forEach((point) => {
      const latlng = L.latLng(point.lat, point.lng);
      if (!bounds.contains(latlng)) return;

      const pixelPoint = map.latLngToContainerPoint(latlng);
      const radius = Math.max(20, 60 - zoom * 2);

      const gradient = ctx.createRadialGradient(
        pixelPoint.x,
        pixelPoint.y,
        0,
        pixelPoint.x,
        pixelPoint.y,
        radius * point.intensity
      );

      gradient.addColorStop(0, `rgba(255, 0, 0, ${0.6 * point.intensity})`);
      gradient.addColorStop(0.5, `rgba(255, 165, 0, ${0.3 * point.intensity})`);
      gradient.addColorStop(1, 'rgba(255, 255, 0, 0)');

      ctx.fillStyle = gradient;
      ctx.beginPath();
      ctx.arc(pixelPoint.x, pixelPoint.y, radius * point.intensity, 0, Math.PI * 2);
      ctx.fill();
    });

    // Create overlay layer
    const HeatmapOverlay = L.Layer.extend({
      initialize(this: L.Layer & { _canvas: HTMLCanvasElement }) {
        this._canvas = canvas;
      },
      onAdd(this: L.Layer & { _canvas: HTMLCanvasElement }) {
        L.DomUtil.get(this._canvas.id) || L.DomUtil.get(this._canvas.id);
      },
      setCanvas(this: L.Layer & { _canvas: HTMLCanvasElement }, newCanvas: HTMLCanvasElement) {
        this._canvas = newCanvas;
      },
    });

    const overlay = new HeatmapOverlay() as L.Layer;
    overlayRef.current = overlay;
    map.addLayer(overlay);

    return () => {
      if (overlayRef.current) {
        map.removeLayer(overlayRef.current);
      }
      if (canvasRef.current) {
        canvasRef.current.remove();
      }
    };
  }, [map, visible, heatmapData]);

  // Update on move/zoom
  useEffect(() => {
    if (!visible || !map) return;

    const handleMove = () => {
      if (!canvasRef.current || !map) return;

      const canvas = canvasRef.current;
      const ctx = canvas.getContext('2d');
      if (!ctx) return;

      canvas.width = map.getSize().x;
      canvas.height = map.getSize().y;
      ctx.clearRect(0, 0, canvas.width, canvas.height);

      const bounds = map.getBounds();
      const zoom = map.getZoom();

      heatmapData.forEach((point) => {
        const latlng = L.latLng(point.lat, point.lng);
        if (!bounds.contains(latlng)) return;

        const pixelPoint = map.latLngToContainerPoint(latlng);
        const radius = Math.max(20, 60 - zoom * 2);

        const gradient = ctx.createRadialGradient(
          pixelPoint.x,
          pixelPoint.y,
          0,
          pixelPoint.x,
          pixelPoint.y,
          radius * point.intensity
        );

        gradient.addColorStop(0, `rgba(255, 0, 0, ${0.6 * point.intensity})`);
        gradient.addColorStop(0.5, `rgba(255, 165, 0, ${0.3 * point.intensity})`);
        gradient.addColorStop(1, 'rgba(255, 255, 0, 0)');

        ctx.fillStyle = gradient;
        ctx.beginPath();
        ctx.arc(pixelPoint.x, pixelPoint.y, radius * point.intensity, 0, Math.PI * 2);
        ctx.fill();
      });
    };

    map.on('move', handleMove);
    map.on('zoom', handleMove);

    return () => {
      map.off('move', handleMove);
      map.off('zoom', handleMove);
    };
  }, [map, visible, heatmapData]);

  return null;
};

// HeatmapLegend Component
const HeatmapLegend: React.FC<{ mode: 'density' | 'status' }> = ({ mode }) => {
  return (
    <Paper
      sx={{ borderRadius: 'var(--radius-lg, 12px)', boxShadow: 'var(--elevation-panel)', p: 3 }}
    >
      <Typography
        variant='caption'
        sx={{ fontWeight: 500, color: 'grey.700', mb: 2 }}
      >
        {i18n.t('components.heatmap_layer.k0')}
      </Typography>
      <Box sx={{ display: 'flex', alignItems: 'center', gap: 1 }}>
        <Box
          sx={{
            width: 16,
            height: 16,
            borderRadius: 'var(--radius-sm, 4px)',
            background: 'linear-gradient(to right, rgba(0,255,0,0), rgba(255,0,0,1))',
          }}
        />
      </Box>
      <Box sx={{ display: 'flex', justifyContent: 'space-between', mt: 1 }}>
        <Typography
          variant='caption'
          sx={{ color: 'text.secondary' }}
        >
          {i18n.t('components.heatmap_layer.k1')}
        </Typography>
        <Typography
          variant='caption'
          sx={{ color: 'text.secondary' }}
        >
          {i18n.t('components.heatmap_layer.k2')}
        </Typography>
      </Box>
      {mode === 'status' && (
        <Box sx={{ mt: 2, pt: 2, borderTop: 1, borderColor: 'grey.200' }}>
          <Box sx={{ display: 'flex', alignItems: 'center', gap: 2, mb: 1 }}>
            <Box
              sx={{
                width: 12,
                height: 12,
                borderRadius: '50%',
                bgcolor: 'success.dark',
              }}
            />
            <Typography
              variant='caption'
              sx={{ color: 'text.secondary' }}
            >
              {i18n.t('components.heatmap_layer.k3')}
            </Typography>
          </Box>
          <Box sx={{ display: 'flex', alignItems: 'center', gap: 2, mb: 1 }}>
            <Box
              sx={{
                width: 12,
                height: 12,
                borderRadius: '50%',
                bgcolor: 'warning.main',
              }}
            />
            <Typography
              variant='caption'
              sx={{ color: 'text.secondary' }}
            >
              {i18n.t('components.heatmap_layer.k4')}
            </Typography>
          </Box>
          <Box sx={{ display: 'flex', alignItems: 'center', gap: 2 }}>
            <Box
              sx={{
                width: 12,
                height: 12,
                borderRadius: '50%',
                bgcolor: 'error.main',
              }}
            />
            <Typography
              variant='caption'
              sx={{ color: 'text.secondary' }}
            >
              {i18n.t('components.heatmap_layer.k5')}
            </Typography>
          </Box>
        </Box>
      )}
    </Paper>
  );
};

export { HeatmapLayer, HeatmapLegend };
export default HeatmapLayer;
