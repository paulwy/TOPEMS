import { designTokens } from '@topems/tokens';
/**
 * Shared CommandPalette component
 * Extracted from apps/web with dependency decoupling.
 * A command palette dialog with search, keyboard navigation, and grouped results.
 *
 * Decoupled from:
 * - react-router-dom (useNavigate) -> replaced with onNavigate callback prop
 */
import React, { useState, useEffect, useRef, useCallback, useMemo } from 'react';
import i18next from 'i18next';
import {
  Box,
  Dialog,
  Typography,
  InputBase,
  List,
  ListItemButton,
  ListItemIcon,
  ListItemText,
  Divider,
  Chip,
  InputAdornment,
  useTheme,
} from '@mui/material';
import {
  Search,
  ArrowRight,
  FileText,
  Settings,
  Home,
  Users,
  LayoutDashboard,
  Zap,
} from 'lucide-react';

export interface CommandItem {
  id: string;
  label: string;
  description?: string;
  icon?: React.ReactNode;
  href?: string;
  action?: () => void;
  group?: string;
  keywords?: string[];
  shortcut?: string;
}

export interface CommandGroup {
  id: string;
  label: string;
  items: CommandItem[];
}

export interface CommandPaletteProps {
  open: boolean;
  onClose: () => void;
  commands?: CommandItem[];
  groups?: CommandGroup[];
  placeholder?: string;
  hotkey?: string;
  /**
   * Navigation handler for href-based commands (replaces react-router-dom useNavigate).
   * If not provided, href commands will be no-ops.
   */
  onNavigate?: (href: string) => void;
}

const defaultIcons: Record<string, React.ReactNode> = {
  page: <FileText size={18} />,
  settings: <Settings size={18} />,
  home: <Home size={18} />,
  users: <Users size={18} />,
  dashboard: <LayoutDashboard size={18} />,
  action: <Zap size={18} />,
};

function getIcon(item: CommandItem): React.ReactNode {
  if (item.icon) return item.icon;
  const group = item.group?.toLowerCase() || '';
  if (group.includes('page')) return defaultIcons.page;
  if (group.includes('setting')) return defaultIcons.settings;
  if (group.includes('home')) return defaultIcons.home;
  if (group.includes('user')) return defaultIcons.users;
  if (group.includes('dashboard')) return defaultIcons.dashboard;
  return defaultIcons.page;
}

