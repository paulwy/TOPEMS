import { designTokens } from '@topems/tokens';
import React from 'react';
import { Box, IconButton, Typography } from '@mui/material';
import { Menu as MenuIcon } from 'lucide-react';
import { useNavigate } from 'react-router-dom';
import { DASHBOARD_PATHS } from '@/routes/dashboard';
import { gradientTextSx } from '@/theme/effects';
import i18n from '@/i18n';

interface HeaderLogoProps {
  showBackButton?: boolean;
  onBack?: () => void;
  title?: string;
  isMobileNav?: boolean;
  onMobileMenuOpen?: () => void;
}

export const HeaderLogo: React.FC<HeaderLogoProps> = ({
  showBackButton = false,
  onBack,
  title,
  isMobileNav = false,
  onMobileMenuOpen,
}) => {
  const navigate = useNavigate();

  return (
    <Box sx={{ display: 'flex', alignItems: 'center', gap: 1.5 }}>
      {showBackButton && onBack && (
        <IconButton
          size='small'
          onClick={onBack}
          sx={{ display: { sm: 'none' } }}
          aria-label={i18n.t('shared.header_logo.k0')}
        >
          <MenuIcon size={20} />
        </IconButton>
      )}

      <Box
        sx={{
          display: 'flex',
          alignItems: 'center',
          gap: 1.5,
          marginRight: 3,
          cursor: 'pointer',
        }}
        onClick={() => navigate(DASHBOARD_PATHS.dashboard)}
      >
        <Box
          className='app-header-logo'
          sx={{
            width: 36,
            height: 36,
            borderRadius: 'var(--radius-md, 8px)',
            background: `linear-gradient(135deg, ${designTokens.colors.primary.main} 0%, ${designTokens.colors.secondary.main} 100%)`,
            display: 'flex',
            alignItems: 'center',
            justifyContent: 'center',
          }}
        >
          <Typography
            sx={{
              color: 'common.white',
              fontWeight: 700,
              fontSize: designTokens.typography.fontSize.base,
            }}
          >
            T
          </Typography>
        </Box>
        <Typography
          variant='h6'
          className='app-header-title'
          sx={(theme) => ({
            ...gradientTextSx(theme),
            fontWeight: 700,
            display: { xs: 'none', sm: 'block' },
          })}
        >
          {title || 'TOPEMS'}
        </Typography>
      </Box>

      {isMobileNav && onMobileMenuOpen && (
        <IconButton
          onClick={onMobileMenuOpen}
          aria-label={i18n.t('shared.header_logo.k1')}
          sx={{
            width: 36,
            height: 36,
            '&:hover': { bgcolor: 'action.hover' },
          }}
        >
          <MenuIcon size={20} />
        </IconButton>
      )}
    </Box>
  );
};

export default HeaderLogo;
