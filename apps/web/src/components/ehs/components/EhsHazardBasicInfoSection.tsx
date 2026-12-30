/**
 * @done V80 split
 * Basic info tab content: risk badge, category, location, severity/exposure/likelihood tiles, description.
 */
import { designTokens, LINE_HEIGHT } from '@topems/tokens';
import React, { useMemo } from 'react';
import { Box, Typography, useTheme } from '@mui/material';
import { Shield, MapPin } from 'lucide-react';
import { useTranslation } from 'react-i18next';
import { calculateRiskLevel } from '@/components/ehs';
import type { Hazard } from '@/api/ehs';

interface EhsHazardBasicInfoSectionProps {
  hazard: Hazard;
}

const EhsHazardBasicInfoSection: React.FC<EhsHazardBasicInfoSectionProps> = ({ hazard }) => {
  const theme = useTheme();
  const { t } = useTranslation();

  const content = useMemo(() => {
    if (!hazard) return null;
    const riskInfo = calculateRiskLevel(hazard.severity || 'medium', hazard.likelihood || 'medium');
    return (
      <Box sx={{ display: 'flex', flexDirection: 'column', gap: 3 }}>
        <Box
          sx={{ p: 2, border: 1, borderColor: 'divider', borderRadius: 'var(--radius-sm, 4px)' }}
        >
          <Typography
            variant='subtitle1'
            sx={{ fontWeight: 600, mb: 2 }}
          >
            {t('ehs.ehshazarddetailpage.basic_information')}
          </Typography>
          <Box sx={{ display: 'flex', alignItems: 'center', gap: 2 }}>
            <Box
              component={Shield}
              sx={{ fontSize: designTokens.typography.fontSize['5xl'], color: 'warning.600' }}
            />
            <Box>
              <Typography
                sx={{ color: 'warning.600', fontSize: designTokens.typography.fontSize.sm }}
              >
                {t('ehs.ehshazarddetailpage.basic_information')}
              </Typography>
              <Typography
                sx={{
                  fontSize: designTokens.typography.fontSize['2xl'],
                  fontWeight: 700,
                  mt: 0.5,
                  px: 2,
                  py: 1,
                  borderRadius: 'var(--radius-sm, 4px)',
                  bgcolor: riskInfo.bgColor,
                  color: riskInfo.color,
                  display: 'inline-block',
                }}
              >
                {t(
                  `ehs.ehs_hazard_detail_page.${
                    riskInfo.score >= 6 ? 'high' : riskInfo.score >= 3 ? 'medium' : 'low'
                  }_risk`
                )}
              </Typography>
            </Box>
          </Box>
        </Box>

        <Box sx={{ display: 'grid', gridTemplateColumns: '1fr 1fr', gap: 2 }}>
          <Box>
            <Typography
              sx={{ color: 'text.secondary', fontSize: designTokens.typography.fontSize.sm }}
            >
              {t('ehs.ehshazarddetailpage.hazard_category')}
            </Typography>
            <Typography sx={{ color: 'text.primary', mt: 0.5 }}>
              {hazard.category || '-'}
            </Typography>
          </Box>
          <Box>
            <Typography
              sx={{ color: 'text.secondary', fontSize: designTokens.typography.fontSize.sm }}
            >
              {t('ehs.ehshazarddetailpage.risk_level')}
            </Typography>
            <Typography sx={{ color: 'text.primary', mt: 0.5 }}>
              <Box
                component={MapPin}
                sx={{ fontSize: designTokens.typography.fontSize.base, mr: 0.5, display: 'inline' }}
              />
              {hazard.location || '-'}
            </Typography>
          </Box>
        </Box>

        <Box sx={{ display: 'grid', gridTemplateColumns: 'repeat(3, 1fr)', gap: 1.5 }}>
          <Box
            sx={{
              textAlign: 'center',
              p: 2,
              bgcolor: 'var(--surface-2)',
              borderLeft: '3px solid',
              borderColor: 'error.main',
              borderRadius: 'var(--radius-sm, 4px)',
            }}
          >
            <Typography sx={{ color: 'error.700', fontSize: designTokens.typography.fontSize.xs }}>
              {t('ehs.ehshazarddetailpage.critical_level')}
            </Typography>
            <Typography sx={{ fontWeight: 500, color: 'error.700', mt: 0.5 }}>
              {hazard.severity === 'high'
                ? t('ehs.ehs_hazard_detail_page.hazard_details')
                : hazard.severity === 'medium'
                  ? t('ehs.ehs_hazard_detail_page.hazard_details_3')
                  : t('ehs.ehs_hazard_detail_page.low')}
            </Typography>
          </Box>
          <Box
            sx={{
              textAlign: 'center',
              p: 2,
              bgcolor: 'var(--surface-2)',
              borderLeft: '3px solid',
              borderColor: 'warning.main',
              borderRadius: 'var(--radius-sm, 4px)',
            }}
          >
            <Typography
              sx={{
                color: theme.palette.yellow[600],
                fontSize: designTokens.typography.fontSize.xs,
              }}
            >
              {t('ehs.ehshazarddetailpage.exposure_level')}
            </Typography>
            <Typography sx={{ fontWeight: 500, color: theme.palette.yellow[700], mt: 0.5 }}>
              {hazard.exposure === 'high'
                ? t('ehs.ehs_hazard_detail_page.hazard_details')
                : hazard.exposure === 'medium'
                  ? t('ehs.ehs_hazard_detail_page.hazard_details_3')
                  : t('ehs.ehs_hazard_detail_page.low')}
            </Typography>
          </Box>
          <Box
            sx={{
              textAlign: 'center',
              p: 2,
              bgcolor: 'var(--surface-2)',
              borderLeft: '3px solid',
              borderColor: 'primary.main',
              borderRadius: 'var(--radius-sm, 4px)',
            }}
          >
            <Typography
              sx={{ color: 'primary.700', fontSize: designTokens.typography.fontSize.xs }}
            >
              {t('ehs.ehshazarddetailpage.likelihood')}
            </Typography>
            <Typography sx={{ fontWeight: 500, color: 'primary.700', mt: 0.5 }}>
              {hazard.likelihood === 'high'
                ? t('ehs.ehs_hazard_detail_page.hazard_details')
                : hazard.likelihood === 'medium'
                  ? t('ehs.ehs_hazard_detail_page.hazard_details_3')
                  : t('ehs.ehs_hazard_detail_page.low')}
            </Typography>
          </Box>
        </Box>

        <Box sx={{ pt: 2, borderTop: 1, borderColor: 'divider' }}>
          <Typography
            sx={{ color: 'text.secondary', fontSize: designTokens.typography.fontSize.sm }}
          >
            {t('ehs.ehshazarddetailpage.hazard_description')}
          </Typography>
          <Typography
            sx={{
              color: 'text.primary',
              mt: 0.5,
              fontSize: designTokens.typography.fontSize.sm,
              lineHeight: LINE_HEIGHT.relaxed,
            }}
          >
            {hazard.description || t('ehs.ehs_hazard_detail_page.description_1')}
          </Typography>
        </Box>
      </Box>
    );
  }, [hazard, t]);

  return <>{content}</>;
};

export default EhsHazardBasicInfoSection;
