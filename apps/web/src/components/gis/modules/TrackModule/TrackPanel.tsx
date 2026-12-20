import { designTokens } from '@topems/tokens';
// modules/TrackModule/TrackPanel.tsx
import React, { useState, useMemo, useCallback } from 'react';
import { Search, Calendar, MapPin } from 'lucide-react';
import {
  Box,
  Typography,
  TextField,
  IconButton,
  Button,
  useTheme,
  CircularProgress,
  Alert,
} from '@mui/material';
import { deviceApi } from '@/api/gis/device';
import type { DevicePoint, DeviceLocationRecord } from '@/api/gis';
import type { TrackRecord, TrackStatistics, TrackPoint } from './types';
import TrackPlayer from './TrackPlayer';
import { logger } from '@/utils/logger';
import i18n from '@/i18n';

interface TrackPanelProps {
  devicePoints: DevicePoint[];
  onClose: () => void;
}

// 后端 DeviceLocationRecord → 前端 TrackRecord 映射
const mapRecordsToTrack = (
  device: DevicePoint,
  records: DeviceLocationRecord[]
): TrackRecord | null => {
  if (records.length === 0) return null;

  const points: TrackPoint[] = records.map((r) => ({
    position: [r.latitude, r.longitude],
    timestamp: r.timestamp,
    speed: r.speed,
    heading: r.heading,
    batterylevel: r.batterylevel,
  }));

  return {
    id: `track-${device.id}`,
    device_id: device.id,
    device_name: device.name,
    points,
    start_time: points[0].timestamp,
    end_time: points[points.length - 1].timestamp,
    total_distance: 0, // calculateStatistics 会重新计算
  };
};

// Calculate statistics for a track
const calculateStatistics = (track: TrackRecord): TrackStatistics => {
  const speeds = track.points.filter((p) => p.speed !== undefined).map((p) => p.speed as number);

  const distances: number[] = [];
  for (let i = 0; i < track.points.length - 1; i++) {
    const p1 = track.points[i].position;
    const p2 = track.points[i + 1].position;
    const R = 6371000;
    const dLat = ((p2[0] - p1[0]) * Math.PI) / 180;
    const dLng = ((p2[1] - p1[1]) * Math.PI) / 180;
    const a =
      Math.sin(dLat / 2) * Math.sin(dLat / 2) +
      Math.cos((p1[0] * Math.PI) / 180) *
        Math.cos((p2[0] * Math.PI) / 180) *
        Math.sin(dLng / 2) *
        Math.sin(dLng / 2);
    const c = 2 * Math.atan2(Math.sqrt(a), Math.sqrt(1 - a));
    distances.push(R * c);
  }

  const totalDistance = distances.reduce((a, b) => a + b, 0);
  const avgSpeed = speeds.length > 0 ? speeds.reduce((a, b) => a + b, 0) / speeds.length : 0;
  const maxSpeed = speeds.length > 0 ? Math.max(...speeds) : 0;

  const startTime = new Date(track.start_time).getTime();
  const endTime = new Date(track.end_time).getTime();
  const duration = (endTime - startTime) / 1000;

  return {
    total_distance: totalDistance,
    avg_speed: avgSpeed,
    max_speed: maxSpeed,
    duration,
    point_count: track.points.length,
    start_time: track.start_time,
    end_time: track.end_time,
  };
};

