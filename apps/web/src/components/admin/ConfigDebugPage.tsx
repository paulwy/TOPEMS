import { designTokens } from '@topems/tokens';
import React from 'react';
import styles from './ConfigDebugPage.module.css';
import { Box, Paper, Typography, CardContent, CardHeader, useTheme } from '@mui/material';
import { Server, Database, Code } from 'lucide-react';
import config from '../../config/runtime';
import { SettingsPageTemplate, type SettingSection } from '@/components/templates';
import i18n from '@/i18n';
import { semanticTileSx } from '@/theme/semanticTile';

const ConfigDebugPage: React.FC = () => {
  const theme = useTheme();
  const sections: SettingSection[] = [
    {
      id: 'services',
      title: i18n.t('admin.config_debug_page.k0'),
      description: i18n.t('admin.config_debug_page.k1'),
      icon: <Server className={styles.il1} />,
      color: 'primary',
      fields: [],
    },
    {
      id: 'api',
      title: i18n.t('pages.config_debug_page.api_0'),
      description: i18n.t('pages.config_debug_page.api_1'),
      icon: <Database className={styles.il2} />,
      color: 'success',
      fields: [],
    },
    {
      id: 'env',
      title: i18n.t('admin.config_debug_page.k2'),
      description: i18n.t('admin.config_debug_page.k3'),
      icon: <Code className={styles.il3} />,
      color: 'warning',
      fields: [],
    },
  ];
  return (
    <SettingsPageTemplate
      title={i18n.t('admin.config_debug_page.k4')}
      subtitle={i18n.t('admin.config_debug_page.k5')}
      sections={sections}
      showSaveButton={false}
      showResetButton={false}
    >
      <Box sx={{ mt: 2 }}>
        <Paper sx={{ borderRadius: 'var(--radius-lg, 12px)', mb: 3, overflow: 'hidden' }}>
          <CardHeader
            title={
              <Box sx={{ display: 'flex', alignItems: 'center', gap: 1.5 }}>
                <Box
                  sx={{
                    width: 36,
                    height: 36,
                    borderRadius: 'var(--radius-sm, 4px)',
                    display: 'flex',
                    alignItems: 'center',
                    justifyContent: 'center',
                    ...semanticTileSx('primary', 0.14),
                  }}
                >
                  <Server className={styles.il4} />
                </Box>
                <Box>
                  <Typography
                    variant='subtitle1'
                    sx={{ fontWeight: 600 }}
                  >
                    {i18n.t('pages.config_debug_page.k0')}
                  </Typography>
                  <Typography
                    variant='caption'
                    color='text.secondary'
                  >
                    {i18n.t('pages.config_debug_page.k1')}
                  </Typography>
                </Box>
              </Box>
            }
          />
          <CardContent>
            <pre
              style={{
                backgroundColor: theme.palette.grey[900],
                color: theme.palette.grey[200],
                padding: 16,
                borderRadius: 'var(--radius-md, 8px)',
                overflow: 'auto',
                fontSize: designTokens.typography.fontSize.sm,
              }}
            >
              {JSON.stringify(config.services, null, 2)}
            </pre>
          </CardContent>
        </Paper>
        <Paper sx={{ borderRadius: 'var(--radius-lg, 12px)', mb: 3, overflow: 'hidden' }}>
          <CardHeader
            title={
              <Box sx={{ display: 'flex', alignItems: 'center', gap: 1.5 }}>
                <Box
                  sx={{
                    width: 36,
                    height: 36,
                    borderRadius: 'var(--radius-sm, 4px)',
                    display: 'flex',
                    alignItems: 'center',
                    justifyContent: 'center',
                    ...semanticTileSx('success', 0.14),
                  }}
                >
                  <Database className={styles.il5} />
                </Box>
                <Box>
                  <Typography
                    variant='subtitle1'
                    sx={{ fontWeight: 600 }}
                  >
                    {i18n.t('pages.config_debug_page.api_2')}
                  </Typography>
                  <Typography
                    variant='caption'
                    color='text.secondary'
                  >
                    {i18n.t('pages.config_debug_page.api_3')}
                  </Typography>
                </Box>
              </Box>
            }
          />
          <CardContent>
            <pre
              style={{
                backgroundColor: theme.palette.grey[900],
                color: theme.palette.grey[200],
                padding: 16,
                borderRadius: 'var(--radius-md, 8px)',
                overflow: 'auto',
                fontSize: designTokens.typography.fontSize.sm,
              }}
            >
              {JSON.stringify(config.api, null, 2)}
            </pre>
          </CardContent>
        </Paper>
        <Paper sx={{ borderRadius: 'var(--radius-lg, 12px)', overflow: 'hidden' }}>
          <CardHeader
            title={
              <Box sx={{ display: 'flex', alignItems: 'center', gap: 1.5 }}>
                <Box
                  sx={{
                    width: 36,
                    height: 36,
                    borderRadius: 'var(--radius-sm, 4px)',
                    display: 'flex',
                    alignItems: 'center',
                    justifyContent: 'center',
                    ...semanticTileSx('warning', 0.14),
                  }}
                >
                  <Code className={styles.il6} />
                </Box>
                <Box>
                  <Typography
                    variant='subtitle1'
                    sx={{ fontWeight: 600 }}
                  >
                    {i18n.t('pages.config_debug_page.k4')}
                  </Typography>
                  <Typography
                    variant='caption'
                    color='text.secondary'
                  >
                    {i18n.t('pages.config_debug_page.k5')}
                  </Typography>
                </Box>
              </Box>
            }
          />
          <CardContent>
            <pre
              style={{
                backgroundColor: theme.palette.grey[900],
                color: theme.palette.grey[200],
                padding: 16,
                borderRadius: 'var(--radius-md, 8px)',
                overflow: 'auto',
                fontSize: designTokens.typography.fontSize.sm,
                fontFamily: 'monospace',
              }}
            >
              {typeof import.meta !== 'undefined' && import.meta.env
                ? Object.entries(import.meta.env)
                    .filter(([key]) => key.startsWith('VITE_'))
                    .map(([key, value]) => `${key}=${value}`)
                    .join('\n')
                : 'import.meta.env not available'}
            </pre>
          </CardContent>
        </Paper>
      </Box>
    </SettingsPageTemplate>
  );
};
export default ConfigDebugPage;
