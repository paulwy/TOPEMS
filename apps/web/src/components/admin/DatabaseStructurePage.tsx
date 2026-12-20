import { designTokens } from '@topems/tokens';
import styles from './DatabaseStructurePage.module.css';
import { apiLogger } from '@/utils/logger';
import { extractErrorMessage } from '@/utils/errors';
import React, { useState, useEffect } from 'react';
import { useQuery, useMutation, useQueryClient } from '@tanstack/react-query';
import { MasterDetailPageTemplate, type MasterColumn } from '@/components/templates';
import { useNavigate } from 'react-router-dom';
import { Database, Table, Plus, Trash2, AlertTriangle, Clock, Eye, FileCode } from 'lucide-react';
import i18n from '@/i18n';
import {
  Box,
  Paper,
  Typography,
  IconButton,
  TextField,
  Tabs,
  Tab,
  Chip,
  Dialog,
  DialogTitle,
  DialogContent,
  DialogActions,
  Snackbar,
  Alert,
  MenuItem,
  Stack,
  Tooltip,
  Table as MuiTable,
  TableBody,
  TableCell,
  TableContainer,
  TableHead,
  TableRow,
  CircularProgress,
  FormControlLabel,
  Checkbox as MuiCheckbox,
  Select,
  FormControl,
  InputLabel,
  Button,
} from '@mui/material';
import {
  dbStructureApi,
  type TableInfo,
  type TableDetail,
  type ColumnInfo,
  type DbChange,
  type DbColumnDefinition,
  type SqlPreview,
} from '@/api/system';
import { DASHBOARD_PATHS } from '@/routes/dashboard';
import { QUERY_KEYS } from '@/lib/reactQuery';

