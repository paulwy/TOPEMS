import { designTokens } from '@topems/tokens';
import styles from './MobileNav.module.css';
import React, { useState, useCallback, useEffect } from 'react';
import {
  Box,
  Drawer,
  List,
  ListItem,
  ListItemButton,
  ListItemIcon,
  Collapse,
  Divider,
  IconButton,
  Typography,
  useMediaQuery,
  useTheme,
} from '@mui/material';
import { alpha } from '@mui/material/styles';
import i18n from '@/i18n';
import { Home, Bell, ChevronRight, X, Menu, Lightbulb, HelpCircle, Search } from 'lucide-react';
import { useNavigate, useLocation } from 'react-router-dom';
import { usePermission } from '../../hooks/usePermission';
import { navigationRegistryV2 } from '../../lib/navigation';
import type { NavItem } from '../../lib/navigation/types';
import { lucideIcons } from '../../lib/iconMapping';
import { DASHBOARD_PATHS } from '@/routes/dashboard';
import { AI_PATHS } from '@/module-configs/ai/config';
import { NOTIFICATION_PATHS } from '@/module-configs/notification/config';
import { writeAICopilotContext } from '@/lib/ai/copilotContext';

function getNavigablePath(path: string): string | null {
  if (!path) return null;
  if (path.includes(':id')) {
    const segments = path.split('/').filter(Boolean);
    const paramIndex = segments.findIndex((s) => s.startsWith(':'));
    if (paramIndex > 0) {
      return `/${segments.slice(0, paramIndex).join('/')}`;
    }
    return null;
  }
  return path;
}

const getIcon = (iconName?: string): React.ReactNode => {
  if (!iconName) return <Home size={20} />;
  const Icon = lucideIcons[iconName];
  if (!Icon) return <Home size={20} />;
  return <Icon size={20} />;
};

interface MobileNavProps {
  open: boolean;
  onClose: () => void;
  onOpen: () => void;
}