const TrackPanel: React.FC<TrackPanelProps> = ({ devicePoints, onClose }) => {
  const theme = useTheme();
  const [searchQuery, setSearchQuery] = useState('');
  const [selectedDevice, setSelectedDevice] = useState<DevicePoint | null>(null);
  const [currentTrack, setCurrentTrack] = useState<TrackRecord | null>(null);
  const [isPlaying, setIsPlaying] = useState(false);
  const [playbackSpeed, setPlaybackSpeed] = useState(1);
  const [statistics, setStatistics] = useState<TrackStatistics | null>(null);
  const [isLoading, setIsLoading] = useState(false);
  const [errorMsg, setErrorMsg] = useState<string | null>(null);

  // Filter devices based on search
  const filteredDevices = useMemo(() => {
    if (!searchQuery) return devicePoints;
    const query = searchQuery.toLowerCase();
    return devicePoints.filter(
      (device) =>
        device.name.toLowerCase().includes(query) ||
        device.device_type?.toLowerCase().includes(query) ||
        device.id.toLowerCase().includes(query)
    );
  }, [devicePoints, searchQuery]);

  // Handle device selection — 接真：调后端 getDeviceTrack
  const handleDeviceSelect = useCallback(async (device: DevicePoint) => {
    setSelectedDevice(device);
    setCurrentTrack(null);
    setStatistics(null);
    setErrorMsg(null);
    setIsPlaying(false);
    setIsLoading(true);

    try {
      const res = await deviceApi.getDeviceTrack({
        device_id: device.id,
        page_size: 200,
      });
      const records = (res.data?.items ?? []) as DeviceLocationRecord[];
      const track = mapRecordsToTrack(device, records);
      if (track) {
        setCurrentTrack(track);
        setStatistics(calculateStatistics(track));
      } else {
        setErrorMsg(i18n.t('components.track_panel.no_track_data'));
      }
    } catch (err) {
      logger.error('[TrackPanel] 加载轨迹失败', err);
      setErrorMsg(i18n.t('components.track_panel.track_load_failed'));
    } finally {
      setIsLoading(false);
    }
  }, []);

  // Handle play/pause
  const handlePlay = () => setIsPlaying(true);
  const handlePause = () => setIsPlaying(false);
  const handleStop = () => {
    setIsPlaying(false);
    setCurrentTrack((prev) => (prev ? { ...prev } : null));
  };

  // Handle speed change
  const handleSpeedChange = (speed: number) => {
    setPlaybackSpeed(speed);
  };

  // Handle seek
  const handleSeek = (index: number) => {
    // In a real implementation, this would seek to the specific point
    logger.info('Seek to index:', index);
  };

  return (
    <Box sx={{ display: 'flex', flexDirection: 'column', height: '100%' }}>
      {/* Header */}
      <Box
        sx={{
          display: 'flex',
          alignItems: 'center',
          justifyContent: 'space-between',
          px: 4,
          py: 3,
          borderBottom: 1,
          borderColor: 'grey.200',
        }}
      >
        <Typography
          variant='subtitle1'
          sx={{ fontWeight: 600, color: 'text.primary' }}
        >
          {i18n.t('components.track_panel.k0')}
        </Typography>
        <IconButton
          onClick={onClose}
          aria-label={i18n.t('components.track_panel.k0')}
          sx={{ p: 1, '&:hover': { bgcolor: 'var(--surface-2)' } }}
        >
          <svg
            width={20}
            height={20}
            fill='none'
            stroke='text.secondary'
            viewBox='0 0 24 24'
          >
            <path
              strokeLinecap='round'
              strokeLinejoin='round'
              strokeWidth={2}
              d='M6 18L18 6M6 6l12 12'
            />
          </svg>
        </IconButton>
      </Box>

      <Box sx={{ display: 'flex', flex: 1, overflow: 'hidden' }}>
        {/* Device List */}
        <Box
          sx={{
            width: '33.33%',
            borderRight: 1,
            borderColor: 'grey.200',
            display: 'flex',
            flexDirection: 'column',
          }}
        >
          {/* Search */}
          <Box sx={{ p: 3, borderBottom: 1, borderColor: 'grey.200' }}>
            <Box sx={{ position: 'relative' }}>
              <Search
                size={16}
                style={{
                  position: 'absolute',
                  left: 12,
                  top: '50%',
                  transform: 'translateY(-50%)',
                  color: theme.palette.text.disabled,
                }}
              />
              <TextField
                placeholder={i18n.t('components.track_panel.k1')}
                value={searchQuery}
                onChange={(e) => setSearchQuery(e.target.value)}
                size='small'
                fullWidth
                sx={{ pl: 9 }}
              />
            </Box>
          </Box>

          {/* Device List */}
          <Box sx={{ flex: 1, overflowY: 'auto' }}>
            {filteredDevices.map((device) => (
              <Button
                key={device.id}
                onClick={() => handleDeviceSelect(device)}
                sx={{
                  width: '100%',
                  px: 4,
                  py: 3,
                  textAlign: 'left',
                  borderBottom: 1,
                  borderColor: 'grey.200',
                  bgcolor: selectedDevice?.id === device.id ? 'primary.light' : 'transparent',
                  '&:hover': { bgcolor: 'var(--surface-2)' },
                  textTransform: 'none',
                }}
              >
                <Box sx={{ display: 'flex', alignItems: 'center', gap: 3 }}>
                  <Box sx={{ p: 2, bgcolor: 'success.50', borderRadius: '50%' }}>
                    <MapPin
                      size={16}
                      style={{ color: theme.palette.success.dark }}
                    />
                  </Box>
                  <Box sx={{ flex: 1, minWidth: 0 }}>
                    <Typography
                      sx={{
                        fontWeight: 500,
                        color: 'text.primary',
                        overflow: 'hidden',
                        textOverflow: 'ellipsis',
                        whiteSpace: 'nowrap',
                      }}
                    >
                      {device.name}
                    </Typography>
                    <Typography
                      variant='caption'
                      sx={{ color: 'text.secondary' }}
                    >
                      {device.device_type}
                    </Typography>
                  </Box>
                </Box>
              </Button>
            ))}
            {filteredDevices.length === 0 && (
              <Box
                sx={{
                  px: 4,
                  py: 8,
                  textAlign: 'center',
                  color: 'text.secondary',
                  fontSize: designTokens.typography.fontSize.scale['0.875rem'],
                }}
              >
                {i18n.t('components.track_panel.k2')}
              </Box>
            )}
          </Box>
        </Box>

        {/* Track Player */}
        <Box sx={{ flex: 1, display: 'flex', flexDirection: 'column' }}>
          {isLoading ? (
            <Box sx={{ flex: 1, display: 'flex', alignItems: 'center', justifyContent: 'center' }}>
              <CircularProgress size={32} />
            </Box>
          ) : errorMsg ? (
            <Box
              sx={{
                flex: 1,
                display: 'flex',
                alignItems: 'center',
                justifyContent: 'center',
                p: 4,
              }}
            >
              <Alert severity='info'>{errorMsg}</Alert>
            </Box>
          ) : currentTrack ? (
            <Box sx={{ flex: 1, p: 4, overflowY: 'auto' }}>
              <TrackPlayer
                track={currentTrack}
                isPlaying={isPlaying}
                playbackSpeed={playbackSpeed}
                onPlay={handlePlay}
                onPause={handlePause}
                onStop={handleStop}
                onSpeedChange={handleSpeedChange}
                onSeek={handleSeek}
                statistics={statistics}
              />

              {/* Track Points List */}
              <Box sx={{ mt: 4 }}>
                <Typography sx={{ fontWeight: 500, color: 'text.primary', mb: 2 }}>
                  {i18n.t('components.track_panel.k3')}
                </Typography>
                <Box
                  sx={{
                    maxHeight: 256,
                    overflowY: 'auto',
                    border: 1,
                    borderColor: 'grey.200',
                    borderRadius: 'var(--radius-md, 8px)',
                  }}
                >
                  <table
                    style={{
                      width: '100%',
                      fontSize: designTokens.typography.fontSize.scale['0.875rem'],
                    }}
                  >
                    <thead
                      style={{
                        backgroundColor: 'var(--surface-2)',
                        position: 'sticky',
                        top: 0,
                      }}
                    >
                      <tr>
                        <th
                          style={{
                            padding: `${designTokens.spacing.sm}px 12px`,
                            textAlign: 'left',
                            color: theme.palette.text.secondary,
                            fontWeight: 500,
                          }}
                        >
                          #
                        </th>
                        <th
                          style={{
                            padding: `${designTokens.spacing.sm}px 12px`,
                            textAlign: 'left',
                            color: theme.palette.text.secondary,
                            fontWeight: 500,
                          }}
                        >
                          {i18n.t('components.track_panel.k4')}
                        </th>
                        <th
                          style={{
                            padding: `${designTokens.spacing.sm}px 12px`,
                            textAlign: 'left',
                            color: theme.palette.text.secondary,
                            fontWeight: 500,
                          }}
                        >
                          {i18n.t('components.track_panel.k5')}
                        </th>
                        <th
                          style={{
                            padding: `${designTokens.spacing.sm}px 12px`,
                            textAlign: 'left',
                            color: theme.palette.text.secondary,
                            fontWeight: 500,
                          }}
                        >
                          {i18n.t('components.track_panel.k6')}
                        </th>
                      </tr>
                    </thead>
                    <tbody>
                      {currentTrack.points.slice(0, 50).map((point, index) => (
                        <tr
                          key={index}
                          style={{ borderBottom: '1px solid var(--mui-palette-grey-100)' }}
                        >
                          <td
                            style={{
                              padding: `${designTokens.spacing.sm}px 12px`,
                              color: theme.palette.text.secondary,
                            }}
                          >
                            {index + 1}
                          </td>
                          <td
                            style={{
                              padding: `${designTokens.spacing.sm}px 12px`,
                              color: 'var(--mui-palette-text-secondary)',
                            }}
                          >
                            {new Date(point.timestamp).toLocaleTimeString()}
                          </td>
                          <td
                            style={{
                              padding: `${designTokens.spacing.sm}px 12px`,
                              fontFamily: 'monospace',
                              fontSize: designTokens.typography.fontSize.scale['0.75rem'],
                              color: theme.palette.text.secondary,
                            }}
                          >
                            {point.position[0].toFixed(5)}, {point.position[1].toFixed(5)}
                          </td>
                          <td
                            style={{
                              padding: `${designTokens.spacing.sm}px 12px`,
                              color: 'var(--mui-palette-text-secondary)',
                            }}
                          >
                            {point.speed?.toFixed(1) || '-'} km/h
                          </td>
                        </tr>
                      ))}
                    </tbody>
                  </table>
                  {currentTrack.points.length > 50 && (
                    <Box
                      sx={{
                        px: 3,
                        py: 2,
                        textAlign: 'center',
                        fontSize: designTokens.typography.fontSize.scale['0.75rem'],
                        color: 'text.secondary',
                        bgcolor: 'var(--surface-2)',
                      }}
                    >
                      {i18n.t('components.track_panel.50_0')} {currentTrack.points.length}{' '}
                      {i18n.t('components.track_panel.k1')}
                    </Box>
                  )}
                </Box>
              </Box>
            </Box>
          ) : (
            <Box
              sx={{
                flex: 1,
                display: 'flex',
                alignItems: 'center',
                justifyContent: 'center',
              }}
            >
              <Box sx={{ textAlign: 'center' }}>
                <Calendar
                  size={48}
                  sx={{ color: 'action.disabled', margin: '0 auto 12px' }}
                />
                <Typography
                  sx={{
                    color: 'text.secondary',
                    fontSize: designTokens.typography.fontSize.scale['0.875rem'],
                  }}
                >
                  {i18n.t('components.track_panel.k7')}
                </Typography>
              </Box>
            </Box>
          )}
        </Box>
      </Box>
    </Box>
  );
};

export default TrackPanel;