const DatabaseStructurePage: React.FC = () => {
  const navigate = useNavigate();
  const queryClient = useQueryClient();
  const [selectedTable, setSelectedTable] = useState<TableDetail | null>(null);
  const [searchQuery, setSearchQuery] = useState('');
  const [activeTab, setActiveTab] = useState<'structure' | 'changes'>('structure');
  const [notification, setNotification] = useState<{
    type: 'success' | 'error';
    message: string;
  } | null>(null);
  const [showAddColumnModal, setShowAddColumnModal] = useState(false);
  const [showPreviewModal, setShowPreviewModal] = useState(false);
  const [sqlPreview, setSqlPreview] = useState<SqlPreview | null>(null);
  const [pendingColumn, setPendingColumn] = useState<DbColumnDefinition | null>(null);
  const [suggestionDialog, setSuggestionDialog] = useState<{
    open: boolean;
    sql: string;
    operation: 'add' | 'drop';
  }>({ open: false, sql: '', operation: 'add' });
  const [copied, setCopied] = useState(false);
  const [newColumn, setNewColumn] = useState<DbColumnDefinition>({
    column_name: '',
    data_type: 'VARCHAR',
    is_nullable: true,
    default_value: '',
    max_length: 255,
  });
  const tablesQuery = useQuery<TableInfo[]>({
    queryKey: QUERY_KEYS.AD_HOC.ADMIN_DB_TABLES_BASE,
    queryFn: async () => {
      const res = await dbStructureApi.listTables({ schema: 'public' });
      return res.success && res.data ? res.data : [];
    },
    staleTime: 5 * 60 * 1000,
  });
  const dbChangesQuery = useQuery<DbChange[]>({
    queryKey: QUERY_KEYS.AD_HOC.ADMIN_DB_CHANGES_BASE,
    queryFn: async () => {
      const res = await dbStructureApi.listChanges({ page_size: 50 });
      return res.success && res.data ? res.data.items || [] : [];
    },
    staleTime: 5 * 60 * 1000,
  });
  const tableDetailQuery = useQuery<TableDetail>({
    queryKey: [...QUERY_KEYS.AD_HOC.ADMIN_DB_TABLE_DETAIL_BASE, selectedTable?.table_name],
    queryFn: async () => {
      const res = await dbStructureApi.getTableDetail(selectedTable!.table_name);
      if (res.success && res.data) return res.data;
      throw new Error(res.message || i18n.t('admin.database_structure_page.loading_fail'));
    },
    enabled: !!selectedTable?.table_name && activeTab === 'structure',
    staleTime: 5 * 60 * 1000,
  });
  const loading = tablesQuery.isLoading;
  const detailLoading = tableDetailQuery.isLoading;
  const tables = tablesQuery.data ?? [];
  const dbChanges = dbChangesQuery.data ?? [];
  useEffect(() => {
    if (tableDetailQuery.data) {
      setSelectedTable(tableDetailQuery.data);
    }
  }, [tableDetailQuery.data]);
  useEffect(() => {
    if (tablesQuery.isError) {
      showNotification(
        'error',
        extractErrorMessage(
          tablesQuery.error,
          i18n.t('admin.database_structure_page.loading_list_fail')
        )
      );
    }
  }, [tablesQuery.isError, tablesQuery.error]);
  useEffect(() => {
    if (dbChangesQuery.isError) {
      apiLogger.error(
        i18n.t('admin.database_structure_page.loading_changes_fail'),
        dbChangesQuery.error
      );
    }
  }, [dbChangesQuery.isError, dbChangesQuery.error]);
  useEffect(() => {
    if (tableDetailQuery.isError) {
      showNotification(
        'error',
        extractErrorMessage(
          tableDetailQuery.error,
          i18n.t('admin.database_structure_page.loading_fail')
        )
      );
    }
  }, [tableDetailQuery.isError, tableDetailQuery.error]);
  const showNotification = (type: 'success' | 'error', message: string) => {
    setNotification({ type, message });
  };
  const handleNotificationClose = () => {
    setNotification(null);
  };
  const previewAddColumnMutation = useMutation({
    mutationFn: async (params: { table_name: string; column: DbColumnDefinition }) => {
      const res = await dbStructureApi.previewAddColumn(params);
      if (res.success && res.data) return res.data;
      throw new Error(res.message || i18n.t('admin.database_structure_page.sql_fail'));
    },
    onSuccess: (data) => {
      queryClient.invalidateQueries({
        queryKey: QUERY_KEYS.AD_HOC.ADMIN_DB_TABLES_BASE,
        exact: false,
        refetchType: 'active',
      });
      setSqlPreview(data);
      setPendingColumn(newColumn);
      setShowPreviewModal(true);
    },
    onError: (err: unknown) => {
      showNotification(
        'error',
        extractErrorMessage(err, i18n.t('admin.database_structure_page.sql_fail'))
      );
    },
  });
  const executeAddColumnMutation = useMutation({
    mutationFn: async (params: { table_name: string; column: DbColumnDefinition }) => {
      const res = await dbStructureApi.addColumn(params);
      if (res.success && res.data) return res.data;
      throw new Error(res.message || i18n.t('admin.database_structure_page.fail'));
    },
    onSuccess: async (data: string) => {
      setShowPreviewModal(false);
      setShowAddColumnModal(false);
      setNewColumn({
        column_name: '',
        data_type: 'VARCHAR',
        is_nullable: true,
        default_value: '',
        max_length: 255,
      });
      setSuggestionDialog({ open: true, sql: data, operation: 'add' });
    },
    onError: (err: unknown) => {
      showNotification(
        'error',
        extractErrorMessage(err, i18n.t('admin.database_structure_page.fail'))
      );
    },
  });
  const dropColumnMutation = useMutation({
    mutationFn: async (params: { tableName: string; columnName: string }) => {
      const res = await dbStructureApi.dropColumn(params.tableName, params.columnName);
      if (res.success && res.data) return res.data;
      throw new Error(res.message || i18n.t('admin.database_structure_page.delete_fail'));
    },
    onSuccess: async (data: string) => {
      setSuggestionDialog({ open: true, sql: data, operation: 'drop' });
    },
    onError: (err: unknown) => {
      showNotification(
        'error',
        extractErrorMessage(err, i18n.t('admin.database_structure_page.delete_fail'))
      );
    },
  });
  const handlePreviewAddColumn = async () => {
    if (!selectedTable || !newColumn.column_name) {
      showNotification('error', i18n.t('admin.database_structure_page.fill'));
      return;
    }
    previewAddColumnMutation.mutate({
      table_name: selectedTable.table_name,
      column: newColumn,
    });
  };
  const handleExecuteAddColumn = async () => {
    if (!selectedTable || !pendingColumn) return;
    executeAddColumnMutation.mutate({
      table_name: selectedTable.table_name,
      column: pendingColumn,
    });
  };
  const handleDropColumn = async (columnName: string) => {
    if (!selectedTable) return;
    if (!confirm(i18n.t('admin:database_structure_page.confirm_delete_column', { columnName })))
      return;
    dropColumnMutation.mutate({
      tableName: selectedTable.table_name,
      columnName,
    });
  };
  const handleCopySql = async () => {
    try {
      await navigator.clipboard.writeText(suggestionDialog.sql);
      setCopied(true);
      showNotification('success', i18n.t('admin.database_structure_page.copy_success'));
      setTimeout(() => setCopied(false), 2000);
    } catch {
      showNotification('error', i18n.t('admin.database_structure_page.copy_success'));
    }
  };
  const masterColumns: MasterColumn<TableInfo>[] = [
    {
      id: 'table_name',
      label: i18n.t('admin.database_structure_page.col_table_name'),
      field: 'table_name',
      render: (_value, row) => (
        <Stack
          direction='row'
          spacing={1}
          sx={{ alignItems: 'center' }}
        >
          <Table size={16} />
          <Typography
            variant='body2'
            sx={{ fontWeight: 500, wordBreak: 'break-all' }}
          >
            {row.table_name}
          </Typography>
        </Stack>
      ),
    },
  ];
  const getDataTypeDisplay = (col: ColumnInfo) => {
    let type = col.data_type.toUpperCase();
    if (col.character_maximum_length) {
      type = `VARCHAR(${col.character_maximum_length})`;
    } else if (col.numeric_precision && col.numeric_scale) {
      type = `NUMERIC(${col.numeric_precision}, ${col.numeric_scale})`;
    } else if (col.numeric_precision) {
      type = `NUMERIC(${col.numeric_precision})`;
    }
    return type;
  };
  const changeTypeLabels: Record<string, string> = {
    add_column: i18n.t('admin.database_structure_page.add_column'),
    modify_column: i18n.t('admin.database_structure_page.modify'),
    drop_column: i18n.t('admin.database_structure_page.delete'),
  };
  const getChangeTypeColor = (type: string) => {
    switch (type) {
      case 'add_column':
        return { bgcolor: 'success.50', color: 'var(--success-text)' };
      case 'drop_column':
        return { bgcolor: 'error.50', color: 'error.700' };
      default:
        return { bgcolor: 'warning.50', color: 'var(--warning-text)' };
    }
  };
  return (
    <>
      <MasterDetailPageTemplate<TableInfo>
        title={i18n.t('admin.database_structure_page.manage')}
        subtitle={i18n.t('admin.database_structure_page.manage_modify_delete')}
        items={tables}
        columns={masterColumns}
        getRowId={(table) => table.table_name}
        searchValue={searchQuery}
        onSearchChange={setSearchQuery}
        searchPlaceholder={i18n.t('admin.database_structure_page.search')}
        loading={loading}
        selectedId={selectedTable?.table_name}
        onSelectionChange={(item) => {
          if (item) {
            setActiveTab('structure');
            setSelectedTable({
              table_name: item.table_name,
              schema_name: 'public',
              columns: [],
            });
          } else {
            setSelectedTable(null);
          }
        }}
        collapsible={false}
        masterWidth={300}
        emptyIcon={
          <Database
            size={48}
            color='grey.400'
          />
        }
        emptyMessage={i18n.t('admin.database_structure_page.select_table_hint')}
        detailEmptyTitle={i18n.t('admin.database_structure_page.select_table')}
        detailEmptyDescription={i18n.t('admin.database_structure_page.select_table_hint')}
        actions={[
          {
            label: i18n.t('shared.back_button.k0'),
            onClick: () => navigate(DASHBOARD_PATHS.dashboard),
          },
        ]}
        renderDetail={() => {
          if (!selectedTable) return null;
          return (
            <Box>
              {/* Tab 导航 */}
              <Box
                sx={{
                  borderBottom: '1px solid',
                  borderColor: 'divider',
                  px: 3,
                }}
              >
                <Tabs
                  value={activeTab}
                  onChange={(_, v) => setActiveTab(v)}
                  sx={{ minHeight: 48 }}
                >
                  <Tab
                    value='structure'
                    label={i18n.t('admin.database_structure_page.tab_structure')}
                    sx={{ minHeight: 48, fontWeight: 500 }}
                  />
                  <Tab
                    value='changes'
                    label={i18n.t('admin.database_structure_page.tab_changes')}
                    sx={{ minHeight: 48, fontWeight: 500 }}
                  />
                </Tabs>
              </Box>
              {activeTab === 'structure' ? (
                <Box>
                  {/* 表头信息 */}
                  <Box
                    sx={{
                      p: 2.5,
                      borderBottom: '1px solid',
                      borderColor: 'divider',
                      display: 'flex',
                      alignItems: 'center',
                      justifyContent: 'space-between',
                      flexWrap: 'wrap',
                      gap: 1.5,
                    }}
                  >
                    <Box>
                      <Typography
                        variant='h6'
                        sx={{
                          ...{
                            fontFamily:
                              'ui-monospace, SFMono-Regular, Menlo, Monaco, Consolas, monospace',
                          },
                          fontWeight: 600,
                        }}
                      >
                        {selectedTable.table_name}
                      </Typography>
                      <Typography
                        variant='body2'
                        color='text.secondary'
                        sx={{ mt: 0.5 }}
                      >
                        {i18n.t('admin:database_structure_page.columns_count', {
                          count: selectedTable.columns.length,
                        })}{' '}
                        |{' '}
                        {i18n.t('admin:database_structure_page.rows_count', {
                          count: selectedTable.row_count?.toLocaleString() || '-',
                        })}
                      </Typography>
                    </Box>
                    <Button
                      variant='contained'
                      size='small'
                      startIcon={<Plus size={16} />}
                      onClick={() => setShowAddColumnModal(true)}
                      sx={{
                        bgcolor: 'primary.dark',
                        '&:hover': { bgcolor: 'primary.dark' },
                        textTransform: 'none',
                        borderRadius: 'var(--radius-md, 8px)',
                      }}
                    >
                      {i18n.t('admin.database_structure_page.add_column')}
                    </Button>
                  </Box>
                  {/* 字段列表 */}
                  <Box sx={{ p: 2 }}>
                    {detailLoading ? (
                      <Box
                        sx={{
                          display: 'flex',
                          justifyContent: 'center',
                          py: 6,
                        }}
                      >
                        <CircularProgress size={28} />
                      </Box>
                    ) : (
                      <TableContainer>
                        <MuiTable size='small'>
                          <TableHead>
                            <TableRow>
                              <TableCell
                                sx={{
                                  fontWeight: 600,
                                  fontSize: designTokens.typography.fontSize.scale['0.75rem'],
                                  color: 'text.secondary',
                                  textTransform: 'uppercase',
                                }}
                              >
                                #
                              </TableCell>
                              <TableCell
                                sx={{
                                  fontWeight: 600,
                                  fontSize: designTokens.typography.fontSize.scale['0.75rem'],
                                  color: 'text.secondary',
                                  textTransform: 'uppercase',
                                }}
                              >
                                {i18n.t('admin.database_structure_page.column_name')}
                              </TableCell>
                              <TableCell
                                sx={{
                                  fontWeight: 600,
                                  fontSize: designTokens.typography.fontSize.scale['0.75rem'],
                                  color: 'text.secondary',
                                  textTransform: 'uppercase',
                                }}
                              >
                                {i18n.t('admin.database_structure_page.column_type')}
                              </TableCell>
                              <TableCell
                                sx={{
                                  fontWeight: 600,
                                  fontSize: designTokens.typography.fontSize.scale['0.75rem'],
                                  color: 'text.secondary',
                                  textTransform: 'uppercase',
                                }}
                              >
                                {i18n.t('admin.database_structure_page.nullable')}
                              </TableCell>
                              <TableCell
                                sx={{
                                  fontWeight: 600,
                                  fontSize: designTokens.typography.fontSize.scale['0.75rem'],
                                  color: 'text.secondary',
                                  textTransform: 'uppercase',
                                }}
                              >
                                {i18n.t('admin.database_structure_page.default_value')}
                              </TableCell>
                              <TableCell
                                align='right'
                                sx={{
                                  fontWeight: 600,
                                  fontSize: designTokens.typography.fontSize.scale['0.75rem'],
                                  color: 'text.secondary',
                                  textTransform: 'uppercase',
                                }}
                              >
                                {i18n.t('admin.database_structure_page.action')}
                              </TableCell>
                            </TableRow>
                          </TableHead>
                          <TableBody>
                            {selectedTable.columns.map((col) => (
                              <TableRow
                                key={col.column_name}
                                sx={{
                                  '&:hover': { bgcolor: 'var(--surface-2)' },
                                }}
                              >
                                <TableCell
                                  sx={{
                                    color: 'text.secondary',
                                    fontSize: designTokens.typography.fontSize.scale['0.875rem'],
                                  }}
                                >
                                  {col.ordinal_position}
                                </TableCell>
                                <TableCell
                                  sx={{
                                    fontFamily:
                                      'ui-monospace, SFMono-Regular, Menlo, Monaco, Consolas, monospace',
                                    fontSize: designTokens.typography.fontSize.scale['0.875rem'],
                                    fontWeight: 500,
                                  }}
                                >
                                  {col.column_name}
                                </TableCell>
                                <TableCell
                                  sx={{
                                    fontSize: designTokens.typography.fontSize.scale['0.875rem'],
                                    color: 'text.secondary',
                                  }}
                                >
                                  {getDataTypeDisplay(col)}
                                </TableCell>
                                <TableCell>
                                  <Chip
                                    label={col.is_nullable === 'YES' ? 'NULL' : 'NOT NULL'}
                                    size='small'
                                    sx={{
                                      bgcolor:
                                        col.is_nullable === 'YES' ? 'warning.light' : 'success.50',
                                      color:
                                        col.is_nullable === 'YES' ? 'warning.700' : 'success.700',
                                      fontWeight: 500,
                                      fontSize: designTokens.typography.fontSize.scale['0.75rem'],
                                    }}
                                  />
                                </TableCell>
                                <TableCell
                                  sx={{
                                    fontSize: designTokens.typography.fontSize.scale['0.875rem'],
                                    color: 'text.secondary',
                                    fontFamily:
                                      'ui-monospace, SFMono-Regular, Menlo, Monaco, Consolas, monospace',
                                  }}
                                >
                                  {col.column_default || '-'}
                                </TableCell>
                                <TableCell align='right'>
                                  <Tooltip title={i18n.t('admin.database_structure_page.delete')}>
                                    <IconButton
                                      size='small'
                                      color='error'
                                      onClick={() => handleDropColumn(col.column_name)}
                                      sx={{
                                        '&:hover': { bgcolor: 'error.50' },
                                      }}
                                      aria-label={i18n.t(
                                        'admin.database_structure_page.delete_action'
                                      )}
                                    >
                                      <Trash2 size={16} />
                                    </IconButton>
                                  </Tooltip>
                                </TableCell>
                              </TableRow>
                            ))}
                          </TableBody>
                        </MuiTable>
                      </TableContainer>
                    )}
                  </Box>
                </Box>
              ) : (
                <Box sx={{ p: 2 }}>
                  {dbChanges.length === 0 ? (
                    <Box
                      sx={{
                        display: 'flex',
                        flexDirection: 'column',
                        alignItems: 'center',
                        py: 8,
                      }}
                    >
                      <Clock
                        size={48}
                        color='grey.400'
                      />
                      <Typography
                        color='text.secondary'
                        sx={{ mt: 2 }}
                      >
                        {i18n.t('admin.database_structure_page.no_changes')}
                      </Typography>
                    </Box>
                  ) : (
                    <TableContainer>
                      <MuiTable size='small'>
                        <TableHead>
                          <TableRow>
                            <TableCell
                              sx={{
                                fontWeight: 600,
                                fontSize: designTokens.typography.fontSize.scale['0.75rem'],
                                color: 'text.secondary',
                                textTransform: 'uppercase',
                              }}
                            >
                              {i18n.t('admin.database_structure_page.col_time')}
                            </TableCell>
                            <TableCell
                              sx={{
                                fontWeight: 600,
                                fontSize: designTokens.typography.fontSize.scale['0.75rem'],
                                color: 'text.secondary',
                                textTransform: 'uppercase',
                              }}
                            >
                              {i18n.t('admin.database_structure_page.column_type')}
                            </TableCell>
                            <TableCell
                              sx={{
                                fontWeight: 600,
                                fontSize: designTokens.typography.fontSize.scale['0.75rem'],
                                color: 'text.secondary',
                                textTransform: 'uppercase',
                              }}
                            >
                              {i18n.t('admin.database_structure_page.col_table_name')}
                            </TableCell>
                            <TableCell
                              sx={{
                                fontWeight: 600,
                                fontSize: designTokens.typography.fontSize.scale['0.75rem'],
                                color: 'text.secondary',
                                textTransform: 'uppercase',
                              }}
                            >
                              {i18n.t('admin.database_structure_page.col_field')}
                            </TableCell>
                            <TableCell
                              sx={{
                                fontWeight: 600,
                                fontSize: designTokens.typography.fontSize.scale['0.75rem'],
                                color: 'text.secondary',
                                textTransform: 'uppercase',
                              }}
                            >
                              SQL
                            </TableCell>
                          </TableRow>
                        </TableHead>
                        <TableBody>
                          {dbChanges.map((change) => {
                            const style = getChangeTypeColor(change.change_type);
                            return (
                              <TableRow
                                key={change.id}
                                sx={{
                                  '&:hover': { bgcolor: 'var(--surface-2)' },
                                }}
                              >
                                <TableCell
                                  sx={{
                                    fontSize: designTokens.typography.fontSize.scale['0.875rem'],
                                    color: 'text.secondary',
                                  }}
                                >
                                  {new Date(change.executed_at).toLocaleString()}
                                </TableCell>
                                <TableCell>
                                  <Chip
                                    label={
                                      changeTypeLabels[change.change_type] || change.change_type
                                    }
                                    size='small'
                                    sx={{
                                      bgcolor: style.bgcolor,
                                      color: style.color,
                                      fontWeight: 500,
                                      fontSize: designTokens.typography.fontSize.scale['0.75rem'],
                                    }}
                                  />
                                </TableCell>
                                <TableCell
                                  sx={{
                                    fontFamily:
                                      'ui-monospace, SFMono-Regular, Menlo, Monaco, Consolas, monospace',
                                    fontSize: designTokens.typography.fontSize.scale['0.875rem'],
                                    fontWeight: 500,
                                  }}
                                >
                                  {change.table_name}
                                </TableCell>
                                <TableCell
                                  sx={{
                                    fontSize: designTokens.typography.fontSize.scale['0.875rem'],
                                    color: 'text.secondary',
                                  }}
                                >
                                  {change.column_name || '-'}
                                </TableCell>
                                <TableCell
                                  sx={{
                                    fontSize: designTokens.typography.fontSize.scale['0.875rem'],
                                    color: 'text.secondary',
                                    fontFamily:
                                      'ui-monospace, SFMono-Regular, Menlo, Monaco, Consolas, monospace',
                                    maxWidth: 320,
                                    overflow: 'hidden',
                                    textOverflow: 'ellipsis',
                                    whiteSpace: 'nowrap',
                                  }}
                                >
                                  {change.sql_statement}
                                </TableCell>
                              </TableRow>
                            );
                          })}
                        </TableBody>
                      </MuiTable>
                    </TableContainer>
                  )}
                </Box>
              )}
            </Box>
          );
        }}
      />
      {/* 添加字段对话框 */}
      <Dialog
        open={showAddColumnModal}
        onClose={() => setShowAddColumnModal(false)}
        maxWidth='sm'
        fullWidth
      >
        <DialogTitle sx={{ pb: 1 }}>
          {i18n.t('admin.database_structure_page.add_new_column')}
        </DialogTitle>
        <DialogContent>
          <Stack
            spacing={2.5}
            sx={{ pt: 1 }}
          >
            <TextField
              label={i18n.t('admin.database_structure_page.column_name')}
              required
              fullWidth
              size='small'
              value={newColumn.column_name}
              onChange={(e) => setNewColumn({ ...newColumn, column_name: e.target.value })}
              placeholder={i18n.t('admin.database_structure_page.new_field')}
            />
            <FormControl
              fullWidth
              size='small'
            >
              <InputLabel>{i18n.t('admin.database_structure_page.type')}</InputLabel>
              <Select
                value={newColumn.data_type}
                label={i18n.t('admin.database_structure_page.type')}
                onChange={(e) => setNewColumn({ ...newColumn, data_type: e.target.value })}
              >
                <MenuItem value='VARCHAR'>VARCHAR</MenuItem>
                <MenuItem value='TEXT'>TEXT</MenuItem>
                <MenuItem value='INTEGER'>INTEGER</MenuItem>
                <MenuItem value='BIGINT'>BIGINT</MenuItem>
                <MenuItem value='NUMERIC'>NUMERIC</MenuItem>
                <MenuItem value='BOOLEAN'>BOOLEAN</MenuItem>
                <MenuItem value='DATE'>DATE</MenuItem>
                <MenuItem value='TIMESTAMP'>TIMESTAMP</MenuItem>
                <MenuItem value='TIMESTAMPTZ'>TIMESTAMPTZ</MenuItem>
                <MenuItem value='UUID'>UUID</MenuItem>
                <MenuItem value='JSONB'>JSONB</MenuItem>
              </Select>
            </FormControl>
            {newColumn.data_type === 'VARCHAR' && (
              <TextField
                label={i18n.t('admin.database_structure_page.max_length')}
                type='number'
                fullWidth
                size='small'
                value={newColumn.max_length || 255}
                onChange={(e) =>
                  setNewColumn({
                    ...newColumn,
                    max_length: parseInt(e.target.value),
                  })
                }
              />
            )}
            <FormControlLabel
              control={
                <MuiCheckbox
                  checked={newColumn.is_nullable}
                  onChange={(e) =>
                    setNewColumn({
                      ...newColumn,
                      is_nullable: e.target.checked,
                    })
                  }
                />
              }
              label={i18n.t('admin.database_structure_page.null')}
            />
            <TextField
              label={i18n.t('admin.database_structure_page.default_value')}
              fullWidth
              size='small'
              value={newColumn.default_value || ''}
              onChange={(e) => setNewColumn({ ...newColumn, default_value: e.target.value })}
              placeholder={i18n.t('admin.database_structure_page.active_now')}
            />
          </Stack>
        </DialogContent>
        <DialogActions sx={{ px: 3, pb: 2 }}>
          <Button
            onClick={() => setShowAddColumnModal(false)}
            sx={{
              textTransform: 'none',
              color: 'text.secondary',
              bgcolor: 'var(--surface-2)',
              '&:hover': { bgcolor: 'border.default' },
            }}
          >
            {i18n.t('admin.database_structure_page.cancel')}
          </Button>
          <Button
            variant='contained'
            onClick={handlePreviewAddColumn}
            sx={{
              textTransform: 'none',
              bgcolor: 'primary.dark',
              '&:hover': { bgcolor: 'primary.dark' },
            }}
          >
            {i18n.t('admin.database_structure_page.preview_sql')}
          </Button>
        </DialogActions>
      </Dialog>
      {/* SQL 预览对话框 */}
      <Dialog
        open={showPreviewModal}
        onClose={() => setShowPreviewModal(false)}
        maxWidth='md'
        fullWidth
      >
        <DialogTitle sx={{ pb: 1 }}>
          <Stack
            direction='row'
            spacing={1.5}
            sx={{ alignItems: 'center' }}
          >
            <Eye size={20} />
            <Typography
              variant='h6'
              sx={{ fontWeight: 600 }}
            >
              {i18n.t('admin.database_structure_page.sql_preview')}
            </Typography>
          </Stack>
        </DialogTitle>
        <DialogContent>
          {sqlPreview?.warning && (
            <Alert
              severity='warning'
              icon={<AlertTriangle size={20} />}
              sx={{ mb: 2 }}
            >
              {sqlPreview.warning}
            </Alert>
          )}
          <Paper
            elevation={0}
            sx={{
              bgcolor: 'grey.900',
              p: 2,
              borderRadius: 'var(--radius-md, 8px)',
              mb: 2,
              overflow: 'auto',
              maxHeight: 320,
            }}
          >
            <Stack
              direction='row'
              spacing={1}
              sx={{ alignItems: 'flex-start' }}
            >
              <FileCode
                size={16}
                color='success.400'
                className={styles.il1}
              />
              <Box
                component='pre'
                sx={{
                  m: 0,
                  fontSize: designTokens.typography.fontSize.scale['0.875rem'],
                  color: 'success.400',
                  fontFamily: 'ui-monospace, SFMono-Regular, Menlo, Monaco, Consolas, monospace',
                  whiteSpace: 'pre-wrap',
                  wordBreak: 'break-all',
                  flex: 1,
                }}
              >
                {sqlPreview?.sql}
              </Box>
            </Stack>
          </Paper>
          <Alert
            severity='info'
            sx={{ mb: 1 }}
          >
            {i18n.t('admin.database_structure_page.execute_confirm')}
          </Alert>
        </DialogContent>
        <DialogActions sx={{ px: 3, pb: 2 }}>
          <Button
            onClick={() => setShowPreviewModal(false)}
            sx={{
              textTransform: 'none',
              color: 'text.secondary',
              bgcolor: 'var(--surface-2)',
              '&:hover': { bgcolor: 'border.default' },
            }}
          >
            {i18n.t('admin.database_structure_page.cancel')}
          </Button>
          <Button
            variant='contained'
            onClick={handleExecuteAddColumn}
            startIcon={<FileCode size={16} />}
            sx={{
              textTransform: 'none',
              bgcolor: 'primary.dark',
              '&:hover': { bgcolor: 'primary.dark' },
            }}
          >
            {i18n.t('admin.database_structure_page.confirm_execute')}
          </Button>
        </DialogActions>
      </Dialog>
      {/* 迁移建议结果对话框（只读，不执行） */}
      <Dialog
        open={suggestionDialog.open}
        onClose={() => setSuggestionDialog({ ...suggestionDialog, open: false })}
        maxWidth='md'
        fullWidth
      >
        <DialogTitle sx={{ pb: 1 }}>
          <Stack
            direction='row'
            spacing={1.5}
            sx={{ alignItems: 'center' }}
          >
            <FileCode size={20} />
            <Typography
              variant='h6'
              sx={{ fontWeight: 600 }}
            >
              {i18n.t(
                suggestionDialog.operation === 'add'
                  ? 'admin.database_structure_page.suggestion_add_title'
                  : 'admin.database_structure_page.suggestion_drop_title'
              )}
            </Typography>
          </Stack>
        </DialogTitle>
        <DialogContent>
          <Alert
            severity='warning'
            icon={<AlertTriangle size={20} />}
            sx={{ mb: 2 }}
          >
            {i18n.t('admin.database_structure_page.migration_suggestion_notice')}
          </Alert>
          <Paper
            elevation={0}
            sx={{
              bgcolor: 'grey.900',
              p: 2,
              borderRadius: 'var(--radius-md, 8px)',
              mb: 2,
              overflow: 'auto',
              maxHeight: 320,
            }}
          >
            <Box
              component='pre'
              sx={{
                m: 0,
                fontSize: designTokens.typography.fontSize.scale['0.875rem'],
                color: 'warning.300',
                fontFamily: 'ui-monospace, SFMono-Regular, Menlo, Monaco, Consolas, monospace',
                whiteSpace: 'pre-wrap',
                wordBreak: 'break-all',
              }}
            >
              {suggestionDialog.sql}
            </Box>
          </Paper>
        </DialogContent>
        <DialogActions sx={{ px: 3, pb: 2 }}>
          <Button
            onClick={() => setSuggestionDialog({ ...suggestionDialog, open: false })}
            sx={{
              textTransform: 'none',
              color: 'text.secondary',
              bgcolor: 'var(--surface-2)',
              '&:hover': { bgcolor: 'border.default' },
            }}
          >
            {i18n.t('admin.database_structure_page.cancel')}
          </Button>
          <Button
            variant='contained'
            onClick={handleCopySql}
            disabled={copied}
            sx={{
              textTransform: 'none',
              bgcolor: 'primary.dark',
              '&:hover': { bgcolor: 'primary.dark' },
            }}
          >
            {i18n.t('admin.database_structure_page.copy_sql')}
          </Button>
        </DialogActions>
      </Dialog>
      {/* 通知 Snackbar */}
      <Snackbar
        open={!!notification}
        autoHideDuration={3000}
        onClose={handleNotificationClose}
        anchorOrigin={{ vertical: 'top', horizontal: 'right' }}
      >
        <Alert
          onClose={handleNotificationClose}
          severity={notification?.type || 'info'}
          variant='filled'
          sx={{ borderRadius: 'var(--radius-md, 8px)' }}
        >
          {notification?.message}
        </Alert>
      </Snackbar>
    </>
  );
};
export default DatabaseStructurePage;