export const CommandPalette: React.FC<CommandPaletteProps> = ({
  open,
  onClose,
  commands = [],
  groups = [],
  placeholder = i18next.t('components.command_palette.placeholder', {
    defaultValue: 'Search commands, pages or actions...',
  }),
  hotkey = 'Ctrl+K',
  onNavigate,
}) => {
  const [query, setQuery] = useState('');
  const [selectedIndex, setSelectedIndex] = useState(0);
  const inputRef = useRef<HTMLInputElement>(null);
  const theme = useTheme();

  const allItems = useMemo(() => {
    if (groups.length > 0) {
      return groups.flatMap((g) => g.items.map((item) => ({ ...item, group: g.label })));
    }
    return commands;
  }, [commands, groups]);

  const filteredItems = useMemo(() => {
    if (!query.trim()) return allItems;
    const lower = query.toLowerCase();
    return allItems.filter((item) => {
      const searchText =
        `${item.label} ${item.description || ''} ${item.keywords?.join(' ') || ''} ${item.group || ''}`.toLowerCase();
      return searchText.includes(lower);
    });
  }, [allItems, query]);

  useEffect(() => {
    setSelectedIndex(0);
  }, [filteredItems]);

  useEffect(() => {
    if (open) {
      setQuery('');
      setTimeout(() => inputRef.current?.focus(), 100);
    }
  }, [open]);

  const handleSelect = useCallback(
    (item: CommandItem) => {
      if (item.action) {
        item.action();
      } else if (item.href) {
        onNavigate?.(item.href);
      }
      onClose();
    },
    [onNavigate, onClose]
  );

  const handleKeyDown = useCallback(
    (e: React.KeyboardEvent) => {
      switch (e.key) {
        case 'ArrowDown':
          e.preventDefault();
          setSelectedIndex((prev) => Math.min(prev + 1, filteredItems.length - 1));
          break;
        case 'ArrowUp':
          e.preventDefault();
          setSelectedIndex((prev) => Math.max(prev - 1, 0));
          break;
        case 'Enter':
          e.preventDefault();
          if (filteredItems[selectedIndex]) {
            handleSelect(filteredItems[selectedIndex]);
          }
          break;
        case 'Escape':
          onClose();
          break;
      }
    },
    [filteredItems, selectedIndex, handleSelect, onClose]
  );

  // Grouped display
  const groupedItems = useMemo(() => {
    const map = new Map<string, CommandItem[]>();
    filteredItems.forEach((item) => {
      const group = item.group || i18next.t('components.command_palette.other', { defaultValue: 'Other' });
      if (!map.has(group)) map.set(group, []);
      map.get(group)!.push(item);
    });
    return Array.from(map.entries());
  }, [filteredItems]);

  let flatIndex = 0;

  return (
    <Dialog
      open={open}
      onClose={onClose}
      maxWidth='sm'
      fullWidth
      slotProps={{
        paper: {
          sx: {
            mt: '15vh',
            maxHeight: '60vh',
            borderRadius: 3,
            overflow: 'hidden',
            // 命令面板是「全屏浮层」这一档，比对话框更抬；不要用 MUI 的 24 数字下标
            boxShadow: 'var(--elevation-command-palette)',
          },
        },
        backdrop: { style: { backgroundColor: theme.palette.action.disabled, backdropFilter: 'blur(4px)' } },
      }}
    >
      {/* Search input */}
      <Box
        sx={{
          display: 'flex',
          alignItems: 'center',
          px: 2,
          py: 1.5,
          borderBottom: 1,
          borderColor: 'divider',
        }}
      >
        <Search
          size={20}
          style={{ color: 'text.secondary', marginRight: 4 }}
        />
        <InputBase
          inputRef={inputRef}
          value={query}
          onChange={(e: React.ChangeEvent<HTMLInputElement>) => setQuery(e.target.value)}
          onKeyDown={handleKeyDown}
          placeholder={placeholder}
          sx={{ flex: 1, fontSize: designTokens.typography.fontSize.scale['1rem'] }}
          endAdornment={
            <InputAdornment position='end'>
              <Chip
                label={hotkey}
                size='small'
                sx={{ height: 24, fontSize: designTokens.typography.fontSize.scale['0.7rem'] }}
              />
            </InputAdornment>
          }
        />
      </Box>

      {/* Results */}
      <Box sx={{ overflowY: 'auto', maxHeight: 'calc(60vh - 60px)' }}>
        {groupedItems.length === 0 ? (
          <Box sx={{ py: 6, textAlign: 'center' }}>
            <Typography color='text.secondary'>
              {i18next.t('components.command_palette.no_results', { defaultValue: 'No matching results' })}
            </Typography>
          </Box>
        ) : (
          groupedItems.map(([group, items], groupIndex) => (
            <React.Fragment key={group}>
              {groupIndex > 0 && <Divider />}
              <Typography
                variant='caption'
                color='text.secondary'
                sx={{
                  px: 2,
                  pt: 1.5,
                  pb: 0.5,
                  display: 'block',
                  fontWeight: 600,
                  textTransform: 'uppercase',
                  letterSpacing: 0.5,
                }}
              >
                {group}
              </Typography>
              <List
                dense
                disablePadding
              >
                {items.map((item) => {
                  const currentIndex = flatIndex++;
                  return (
                    <ListItemButton
                      key={item.id}
                      selected={currentIndex === selectedIndex}
                      onClick={() => handleSelect(item)}
                      sx={{ py: 1, px: 2 }}
                    >
                      <ListItemIcon sx={{ minWidth: 36 }}>{getIcon(item)}</ListItemIcon>
                      <ListItemText
                        primary={item.label}
                        secondary={item.description}
                        sx={{
                          '& .MuiTypography-root:first-of-type': {
                            fontWeight: currentIndex === selectedIndex ? 600 : 400,
                          },
                        }}
                      />
                      {item.shortcut && (
                        <Chip
                          label={item.shortcut}
                          size='small'
                          sx={{ height: 20, fontSize: designTokens.typography.fontSize.scale['0.65rem'], ml: 1 }}
                        />
                      )}
                      {item.href && (
                        <ArrowRight
                          size={14}
                          style={{ color: 'action.disabled', marginLeft: 4 }}
                        />
                      )}
                    </ListItemButton>
                  );
                })}
              </List>
            </React.Fragment>
          ))
        )}
      </Box>

      {/* Footer hint */}
      <Box
        sx={{
          display: 'flex',
          justifyContent: 'space-between',
          px: 2,
          py: 1,
          borderTop: 1,
          borderColor: 'divider',
          bgcolor: 'grey.50',
        }}
      >
        <Typography
          variant='caption'
          color='text.disabled'
        >
          {i18next.t('components.command_palette.result_count', {
            count: filteredItems.length,
            defaultValue: '{{count}} results',
          })}
        </Typography>
        <Box sx={{ display: 'flex', gap: 2 }}>
          <Typography
            variant='caption'
            color='text.disabled'
          >
            <kbd
              style={{
                padding: `0 ${designTokens.spacing.xs}px`,
                border: '1px solid',
                borderRadius: 4,
                fontSize: designTokens.typography.fontSize.scale['0.65rem'],
              }}
            >
              ↑↓
            </kbd>{' '}
            {i18next.t('components.command_palette.navigate', { defaultValue: 'Navigate' })}
          </Typography>
          <Typography
            variant='caption'
            color='text.disabled'
          >
            <kbd
              style={{
                padding: `0 ${designTokens.spacing.xs}px`,
                border: '1px solid',
                borderRadius: 4,
                fontSize: designTokens.typography.fontSize.scale['0.65rem'],
              }}
            >
              ↵
            </kbd>{' '}
            {i18next.t('components.command_palette.select', { defaultValue: 'Select' })}
          </Typography>
          <Typography
            variant='caption'
            color='text.disabled'
          >
            <kbd
              style={{
                padding: `0 ${designTokens.spacing.xs}px`,
                border: '1px solid',
                borderRadius: 4,
                fontSize: designTokens.typography.fontSize.scale['0.65rem'],
              }}
            >
              Esc
            </kbd>{' '}
            {i18next.t('components.command_palette.close', { defaultValue: 'Close' })}
          </Typography>
        </Box>
      </Box>
    </Dialog>
  );
};

export default CommandPalette;
