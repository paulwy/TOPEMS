import React, { useMemo } from 'react';
import { BottomNavigation, BottomNavigationAction, Paper, useTheme, Badge } from '@mui/material';
import { Home, ListTodo, ScanLine, CheckSquare, User } from 'lucide-react';
import { designTokens } from '@topems/tokens';
import i18n from '@/i18n';
import { useQuery } from '@tanstack/react-query';
import apiClient from '@/api/client';

export interface TabItem {
  id: string;
  label: string;
  icon: React.ReactNode;
  badge?: number;
}

interface BottomTabBarProps {
  tabs: TabItem[];
  activeTab: string;
  onChange?: (tabId: string) => void;
}

const defaultTabs: TabItem[] = [
  {
    id: 'home',
    label: i18n.t('shared.bottom_tab_bar.k0'),
    icon: <Home size={22} />,
  },
  {
    id: 'tasks',
    label: i18n.t('shared.bottom_tab_bar.k1'),
    icon: <ListTodo size={22} />,
  },
  {
    id: 'scan',
    label: i18n.t('shared.bottom_tab_bar.k2'),
    icon: <ScanLine size={22} />,
  },
  {
    id: 'approval',
    label: i18n.t('shared.bottom_tab_bar.k3'),
    icon: <CheckSquare size={22} />,
  },
  {
    id: 'profile',
    label: i18n.t('shared.bottom_tab_bar.k4'),
    icon: <User size={22} />,
  },
];

export const BottomTabBar: React.FC<BottomTabBarProps> = ({
  tabs = defaultTabs,
  activeTab,
  onChange,
}) => {
  const theme = useTheme();

  // 审批角标取真实待办数（GET /api/core/flow/tasks/my/count），不再写死 3
  const { data: pendingCount } = useQuery({
    queryKey: ['mobile', 'flow', 'pending-count'],
    queryFn: async () => {
      const res = await apiClient.workflow.get('/tasks/my/count');
      return Number(res?.data) || 0;
    },
    staleTime: 60 * 1000,
  });

  const resolvedTabs = useMemo(
    () =>
      tabs.map((tab) =>
        tab.id === 'approval' && pendingCount && pendingCount > 0
          ? { ...tab, badge: pendingCount }
          : tab
      ),
    [tabs, pendingCount]
  );

  const handleChange = (_event: React.SyntheticEvent, newValue: string) => {
    onChange?.(newValue);
  };

  return (
    <Paper
      className='bottom-tab-bar'
      sx={{
        boxShadow: 'var(--elevation-panel)',
        position: 'fixed',
        bottom: 0,
        left: 0,
        right: 0,
        zIndex: theme.zIndex.appBar,
        borderRadius: 0,
        borderTop: 1,
        borderColor: 'divider',
        paddingBottom: 'env(safe-area-inset-bottom, 0px)',
      }}
    >
      <BottomNavigation
        value={activeTab}
        onChange={handleChange}
        sx={{
          height: 56,
          '& .MuiBottomNavigationAction-root': {
            minWidth: 0,
            padding: `${designTokens.spacing.sm} 0`,
            minHeight: 56,
          },
          '& .MuiBottomNavigationAction-label': {
            fontSize: designTokens.typography.fontSize.scale['0.7rem'],
            mt: 0.5,
          },
        }}
      >
        {resolvedTabs.map((tab) => (
          <BottomNavigationAction
            key={tab.id}
            value={tab.id}
            label={tab.label}
            icon={
              tab.badge !== undefined && tab.badge > 0 ? (
                <Badge
                  badgeContent={tab.badge}
                  color='error'
                  sx={{
                    '& .MuiBadge-badge': {
                      fontSize: designTokens.typography.fontSize.scale['0.6rem'],
                      height: 16,
                      minWidth: 16,
                      padding: `0 ${designTokens.spacing.xs}px`,
                    },
                  }}
                >
                  {tab.icon}
                </Badge>
              ) : (
                tab.icon
              )
            }
          />
        ))}
      </BottomNavigation>
    </Paper>
  );
};

export default BottomTabBar;
