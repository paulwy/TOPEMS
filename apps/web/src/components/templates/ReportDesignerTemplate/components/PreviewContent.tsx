import React from 'react';
import { Box, Typography, Paper } from '@mui/material';
import { BarChart3 } from 'lucide-react';
import type { LayoutConfig, SelectedField } from '../types';
import { designTokens } from '@topems/tokens';
import i18n from '@/i18n';

interface PreviewContentProps {
  layout: LayoutConfig;
  selectedFields: SelectedField[];
  previewData: Record<string, unknown>[];
}

export const PreviewContent: React.FC<PreviewContentProps> = ({
  layout,
  selectedFields,
  previewData,
}) => {
  const renderPreviewTable = () => {
    const visibleFields = selectedFields.filter((f) => f.visible);
    if (visibleFields.length === 0) return null;

    return (
      <Paper sx={{ borderRadius: 'var(--radius-sm, 4px)', overflow: 'hidden' }}>
        {layout.showHeader && (
          <Box
            sx={{
              display: 'grid',
              gridTemplateColumns: visibleFields.map(() => '1fr').join(' '),
              px: 2,
              py: 1.5,
              bgcolor: 'var(--surface-2)',
              fontWeight: 600,
            }}
          >
            {visibleFields.map((field) => (
              <Typography
                key={field.fieldId}
                variant='body2'
                sx={{ color: 'grey.600' }}
              >
                {field.label}
              </Typography>
            ))}
          </Box>
        )}
        <Box sx={{ maxHeight: 300, overflowY: 'auto' }}>
          {previewData
            .slice(0, layout.pagination ? layout.pageSize : previewData.length)
            .map((row, idx) => (
              <Box
                key={idx}
                sx={{
                  display: 'grid',
                  gridTemplateColumns: visibleFields.map(() => '1fr').join(' '),
                  px: 2,
                  py: 1.5,
                  borderBottom: idx < previewData.length - 1 ? 1 : 0,
                  borderColor: 'divider',
                  '&:hover': { bgcolor: 'var(--surface-2)' },
                }}
              >
                {visibleFields.map((field) => (
                  <Typography
                    key={field.fieldId}
                    variant='body2'
                  >
                    {(row[field.fieldName] as React.ReactNode) || '-'}
                  </Typography>
                ))}
              </Box>
            ))}
        </Box>
        {layout.showFooter && (
          <Box sx={{ px: 2, py: 1.5, bgcolor: 'var(--surface-2)', textAlign: 'right' }}>
            <Typography
              variant='caption'
              sx={{ color: 'text.secondary' }}
            >
              {i18n.t('components.preview_content.k0')} {previewData.length}{' '}
              {i18n.t('components.preview_content.k1')}
            </Typography>
          </Box>
        )}
      </Paper>
    );
  };

  const renderPreviewChart = () => {
    const xField = selectedFields.find((f) => f.fieldId === layout.chart?.xAxisField);
    const yFields = (layout.chart?.yAxisFields || [])
      .map((id) => selectedFields.find((f) => f.fieldId === id))
      .filter(Boolean) as SelectedField[];

    if (!xField || yFields.length === 0) {
      return (
        <Box
          sx={{
            p: 6,
            textAlign: 'center',
            bgcolor: 'var(--surface-2)',
            borderRadius: 'var(--radius-sm, 4px)',
          }}
        >
          <BarChart3 sx={{ width: 48, height: 48, color: 'grey.300', mx: 'auto', mb: 2 }} />
          <Typography
            variant='body1'
            sx={{ color: 'grey.400' }}
          >
            {i18n.t('components.preview_content.k0')}
          </Typography>
        </Box>
      );
    }

    const chartColors = [
      designTokens.colors.secondary.dark,
      designTokens.colors.orange[500],
      designTokens.colors.success.dark,
      designTokens.colors.error.main,
      designTokens.colors.secondary.main,
    ];

    return (
      <Paper sx={{ p: 3, borderRadius: 'var(--radius-sm, 4px)' }}>
        <Box
          sx={{
            height: 300,
            display: 'flex',
            alignItems: 'flex-end',
            justifyContent: 'space-around',
            gap: 1,
          }}
        >
          {previewData.slice(0, 5).map((row, idx) => (
            <Box
              key={idx}
              sx={{ flex: 1, display: 'flex', flexDirection: 'column', alignItems: 'center' }}
            >
              <Typography
                variant='caption'
                sx={{ mb: 1, color: 'grey.600' }}
              >
                {row[xField.fieldName] as React.ReactNode}
              </Typography>
              <Box
                sx={{
                  flex: 1,
                  display: 'flex',
                  alignItems: 'flex-end',
                  gap: 2,
                  width: '100%',
                  justifyContent: 'center',
                }}
              >
                {yFields.map((yField, yIdx) => {
                  const value = (row[yField.fieldName] as number) || 0;
                  const maxValue = Math.max(
                    ...previewData.map((r) => (r[yField.fieldName] as number) || 0),
                    1
                  );
                  const height = ((value as number) / maxValue) * 100;
                  return (
                    <Box
                      key={yIdx}
                      sx={{
                        width: 20,
                        height: `${height}%`,
                        bgcolor: chartColors[yIdx % chartColors.length],
                        borderRadius: '4px 4px 0 0',
                        minHeight: 10,
                        transition: 'height var(--duration-slow)',
                      }}
                    />
                  );
                })}
              </Box>
            </Box>
          ))}
        </Box>
        {layout.chart?.showLegend && yFields.length > 1 && (
          <Box sx={{ mt: 3, display: 'flex', justifyContent: 'center', gap: 3 }}>
            {yFields.map((yField, idx) => (
              <Box
                key={idx}
                sx={{ display: 'flex', alignItems: 'center', gap: 1 }}
              >
                <Box
                  sx={{
                    width: 12,
                    height: 12,
                    bgcolor: chartColors[idx % chartColors.length],
                    borderRadius: 'var(--radius-lg, 12px)',
                  }}
                />
                <Typography variant='caption'>{yField.label}</Typography>
              </Box>
            ))}
          </Box>
        )}
      </Paper>
    );
  };

  const renderPreviewCards = () => {
    const visibleFields = selectedFields.filter((f) => f.visible);
    if (visibleFields.length === 0) return null;

    return (
      <Box
        sx={{
          display: 'grid',
          gridTemplateColumns: `repeat(${layout.columns}, 1fr)`,
          gap: 2,
        }}
      >
        {previewData
          .slice(0, layout.pagination ? layout.pageSize : previewData.length)
          .map((row, idx) => (
            <Paper
              key={idx}
              sx={{ p: 2, borderRadius: 'var(--radius-sm, 4px)' }}
            >
              {visibleFields.map((field) => (
                <Box
                  key={field.fieldId}
                  sx={{ mb: 1 }}
                >
                  <Typography
                    variant='caption'
                    sx={{ color: 'text.secondary' }}
                  >
                    {field.label}
                  </Typography>
                  <Typography
                    variant='body2'
                    sx={{ fontWeight: 500 }}
                  >
                    {(row[field.fieldName] as React.ReactNode) || '-'}
                  </Typography>
                </Box>
              ))}
            </Paper>
          ))}
      </Box>
    );
  };

  switch (layout.type) {
    case 'chart':
      return renderPreviewChart();
    case 'card':
      return renderPreviewCards();
    default:
      return renderPreviewTable();
  }
};