export const MobileNav: React.FC<MobileNavProps> = ({ open, onClose, onOpen }) => {
  const navigate = useNavigate();
  const location = useLocation();
  const { checkPermission } = usePermission();
  const theme = useTheme();
  const isTablet = useMediaQuery(theme.breakpoints.up('md'));

  const [expandedItems, setExpandedItems] = useState<Set<string>>(new Set());
  const [navItems, setNavItems] = useState<NavItem[]>([]);
  const [searchQuery, setSearchQuery] = useState('');

  useEffect(() => {
    const topNavItems = navigationRegistryV2.getTopNavItems(checkPermission);
    setNavItems(topNavItems);

    const handleUpdate = () => {
      setNavItems(navigationRegistryV2.getTopNavItems(checkPermission));
    };

    navigationRegistryV2.emitter.on('navigationUpdated', handleUpdate);
    return function cleanup() {
      navigationRegistryV2.emitter.off('navigationUpdated', handleUpdate);
    };
  }, [checkPermission]);

  const toggleExpand = useCallback((code: string) => {
    setExpandedItems((prev) => {
      const next = new Set(prev);
      if (next.has(code)) {
        next.delete(code);
      } else {
        next.add(code);
      }
      return next;
    });
  }, []);

  const handleItemClick = useCallback(
    (item: NavItem) => {
      if (item.children && !item.path) {
        toggleExpand(item.code);
      } else if (item.path) {
        const navigablePath = getNavigablePath(item.path);
        if (navigablePath) {
          navigate(navigablePath);
          onClose();
        }
      }
    },
    [navigate, onClose, toggleExpand]
  );

  const renderNavItem = (item: NavItem, depth: number = 0) => {
    const hasChildren = item.children && item.children.length > 0;
    const isExpanded = expandedItems.has(item.code);
    const isActive =
      item.path === location.pathname ||
      (item.path && location.pathname.startsWith(`${item.path}/`));
    const icon = getIcon(item.icon);

    return (
      <React.Fragment key={item.code + depth}>
        <ListItem
          disablePadding
          sx={{ display: 'block' }}
        >
          <ListItemButton
            onClick={() => handleItemClick(item)}
            sx={{
              pl: 2 + depth * 2,
              py: 1.75,
              backgroundColor: isActive ? 'primary.50' : 'transparent',
              borderLeft: isActive ? '3px solid' : '3px solid transparent',
              borderColor: isActive ? 'primary.main' : 'transparent',
              transition: 'all var(--duration-normal) ease-in-out',
              position: 'relative',
              '&:hover': {
                backgroundColor: isActive ? 'primary.50' : 'action.hover',
                transform: 'translateX(2px)',
              },
            }}
          >
            <ListItemIcon sx={{ minWidth: 40 }}>
              <Box
                sx={{
                  width: 32,
                  height: 32,
                  borderRadius: 'var(--radius-md, 8px)',
                  backgroundColor: isActive ? 'primary.main' : 'grey.100',
                  display: 'flex',
                  alignItems: 'center',
                  justifyContent: 'center',
                  transition: 'all var(--duration-normal) ease-in-out',
                  color: isActive ? 'common.white' : 'text.secondary',
                }}
              >
                {icon}
              </Box>
            </ListItemIcon>
            <Typography
              sx={{
                fontWeight: isActive ? 600 : 500,
                color: isActive ? 'primary.main' : 'text.primary',
                fontSize: designTokens.typography.fontSize.scale['0.95rem'],
                flex: 1,
              }}
            >
              {item.label}
            </Typography>
            {hasChildren && (
              <Box
                sx={{
                  display: 'flex',
                  alignItems: 'center',
                  transform: isExpanded ? 'rotate(90deg)' : 'rotate(0deg)',
                  transition: 'transform var(--duration-base) ease-in-out',
                  color: 'text.secondary',
                }}
              >
                <ChevronRight size={18} />
              </Box>
            )}
          </ListItemButton>
        </ListItem>

        {hasChildren && (
          <Collapse
            in={isExpanded}
            timeout='auto'
            unmountOnExit
          >
            <List
              component='div'
              disablePadding
            >
              {(item.children as NavItem[]).map((child) => renderNavItem(child, depth + 1))}
            </List>
          </Collapse>
        )}
      </React.Fragment>
    );
  };

  return (
    <>
      <IconButton
        onClick={onOpen}
        sx={{
          display: { xs: 'flex', lg: 'none' },
          ml: 1,
        }}
        aria-label={i18n.t('components.mobile_nav.k0')}
      >
        <Menu size={24} />
      </IconButton>

      <Drawer
        anchor='left'
        open={open}
        onClose={onClose}
        variant={isTablet ? 'persistent' : 'temporary'}
        sx={{
          '& .MuiDrawer-paper': {
            width: isTablet ? 280 : 320,
            maxWidth: '90vw',
            height: '100vh',
            top: 56,
            paddingTop: 0,
            borderRadius: isTablet ? 0 : 0,
            boxShadow: `0 8px 32px ${alpha(theme.palette.common.black, 0.15)}`,
          },
        }}
      >
        <Box
          sx={{
            p: 2,
            display: 'flex',
            alignItems: 'center',
            justifyContent: 'space-between',
            borderBottom: 1,
            borderColor: 'divider',
            background: `linear-gradient(135deg, ${designTokens.colors.primary.main} 0%, ${designTokens.colors.secondary.main} 100%)`,
            color: 'common.white',
          }}
        >
          <Box sx={{ display: 'flex', alignItems: 'center', gap: 1.5 }}>
            <Box
              sx={{
                width: 32,
                height: 32,
                borderRadius: 'var(--radius-sm, 4px)',
                backgroundColor: 'action.disabledBackground',
                display: 'flex',
                alignItems: 'center',
                justifyContent: 'center',
              }}
            >
              <Typography sx={{ fontWeight: 700, fontSize: designTokens.typography.fontSize.sm }}>
                T
              </Typography>
            </Box>
            <Typography
              variant='subtitle1'
              sx={{ fontWeight: 600 }}
            >
              TOPEMS
            </Typography>
          </Box>
          <IconButton
            onClick={onClose}
            sx={{ color: 'common.white' }}
            aria-label={i18n.t('components.mobile_nav.k1')}
          >
            <X size={20} />
          </IconButton>
        </Box>

        <Box sx={{ p: 2, borderBottom: 1, borderColor: 'divider' }}>
          <Box
            sx={{
              display: 'flex',
              alignItems: 'center',
              backgroundColor: 'var(--surface-2)',
              borderRadius: 'var(--radius-sm, 4px)',
              px: 2,
              py: 1.25,
              gap: 1,
            }}
          >
            <Search className={styles.il1} />
            <input
              type='text'
              placeholder={i18n.t('components.mobile_nav.k0')}
              value={searchQuery}
              onChange={(e) => setSearchQuery(e.target.value)}
              style={{
                flex: 1,
                border: 'none',
                background: 'transparent',
                fontSize: designTokens.typography.fontSize.sm,
                outline: 'none',
                color: 'inherit',
              }}
            />
            {searchQuery && (
              <IconButton
                size='small'
                onClick={() => setSearchQuery('')}
                sx={{ p: 0, color: 'text.secondary' }}
                aria-label={i18n.t('components.mobile_nav.k2')}
              >
                <X size={14} />
              </IconButton>
            )}
          </Box>
        </Box>

        <Box sx={{ flex: 1, overflowY: 'auto', overflowX: 'hidden' }}>
          <List component='nav'>
            <ListItem disablePadding>
              <ListItemButton
                onClick={() => {
                  navigate(DASHBOARD_PATHS.dashboard);
                  onClose();
                }}
                sx={{
                  pl: 2,
                  py: 1.75,
                  backgroundColor:
                    location.pathname === DASHBOARD_PATHS.dashboard ? 'primary.50' : 'transparent',
                  borderLeft:
                    location.pathname === DASHBOARD_PATHS.dashboard
                      ? '3px solid'
                      : '3px solid transparent',
                  borderColor: 'primary.main',
                  transition: 'all var(--duration-normal) ease-in-out',
                  '&:hover': {
                    backgroundColor: 'action.hover',
                    transform: 'translateX(2px)',
                  },
                }}
              >
                <ListItemIcon sx={{ minWidth: 40 }}>
                  <Box
                    sx={{
                      width: 32,
                      height: 32,
                      borderRadius: 'var(--radius-md, 8px)',
                      backgroundColor:
                        location.pathname === DASHBOARD_PATHS.dashboard
                          ? 'primary.main'
                          : 'grey.100',
                      display: 'flex',
                      alignItems: 'center',
                      justifyContent: 'center',
                      transition: 'all var(--duration-normal) ease-in-out',
                      color:
                        location.pathname === DASHBOARD_PATHS.dashboard
                          ? 'common.white'
                          : 'text.secondary',
                    }}
                  >
                    <Home size={18} />
                  </Box>
                </ListItemIcon>
                <Typography
                  sx={{
                    fontWeight: location.pathname === DASHBOARD_PATHS.dashboard ? 600 : 500,
                    color:
                      location.pathname === DASHBOARD_PATHS.dashboard
                        ? 'primary.main'
                        : 'text.primary',
                    fontSize: designTokens.typography.fontSize.scale['0.95rem'],
                    flex: 1,
                  }}
                >
                  {i18n.t('components.mobile_nav.k1')}
                </Typography>
              </ListItemButton>
            </ListItem>
            <Divider sx={{ my: 1 }} />
            {navItems.map((item) => renderNavItem(item))}
          </List>
        </Box>

        <Box
          sx={{
            p: 2,
            borderTop: 1,
            borderColor: 'divider',
          }}
        >
          <Divider sx={{ mb: 1.5 }} />
          <Box sx={{ display: 'flex', justifyContent: 'space-around' }}>
            <IconButton
              size='small'
              onClick={() => {
                navigate(NOTIFICATION_PATHS.list);
                onClose();
              }}
              aria-label={i18n.t('components.mobile_nav.k3')}
            >
              <Bell size={20} />
            </IconButton>
            <IconButton
              size='small'
              onClick={() => {
                writeAICopilotContext({
                  pathname: location.pathname,
                  source: 'mobile-nav',
                  intent: 'chat',
                });
                navigate(AI_PATHS.root);
                onClose();
              }}
              aria-label={i18n.t('components.mobile_nav.k4')}
            >
              <Lightbulb size={20} />
            </IconButton>
            <IconButton
              size='small'
              onClick={() => {
                navigate(DASHBOARD_PATHS.help);
                onClose();
              }}
              aria-label={i18n.t('components.mobile_nav.k5')}
            >
              <HelpCircle size={20} />
            </IconButton>
          </Box>
        </Box>
      </Drawer>
    </>
  );
};

export default MobileNav;
