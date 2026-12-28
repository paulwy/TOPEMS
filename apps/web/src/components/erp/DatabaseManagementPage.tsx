import { designTokens } from '@topems/tokens';
import styles from './DatabaseManagementPage.module.css';
import React, { useState, useEffect, useMemo, useCallback } from 'react';
import { useQuery } from '@tanstack/react-query';
import { Table, RefreshCw, Download, Eye, Info, Settings, History, Database } from 'lucide-react';
import i18n from '@/i18n';
import { useNotificationStore } from '@/store';
import { apiLogger } from '@/utils/logger';
import { useNavigate } from 'react-router-dom';
import { ERP_PATHS } from '@/module-configs/erp/config';
import { databaseApi, type TableInfo, type TableDetail, type DbChange } from '@/api/erp/database';
import { extractErrorMessage } from '@/utils/errors';
import { formatDateTime } from '@/utils/date';
import { QUERY_KEYS } from '@/lib/reactQuery';
import { ListPageTemplate } from '@/components/templates';
import type { ColumnDef, RowAction } from '@/components/templates/list/types';
import {
  Box,
  Typography,
  Button,
  Table as MuiTable,
  TableBody,
  TableCell,
  TableContainer,
  TableHead,
  TableRow,
  Paper,
  Chip,
  Alert,
  Dialog,
  DialogTitle,
  DialogContent,
  DialogActions,
  Tabs,
  Tab,
  Tooltip,
} from '@mui/material';

type TableInfoRow = TableInfo & { id: string };

