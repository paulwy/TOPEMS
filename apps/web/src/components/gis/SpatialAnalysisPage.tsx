import { designTokens } from '@topems/tokens';
import React, { useState } from 'react';
import {
  Alert,
  Autocomplete,
  Box,
  Button,
  Paper,
  Tab,
  Tabs,
  TextField,
  Typography,
} from '@mui/material';
import { Play } from 'lucide-react';
import { useMutation } from '@tanstack/react-query';
import { PageContainer } from '@/components/common';
import { spatialApi, type SpatialAnalysisResult } from '@/api/gis/spatial';
import { useNotificationStore } from '@/store';
import { extractErrorMessage } from '@/utils/errors';
import i18n from '@/i18n';

type Mode = 'buffer' | 'intersect' | 'union';

const SAMPLE_POINT = '{"type":"Point","coordinates":[114.5,38.0]}';
const COMMON_UNITS = ['meters', 'kilometers', 'degrees'] as const;

const getUnitLabel = (unit: string): string => {
  const key = `gis.spatial_page.unit_${unit}`;
  const translated = i18n.t(key);
  return translated === key ? unit : translated;
};

const parseJson = (raw: string): { ok: true; value: unknown } | { ok: false } => {
  try {
    return { ok: true, value: JSON.parse(raw) };
  } catch {
    return { ok: false };
  }
};

const SpatialAnalysisPage: React.FC = () => {
  const addNotification = useNotificationStore((state) => state.addNotification);

  const [mode, setMode] = useState<Mode>('buffer');
  const [geometry, setGeometry] = useState(SAMPLE_POINT);
  const [geometry2, setGeometry2] = useState(SAMPLE_POINT);
  const [distance, setDistance] = useState('1000');
  const [unit, setUnit] = useState('meters');
  const [unitInput, setUnitInput] = useState(() => getUnitLabel('meters'));
  const [result, setResult] = useState<SpatialAnalysisResult | null>(null);
  const [errorText, setErrorText] = useState<string | null>(null);

  const mutation = useMutation({
    mutationFn: async (): Promise<SpatialAnalysisResult> => {
      if (mode === 'buffer') {
        const geo = parseJson(geometry);
        if (!geo.ok) throw new Error(i18n.t('gis.spatial_page.geometry_invalid'));
        const dist = Number(distance);
        if (Number.isNaN(dist) || dist <= 0) {
          throw new Error(i18n.t('gis.spatial_page.distance_invalid'));
        }
        const res = await spatialApi.buffer({
          geometry: geo.value,
          distance: dist,
          unit: unit.trim() || undefined,
        });
        return res.data;
      }
      if (mode === 'intersect') {
        const g1 = parseJson(geometry);
        const g2 = parseJson(geometry2);
        if (!g1.ok || !g2.ok) throw new Error(i18n.t('gis.spatial_page.geometry_invalid'));
        const res = await spatialApi.intersect({ geometry1: g1.value, geometry2: g2.value });
        return res.data;
      }
      const parsed = parseJson(geometry);
      if (!parsed.ok) throw new Error(i18n.t('gis.spatial_page.geometry_invalid'));
      const list = Array.isArray(parsed.value) ? parsed.value : [parsed.value];
      const res = await spatialApi.union({ geometries: list });
      return res.data;
    },
    onSuccess: (data) => {
      setResult(data);
      setErrorText(null);
      addNotification({ message: i18n.t('gis.spatial_page.success'), type: 'success' });
    },
    onError: (error) => {
      const message = extractErrorMessage(error);
      setErrorText(message);
      setResult(null);
      addNotification({ message, type: 'error' });
    },
  });

  const run = () => {
    setErrorText(null);
    mutation.mutate();
  };

  return (
    <PageContainer
      title={i18n.t('gis.spatial_page.title')}
      subtitle={i18n.t('gis.spatial_page.subtitle')}
    >
      <Paper sx={{ p: 2 }}>
        <Tabs
          value={mode}
          onChange={(_event, value: Mode) => setMode(value)}
          sx={{ mb: 2 }}
        >
          <Tab
            value='buffer'
            label={i18n.t('gis.spatial_page.tab_buffer')}
          />
          <Tab
            value='intersect'
            label={i18n.t('gis.spatial_page.tab_intersect')}
          />
          <Tab
            value='union'
            label={i18n.t('gis.spatial_page.tab_union')}
          />
        </Tabs>

        <Box sx={{ display: 'grid', gap: 2 }}>
          <TextField
            label={i18n.t('gis.spatial_page.geometry')}
            value={geometry}
            onChange={(event) => setGeometry(event.target.value)}
            multiline
            minRows={4}
            helperText={
              mode === 'union'
                ? i18n.t('gis.spatial_page.geometry_union_hint')
                : i18n.t('gis.spatial_page.geometry_hint')
            }
          />

          {mode === 'buffer' ? (
            <Box sx={{ display: 'flex', gap: 2, flexWrap: 'wrap' }}>
              <TextField
                label={i18n.t('gis.spatial_page.distance')}
                value={distance}
                onChange={(event) => setDistance(event.target.value)}
                type='number'
                sx={{ minWidth: 200 }}
              />
              <Autocomplete
                freeSolo
                options={COMMON_UNITS}
                value={unit}
                inputValue={unitInput}
                onInputChange={(_event, value, reason) => {
                  setUnitInput(value);
                  if (reason === 'input') {
                    setUnit(value);
                  }
                }}
                onChange={(_event, value) => {
                  const nextUnit = value ?? '';
                  setUnit(nextUnit);
                  setUnitInput(nextUnit ? getUnitLabel(nextUnit) : '');
                }}
                getOptionLabel={getUnitLabel}
                isOptionEqualToValue={(option, value) => option === value}
                renderInput={(params) => (
                  <TextField
                    {...params}
                    label={i18n.t('gis.spatial_page.unit')}
                    helperText={i18n.t('gis.spatial_page.unit_hint')}
                  />
                )}
                sx={{ minWidth: 200 }}
              />
            </Box>
          ) : null}

          {mode === 'intersect' ? (
            <TextField
              label={i18n.t('gis.spatial_page.geometry2')}
              value={geometry2}
              onChange={(event) => setGeometry2(event.target.value)}
              multiline
              minRows={4}
              helperText={i18n.t('gis.spatial_page.geometry_hint')}
            />
          ) : null}

          <Box>
            <Button
              variant='contained'
              startIcon={<Play size={16} />}
              disabled={mutation.isPending}
              onClick={run}
            >
              {i18n.t('gis.spatial_page.run')}
            </Button>
          </Box>
        </Box>
      </Paper>

      {errorText ? (
        <Alert
          severity='error'
          sx={{ mt: 2 }}
        >
          {errorText}
        </Alert>
      ) : null}

      {result ? (
        <Paper sx={{ p: 2, mt: 2 }}>
          <Typography
            variant='subtitle2'
            sx={{ mb: 1 }}
          >
            {i18n.t('gis.spatial_page.result')}
            {result.execution_time_ms !== undefined
              ? ` · ${i18n.t('gis.spatial_page.execution_time')} ${result.execution_time_ms}ms`
              : ''}
          </Typography>
          <Box
            component='pre'
            sx={{
              m: 0,
              p: 1.5,
              bgcolor: 'action.hover',
              borderRadius: 'var(--radius-sm, 4px)',
              maxHeight: 420,
              overflow: 'auto',
              fontSize: designTokens.typography.fontSize.xs,
            }}
          >
            {JSON.stringify(result.result, null, 2)}
          </Box>
        </Paper>
      ) : null}
    </PageContainer>
  );
};

export default SpatialAnalysisPage;
