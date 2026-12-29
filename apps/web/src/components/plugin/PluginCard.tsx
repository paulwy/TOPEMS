import { designTokens } from '@topems/tokens';
import React, { useState } from 'react';
import {
  Package,
  Download,
  CheckCircle,
  ShoppingCart,
  ExternalLink,
  Loader2,
  Star,
} from 'lucide-react';
import i18n from '@/i18n';
import { Card, CardContent, Typography, Button, Chip, Box } from '@mui/material';
import type { Plugin } from '@/api/plugin';
import { usePluginStore } from '@/store/pluginStore';
import { useNotificationStore } from '@/store';
import { PluginRating } from './PluginRating';

interface PluginCardProps {
  plugin: Plugin;
  healthStatus?: boolean;
  onViewDetails?: () => void;
  variant?: 'grid' | 'list';
}

export const PluginCard: React.FC<PluginCardProps> = ({
  plugin,
  healthStatus,
  onViewDetails,
  variant = 'grid',
}) => {
  const { installPlugin, isPluginInstalled } = usePluginStore();
  const addNotification = useNotificationStore((state) => state.addNotification);
  const [isInstalling, setIsInstalling] = useState(false);
  const installed = isPluginInstalled(plugin.code);

  const handleInstall = async () => {
    setIsInstalling(true);
    try {
      const success = await installPlugin(plugin.code);
      if (success) {
        addNotification({
          title: i18n.t('components.plugin_card.k0'),
          message: `${plugin.name} ${i18n.t('components.plugin_card.k0')}`,
          type: 'success',
        });
      } else {
        addNotification({
          title: i18n.t('components.plugin_card.k1'),
          message: i18n.t('components.plugin_card.k2'),
          type: 'error',
        });
      }
    } catch (error: unknown) {
      const err = error as { message?: string };
      addNotification({
        title: i18n.t('components.plugin_card.k3'),
        message: err.message || i18n.t('components.plugin_card.k4'),
        type: 'error',
      });
    } finally {
      setIsInstalling(false);
    }
  };

  if (variant === 'list') {
    return (
      <Card
        sx={{
          '&:hover': { boxShadow: 'var(--elevation-card-hover)' },
          transition: 'box-shadow var(--duration-slow) ease',
          borderRadius: 'var(--radius-lg, 12px)',
        }}
      >
        <CardContent>
          <Box sx={{ display: 'flex', alignItems: 'center', gap: 4 }}>
            <Box
              sx={{
                width: 56,
                height: 56,
                borderRadius: 'var(--radius-lg, 12px)',
                flexShrink: 0,
                background: `linear-gradient(135deg, ${designTokens.colors.primary.light} 0%, ${designTokens.colors.primary.main} 100%)`,
                display: 'flex',
                alignItems: 'center',
                justifyContent: 'center',
              }}
            >
              <Package
                sx={{
                  width: 28,
                  height: 28,
                  color: 'common.white',
                }}
              />
            </Box>

            <Box sx={{ flexGrow: 1, minWidth: 0 }}>
              <Box sx={{ display: 'flex', alignItems: 'center', gap: 2, mb: 1 }}>
                <Typography
                  variant='h6'
                  sx={{ fontWeight: 'bold' }}
                >
                  {plugin.name}
                </Typography>
                <Chip
                  label={`v${plugin.version}`}
                  size='small'
                  variant='outlined'
                />
                {healthStatus !== undefined && (
                  <Box
                    sx={{
                      width: 10,
                      height: 10,
                      borderRadius: '50%',
                      bgcolor: healthStatus ? 'success.main' : 'error.main',
                    }}
                  />
                )}
                {plugin.is_featured && (
                  <Chip
                    icon={<Star sx={{ width: 12, height: 12 }} />}
                    label={i18n.t('components.plugin_card.k5')}
                    size='small'
                    color='warning'
                  />
                )}
              </Box>
              <Typography
                variant='body2'
                color='textSecondary'
                sx={{ mb: 2 }}
              >
                {plugin.description || i18n.t('components.plugin_card.k6')}
              </Typography>
              <Box sx={{ display: 'flex', flexWrap: 'wrap', gap: 1 }}>
                {plugin.tags?.slice(0, 5).map((tag) => (
                  <Chip
                    key={tag}
                    label={tag}
                    size='small'
                    variant='outlined'
                    sx={{ fontSize: 'var(--type-xs)' }}
                  />
                ))}
              </Box>
            </Box>

            <Box sx={{ display: 'flex', flexDirection: 'column', gap: 2, alignItems: 'flex-end' }}>
              <PluginRating
                value={plugin.rating || 0}
                count={plugin.rating_count}
              />
              <Box sx={{ display: 'flex', alignItems: 'center', gap: 1 }}>
                <Download sx={{ width: 16, height: 16, color: 'grey.400' }} />
                <Typography
                  variant='body2'
                  color='textSecondary'
                >
                  {plugin.install_count?.toLocaleString() || 0}
                </Typography>
              </Box>
              <Box sx={{ display: 'flex', gap: 2, minWidth: 200 }}>
                <Button
                  variant='outlined'
                  size='small'
                  onClick={onViewDetails}
                  startIcon={<ExternalLink sx={{ width: 16, height: 16 }} />}
                >
                  {i18n.t('components.plugin_card.k1')}
                </Button>
                {installed ? (
                  <Button
                    variant='contained'
                    size='small'
                    disabled
                    startIcon={<CheckCircle sx={{ width: 16, height: 16 }} />}
                  >
                    {i18n.t('components.plugin_card.k2')}
                  </Button>
                ) : (
                  <Button
                    variant='contained'
                    size='small'
                    onClick={handleInstall}
                    disabled={isInstalling}
                    startIcon={
                      isInstalling ? (
                        <Loader2
                          sx={{
                            width: 16,
                            height: 16,
                            animation: 'spin var(--motion-spin) linear infinite',
                          }}
                        />
                      ) : (
                        <ShoppingCart sx={{ width: 16, height: 16 }} />
                      )
                    }
                  >
                    {isInstalling
                      ? i18n.t('components.plugin_card.k3')
                      : plugin.is_free
                        ? i18n.t('components.plugin_card.k8')
                        : i18n.t('components.plugin_card.k7')}
                  </Button>
                )}
              </Box>
            </Box>
          </Box>
        </CardContent>
      </Card>
    );
  }

  return (
    <Card
      sx={{
        height: '100%',
        display: 'flex',
        flexDirection: 'column',
        '&:hover': { boxShadow: 'var(--elevation-card-hover)' },
        transition: 'box-shadow var(--duration-slow) ease',
        borderRadius: 'var(--radius-lg, 12px)',
      }}
    >
      <CardContent sx={{ display: 'flex', flexDirection: 'column', height: '100%' }}>
        <Box
          sx={{ display: 'flex', alignItems: 'flex-start', justifyContent: 'space-between', mb: 3 }}
        >
          <Box sx={{ display: 'flex', alignItems: 'center', gap: 2 }}>
            <Box
              sx={{
                width: 48,
                height: 48,
                borderRadius: 'var(--radius-lg, 12px)',
                background: `linear-gradient(135deg, ${designTokens.colors.primary.light} 0%, ${designTokens.colors.primary.main} 100%)`,
                display: 'flex',
                alignItems: 'center',
                justifyContent: 'center',
              }}
            >
              <Package
                sx={{
                  width: 24,
                  height: 24,
                  color: 'common.white',
                }}
              />
            </Box>
            <Box>
              <Typography
                variant='h6'
                sx={{ fontWeight: 'bold' }}
              >
                {plugin.name}
              </Typography>
              <Typography
                variant='body2'
                color='textSecondary'
              >
                v{plugin.version}
              </Typography>
            </Box>
          </Box>
          {healthStatus !== undefined && (
            <Box
              sx={{
                width: 12,
                height: 12,
                borderRadius: '50%',
                bgcolor: healthStatus ? 'success.main' : 'error.main',
              }}
            />
          )}
        </Box>

        {plugin.is_featured && (
          <Box sx={{ mb: 2 }}>
            <Chip
              icon={<Star sx={{ width: 12, height: 12 }} />}
              label={i18n.t('components.plugin_card.k9')}
              size='small'
              color='warning'
            />
          </Box>
        )}

        <Typography
          variant='body2'
          color='textSecondary'
          sx={{ mb: 3, flexGrow: 1 }}
        >
          {plugin.description || i18n.t('components.plugin_card.k10')}
        </Typography>

        <Box sx={{ display: 'flex', flexWrap: 'wrap', gap: 1, mb: 3 }}>
          {plugin.tags?.slice(0, 3).map((tag) => (
            <Chip
              key={tag}
              label={tag}
              size='small'
              variant='outlined'
              sx={{ fontSize: 10 }}
            />
          ))}
        </Box>

        <Box sx={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', mb: 3 }}>
          <PluginRating
            value={plugin.rating || 0}
            count={plugin.rating_count}
          />
          <Box sx={{ display: 'flex', alignItems: 'center', gap: 1 }}>
            <Download sx={{ width: 16, height: 16, color: 'grey.400' }} />
            <Typography
              variant='body2'
              color='textSecondary'
            >
              {plugin.install_count?.toLocaleString() || 0}
            </Typography>
          </Box>
        </Box>

        <Box sx={{ display: 'flex', gap: 2 }}>
          <Button
            variant='outlined'
            size='small'
            fullWidth
            onClick={onViewDetails}
            startIcon={<ExternalLink sx={{ width: 16, height: 16 }} />}
          >
            {i18n.t('components.plugin_card.k4')}
          </Button>
          {installed ? (
            <Button
              variant='contained'
              size='small'
              fullWidth
              disabled
              startIcon={<CheckCircle sx={{ width: 16, height: 16 }} />}
            >
              {i18n.t('components.plugin_card.k5')}
            </Button>
          ) : (
            <Button
              variant='contained'
              size='small'
              fullWidth
              onClick={handleInstall}
              disabled={isInstalling}
              startIcon={
                isInstalling ? (
                  <Loader2
                    sx={{
                      width: 16,
                      height: 16,
                      animation: 'spin var(--motion-spin) linear infinite',
                    }}
                  />
                ) : (
                  <ShoppingCart sx={{ width: 16, height: 16 }} />
                )
              }
            >
              {isInstalling
                ? i18n.t('components.plugin_card.k6')
                : plugin.is_free
                  ? i18n.t('components.plugin_card.k12')
                  : i18n.t('components.plugin_card.k11')}
            </Button>
          )}
        </Box>
      </CardContent>
    </Card>
  );
};

export default PluginCard;