const DatabaseManagementPage: React.FC = () => {
  const navigate = useNavigate();
  const addNotification = useNotificationStore((state) => state.addNotification);

  const [activeTab, setActiveTab] = useState('tables');
  const [searchQuery, setSearchQuery] = useState('');
  const [changeTableFilter, setChangeTableFilter] = useState('');

  const [page, setPage] = useState(0);
  const [rowsPerPage, setRowsPerPage] = useState(10);

  const [changePage, setChangePage] = useState(0);
  const [changePageSize, setChangePageSize] = useState(20);

  const [showStructureModal, setShowStructureModal] = useState(false);
  const [currentTable, setCurrentTable] = useState<TableInfo | null>(null);

  const tablesQuery = useQuery<TableInfo[]>({
    queryKey: [...QUERY_KEYS.AD_HOC.ERP_DATABASE_TABLES_BASE, searchQuery],
    queryFn: async () => {
      const res = await databaseApi.listTables({ search: searchQuery || undefined });
      if (res.success && res.data) return res.data;
      return [];
    },
    enabled: activeTab === 'tables',
    staleTime: 5 * 60 * 1000,
  });
  const tableRows: TableInfoRow[] = useMemo(
    () => (tablesQuery.data ?? []).map((t) => ({ ...t, id: t.table_name })),
    [tablesQuery.data]
  );
  const loading = tablesQuery.isLoading;

  const tableDetailQuery = useQuery<TableDetail | null>({
    queryKey: [...QUERY_KEYS.AD_HOC.ERP_DATABASE_TABLE_DETAIL_BASE, currentTable?.table_name],
    queryFn: async () => {
      if (!currentTable?.table_name) return null;
      const res = await databaseApi.getTableDetail(currentTable.table_name);
      return res.success && res.data ? res.data : null;
    },
    enabled: !!currentTable?.table_name && showStructureModal,
    staleTime: 5 * 60 * 1000,
  });
  const tableColumns = tableDetailQuery.data?.columns ?? [];
  const tableRowCount = tableDetailQuery.data?.row_count ?? null;

  const changesQuery = useQuery({
    queryKey: [
      ...QUERY_KEYS.AD_HOC.ERP_DATABASE_CHANGES_BASE,
      changePage,
      changePageSize,
      changeTableFilter,
    ],
    queryFn: async () => {
      const res = await databaseApi.listDbChanges({
        page: changePage + 1,
        page_size: changePageSize,
        table_name: changeTableFilter || undefined,
      });
      return res.data ?? { items: [], total: 0, page: 1, page_size: changePageSize };
    },
    enabled: activeTab === 'changes',
    staleTime: 60 * 1000,
  });
  const changeRows = changesQuery.data?.items ?? [];
  const changeTotal = changesQuery.data?.total ?? 0;

  useEffect(() => {
    if (tablesQuery.isError) {
      apiLogger.error(i18n.t('pages.database_management_page.k0'), tablesQuery.error);
      addNotification({
        title: i18n.t('pages.database_management_page.k6'),
        message: extractErrorMessage(
          tablesQuery.error,
          i18n.t('pages.database_management_page.k7')
        ),
        type: 'error',
      });
    }
  }, [tablesQuery.isError, tablesQuery.error, addNotification]);

  useEffect(() => {
    if (tableDetailQuery.isError) {
      apiLogger.error(i18n.t('pages.database_management_page.k1'), tableDetailQuery.error);
      addNotification({
        title: i18n.t('pages.database_management_page.k8'),
        message: extractErrorMessage(
          tableDetailQuery.error,
          i18n.t('pages.database_management_page.k9')
        ),
        type: 'error',
      });
    }
  }, [tableDetailQuery.isError, tableDetailQuery.error, addNotification]);

  useEffect(() => {
    if (changesQuery.isError) {
      apiLogger.error(i18n.t('pages.database_management_page.e20'), changesQuery.error);
      addNotification({
        title: i18n.t('pages.database_management_page.e20'),
        message: extractErrorMessage(
          changesQuery.error,
          i18n.t('pages.database_management_page.e21')
        ),
        type: 'error',
      });
    }
  }, [changesQuery.isError, changesQuery.error, addNotification]);

  const filteredTables = useMemo(() => {
    return tableRows.filter((table) => {
      const matchesSearch =
        !searchQuery || table.table_name.toLowerCase().includes(searchQuery.toLowerCase());
      return matchesSearch;
    });
  }, [tableRows, searchQuery]);

  const paginatedTables = useMemo(
    () => filteredTables.slice(page * rowsPerPage, (page + 1) * rowsPerPage),
    [filteredTables, page, rowsPerPage]
  );

  const handleViewStructure = useCallback((table: TableInfo) => {
    setCurrentTable(table);
    setShowStructureModal(true);
  }, []);

  const stats = useMemo(
    () => ({ tableCount: tableRows.length, changeCount: changeTotal }),
    [tableRows.length, changeTotal]
  );

  const tabs = useMemo(
    () => (
      <Tabs
        value={activeTab}
        onChange={(_, newValue) => setActiveTab(newValue)}
        sx={{ px: 2, borderBottom: 1, borderColor: 'divider' }}
      >
        <Tab
          value='tables'
          label={i18n.t('pages.database_management_page.k29')}
          icon={<Table size={16} />}
          iconPosition='start'
        />
        <Tab
          value='changes'
          label={i18n.t('pages.database_management_page.e32')}
          icon={<History size={16} />}
          iconPosition='start'
        />
        <Tab
          value='backup'
          label={i18n.t('pages.database_management_page.k30')}
          icon={<Download size={16} />}
          iconPosition='start'
        />
      </Tabs>
    ),
    [activeTab]
  );

  const statsCards = useMemo(
    () => (
      <Box
        sx={{
          display: 'grid',
          gridTemplateColumns: { xs: 'repeat(2, 1fr)', md: 'repeat(3, 1fr)' },
          gap: 2,
          mb: 3,
        }}
      >
        {[
          {
            label: i18n.t('pages.database_management_page.k27'),
            value: stats.tableCount,
            icon: <Table size={20} />,
            color: 'primary',
            bg: 'primary.100',
          },
          {
            label: i18n.t('pages.database_management_page.k28'),
            value: stats.changeCount,
            icon: <History size={20} />,
            color: 'info',
            bg: 'info.100',
          },
        ].map((stat) => (
          <Box
            key={stat.label}
            sx={{
              p: 2.5,
              bgcolor: 'background.paper',
              borderRadius: 'var(--radius-lg, 12px)',
              boxShadow: 'var(--elevation-card-flat)',
              display: 'flex',
              alignItems: 'center',
              gap: 2,
            }}
          >
            <Box
              sx={{
                p: 1.5,
                borderRadius: 'var(--radius-md, 8px)',
                bgcolor: stat.bg,
                color: `${stat.color}.main`,
              }}
            >
              {stat.icon}
            </Box>
            <Box>
              <Typography
                variant='body2'
                sx={{ color: 'text.secondary' }}
              >
                {stat.label}
              </Typography>
              <Typography
                variant='h6'
                sx={{ fontWeight: 'bold' }}
              >
                {stat.value}
              </Typography>
            </Box>
          </Box>
        ))}
      </Box>
    ),
    [stats]
  );

  const headerContent = useMemo(
    () => (
      <>
        {statsCards}
        {tabs}
      </>
    ),
    [statsCards, tabs]
  );

  // 备份不在平台内执行：不提供任何「点了就成功」的假按钮，只说明真实分工。
  const backupHeaderContent = useMemo(
    () => (
      <>
        {headerContent}
        <Alert
          severity='info'
          icon={<Info size={20} />}
          sx={{ mt: 2 }}
        >
          <Typography
            variant='subtitle2'
            sx={{ fontWeight: 600, mb: 0.5 }}
          >
            {i18n.t('pages.database_management_page.backup_external_title')}
          </Typography>
          <Typography variant='body2'>
            {i18n.t('pages.database_management_page.backup_external_body')}
          </Typography>
          <Typography
            variant='body2'
            sx={{ mt: 0.5, color: 'text.secondary' }}
          >
            {i18n.t('pages.database_management_page.backup_external_hint')}
          </Typography>
        </Alert>
      </>
    ),
    [headerContent]
  );

  const tablesColumns: ColumnDef<TableInfoRow>[] = useMemo(
    () => [
      {
        id: 'table_name',
        label: i18n.t('pages.database_management_page.k36'),
        render: (row) => (
          <Box sx={{ display: 'flex', alignItems: 'center', gap: 1 }}>
            <Table
              size={16}
              className={styles.il1}
            />
            <Typography
              sx={{
                fontWeight: 500,
                color: 'primary.main',
                fontFamily: 'monospace',
                fontSize: designTokens.typography.fontSize.scale['0.875rem'],
              }}
            >
              {row.table_name}
            </Typography>
          </Box>
        ),
      },
      {
        id: 'table_type',
        label: i18n.t('pages.database_management_page.k37'),
        render: (row) => (
          <Chip
            label={row.table_type}
            size='small'
            variant='outlined'
          />
        ),
      },
    ],
    []
  );

  const tablesRowActions: RowAction<TableInfoRow>[] = useMemo(
    () => [
      {
        key: 'view-structure',
        label: i18n.t('pages.database_management_page.k38'),
        icon: <Eye size={16} />,
        onClick: (row) => handleViewStructure(row),
      },
    ],
    [handleViewStructure]
  );

  const tablesActions = useMemo(
    () => [
      {
        label: i18n.t('pages.database_management_page.k25'),
        icon: <RefreshCw size={16} />,
        onClick: () => tablesQuery.refetch(),
        variant: 'outlined' as const,
      },
    ],
    [tablesQuery]
  );

  const changesColumns: ColumnDef<DbChange & { id: string }>[] = useMemo(
    () => [
      {
        id: 'change_type',
        label: i18n.t('pages.database_management_page.e22'),
        render: (row) => (
          <Chip
            label={row.change_type}
            size='small'
            variant='outlined'
            color='primary'
          />
        ),
      },
      {
        id: 'table_name',
        label: i18n.t('pages.database_management_page.k36'),
        render: (row) => (
          <Box sx={{ display: 'flex', alignItems: 'center', gap: 1 }}>
            <Database
              size={16}
              className={styles.il1}
            />
            <Typography
              sx={{
                fontWeight: 500,
                fontFamily: 'monospace',
                fontSize: designTokens.typography.fontSize.scale['0.875rem'],
              }}
            >
              {row.table_name}
            </Typography>
          </Box>
        ),
      },
      {
        id: 'column_name',
        label: i18n.t('pages.database_management_page.e23'),
        render: (row) => (
          <Typography sx={{ fontFamily: 'monospace' }}>{row.column_name || '—'}</Typography>
        ),
      },
      {
        id: 'sql_statement',
        label: i18n.t('pages.database_management_page.e24'),
        render: (row) => (
          <Tooltip title={row.sql_statement || ''}>
            <Typography
              sx={{
                maxWidth: 320,
                overflow: 'hidden',
                textOverflow: 'ellipsis',
                whiteSpace: 'nowrap',
                fontFamily: 'monospace',
                fontSize: designTokens.typography.fontSize.scale['0.75rem'],
                color: 'text.secondary',
              }}
            >
              {row.sql_statement || '—'}
            </Typography>
          </Tooltip>
        ),
      },
      {
        id: 'executed_by',
        label: i18n.t('pages.database_management_page.e25'),
        render: (row) => <Typography>{row.executed_by || '—'}</Typography>,
      },
      {
        id: 'executed_at',
        label: i18n.t('pages.database_management_page.e26'),
        render: (row) => (
          <Typography
            variant='body2'
            sx={{ color: 'text.secondary' }}
          >
            {formatDateTime(row.executed_at)}
          </Typography>
        ),
      },
    ],
    []
  );

  const changeRowsWithId = useMemo(
    () => changeRows.map((row) => ({ ...row, id: row.id })),
    [changeRows]
  );

  const changesActions = useMemo(
    () => [
      {
        label: i18n.t('pages.database_management_page.k25'),
        icon: <RefreshCw size={16} />,
        onClick: () => changesQuery.refetch(),
        variant: 'outlined' as const,
      },
    ],
    [changesQuery]
  );

  return (
    <>
      {activeTab === 'tables' && (
        <ListPageTemplate<TableInfoRow>
          title={i18n.t('pages.database_management_page.k23')}
          subtitle={i18n.t('pages.database_management_page.k24')}
          backButton={{ onClick: () => navigate(ERP_PATHS.dashboard) }}
          columns={tablesColumns}
          data={paginatedTables}
          loading={loading}
          actions={tablesActions}
          rowActions={tablesRowActions}
          searchable
          searchPlaceholder={i18n.t('pages.database_management_page.k3')}
          searchValue={searchQuery}
          onSearch={(value) => {
            setSearchQuery(value);
            setPage(0);
          }}
          pagination={{
            page,
            pageSize: rowsPerPage,
            total: filteredTables.length,
            pageBase: 0,
            onPageChange: setPage,
            onPageSizeChange: (newPageSize) => {
              setRowsPerPage(newPageSize);
              setPage(0);
            },
          }}
          headerContent={headerContent}
          emptyMessage={i18n.t('pages.database_management_page.k5')}
        />
      )}

      {activeTab === 'changes' && (
        <ListPageTemplate<DbChange & { id: string }>
          title={i18n.t('pages.database_management_page.k23')}
          subtitle={i18n.t('pages.database_management_page.e27')}
          backButton={{ onClick: () => navigate(ERP_PATHS.dashboard) }}
          columns={changesColumns}
          data={changeRowsWithId}
          loading={changesQuery.isLoading}
          actions={changesActions}
          searchable
          searchPlaceholder={i18n.t('pages.database_management_page.e28')}
          searchValue={changeTableFilter}
          onSearch={(value) => {
            setChangeTableFilter(value);
            setChangePage(0);
          }}
          pagination={{
            page: changePage,
            pageSize: changePageSize,
            total: changeTotal,
            pageBase: 0,
            onPageChange: setChangePage,
            onPageSizeChange: (newPageSize) => {
              setChangePageSize(newPageSize);
              setChangePage(0);
            },
          }}
          headerContent={headerContent}
          emptyMessage={i18n.t('pages.database_management_page.e29')}
        />
      )}

      {activeTab === 'backup' && (
        <ListPageTemplate<{ id: string }>
          title={i18n.t('pages.database_management_page.k23')}
          subtitle={i18n.t('pages.database_management_page.k24')}
          backButton={{ onClick: () => navigate(ERP_PATHS.dashboard) }}
          columns={[]}
          data={[]}
          loading={false}
          headerContent={backupHeaderContent}
          emptyMessage={i18n.t('pages.database_management_page.backup_external_empty')}
        />
      )}

      <Dialog
        open={showStructureModal}
        onClose={() => setShowStructureModal(false)}
        maxWidth='lg'
        fullWidth
      >
        <DialogTitle>
          <Box sx={{ display: 'flex', alignItems: 'center', gap: 1 }}>
            <Settings size={20} />
            {i18n.t('pages.database_management_page.k0')} {currentTable?.table_name}
          </Box>
        </DialogTitle>
        <DialogContent dividers>
          {currentTable && (
            <Box sx={{ display: 'flex', flexDirection: 'column', gap: 2, pt: 1 }}>
              <Box
                sx={{
                  display: 'grid',
                  gridTemplateColumns: 'repeat(4, 1fr)',
                  gap: 2,
                }}
              >
                <Box
                  sx={{
                    p: 2,
                    borderRadius: 'var(--radius-sm, 4px)',
                  }}
                >
                  <Typography
                    variant='body2'
                    sx={{ color: 'text.secondary', mb: 0.5 }}
                  >
                    {i18n.t('pages.database_management_page.k10')}
                  </Typography>
                  <Typography sx={{ fontFamily: 'monospace', fontWeight: 500 }}>
                    {currentTable.table_name}
                  </Typography>
                </Box>
                <Box
                  sx={{
                    p: 2,
                    borderRadius: 'var(--radius-sm, 4px)',
                  }}
                >
                  <Typography
                    variant='body2'
                    sx={{ color: 'text.secondary', mb: 0.5 }}
                  >
                    {i18n.t('pages.database_management_page.k11')}
                  </Typography>
                  <Typography sx={{ fontWeight: 500 }}>{currentTable.table_type}</Typography>
                </Box>
                <Box
                  sx={{
                    p: 2,
                    borderRadius: 'var(--radius-sm, 4px)',
                  }}
                >
                  <Typography
                    variant='body2'
                    sx={{ color: 'text.secondary', mb: 0.5 }}
                  >
                    {i18n.t('pages.database_management_page.k12')}
                  </Typography>
                  <Typography sx={{ fontWeight: 500 }}>
                    {tableRowCount?.toLocaleString() || '-'}
                  </Typography>
                </Box>
              </Box>

              <Typography
                variant='subtitle2'
                sx={{ fontWeight: 600, mt: 1 }}
              >
                {i18n.t('pages.database_management_page.k13')}
              </Typography>

              <TableContainer
                component={Paper}
                variant='outlined'
              >
                <MuiTable size='small'>
                  <TableHead>
                    <TableRow sx={{ bgcolor: 'var(--surface-2)' }}>
                      <TableCell sx={{ fontWeight: 'bold' }}>
                        {i18n.t('pages.database_management_page.k56')}
                      </TableCell>
                      <TableCell sx={{ fontWeight: 'bold' }}>
                        {i18n.t('pages.database_management_page.k57')}
                      </TableCell>
                      <TableCell sx={{ fontWeight: 'bold' }}>
                        {i18n.t('pages.database_management_page.k58')}
                      </TableCell>
                      <TableCell sx={{ fontWeight: 'bold' }}>
                        {i18n.t('pages.database_management_page.k59')}
                      </TableCell>
                      <TableCell sx={{ fontWeight: 'bold' }}>
                        {i18n.t('pages.database_management_page.k60')}
                      </TableCell>
                      <TableCell sx={{ fontWeight: 'bold' }}>
                        {i18n.t('pages.database_management_page.k61')}
                      </TableCell>
                    </TableRow>
                  </TableHead>
                  <TableBody>
                    {tableColumns.map((col) => (
                      <TableRow key={col.column_name}>
                        <TableCell>
                          <Typography sx={{ fontFamily: 'monospace', fontWeight: 500 }}>
                            {col.column_name}
                          </Typography>
                        </TableCell>
                        <TableCell>
                          <Chip
                            label={col.data_type}
                            size='small'
                            variant='outlined'
                          />
                        </TableCell>
                        <TableCell>{col.character_maximum_length || '-'}</TableCell>
                        <TableCell>
                          {col.is_nullable === 'YES' ? (
                            <Chip
                              label={i18n.t('pages.database_management_page.k62')}
                              size='small'
                              color='default'
                              variant='outlined'
                            />
                          ) : (
                            <Chip
                              label={i18n.t('pages.database_management_page.k63')}
                              size='small'
                              color='warning'
                              variant='outlined'
                            />
                          )}
                        </TableCell>
                        <TableCell>
                          <Typography sx={{ fontFamily: 'monospace', color: 'text.secondary' }}>
                            {col.column_default || '-'}
                          </Typography>
                        </TableCell>
                        <TableCell>-</TableCell>
                      </TableRow>
                    ))}
                  </TableBody>
                </MuiTable>
              </TableContainer>
            </Box>
          )}
        </DialogContent>
        <DialogActions sx={{ px: 3, py: 2 }}>
          <Button onClick={() => setShowStructureModal(false)}>
            {i18n.t('pages.database_management_page.k64')}
          </Button>
        </DialogActions>
      </Dialog>
    </>
  );
};

export default DatabaseManagementPage;
