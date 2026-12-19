import { useState, useEffect, useMemo } from 'react';
import { ClampedTablePagination } from '@/components/ui/data/ClampedTablePagination';
import { useQuery, useMutation, useQueryClient } from '@tanstack/react-query';
import { useNavigate } from 'react-router-dom';
import { Filter, TrendingUp, TrendingDown, Minus, Plus, Pencil, Trash2 } from 'lucide-react';
import {
  Card,
  CardContent,
  CardHeader,
  Typography,
  Box,
  Paper,
  Table,
  TableHead,
  TableBody,
  TableRow,
  TableCell,
  MenuItem,
  Select,
  FormControl,
  InputLabel,
  Alert,
  Button,
  Dialog,
  DialogTitle,
  DialogContent,
  DialogActions,
  TextField,
  useTheme,
} from '@mui/material';
import i18n from '@/i18n';
import { LoadingSpinner } from '@topems/shared-components';
import { ExportButton } from '@/components/export';
import { DashboardTemplate, type StatCard } from '@/components/templates';
import { PageContainer } from '@/components/common';
import {
  BarChart,
  Bar,
  XAxis,
  YAxis,
  CartesianGrid,
  Tooltip,
  ResponsiveContainer,
  Legend,
} from 'recharts';
import { BIChartColors } from '@/components/charts/chartTheme';
import {
  getComparisonResult,
  runComparison,
  listComparisons,
  createComparison,
  updateComparison,
  deleteComparison,
  type ComparisonResult,
  type ComparisonAnalysis,
} from '@/api/bi';
import { designTokens } from '@/theme/tokens';
import { logger } from '@/utils/logger';
import { BI_PATHS } from '@/module-configs/bi/config';
import { QUERY_KEYS } from '@/lib/reactQuery';

const ct = designTokens.colors;
interface ComparisonRow {
  id: string;
  comparisonItem: string;
  indicatorA: number;
  indicatorB: number;
  difference: number;
  changeRate: number;
}
const BIComparisonPage = () => {
  const theme = useTheme();
  const queryClient = useQueryClient();
  const navigate = useNavigate();
  const [error, setError] = useState<string | null>(null);
  const [filteredData, setFilteredData] = useState<ComparisonRow[]>([]);
  const [timeRange, setTimeRange] = useState<string>('2024H1');
  const [comparisonDimension, setComparisonDimension] = useState<string>('halfYear');
  const [page, setPage] = useState(0);
  const [rowsPerPage, setRowsPerPage] = useState(10);
  const [currentComparisonId, setCurrentComparisonId] = useState<string | null>(null);
  const [createOpen, setCreateOpen] = useState(false);
  const [createForm, setCreateForm] = useState({
    name: '',
    dimensionA: '',
    dimensionB: '',
    indicators: '',
  });
  const [renameOpen, setRenameOpen] = useState(false);
  const [renameName, setRenameName] = useState('');
  const [deleteTarget, setDeleteTarget] = useState<ComparisonAnalysis | null>(null);
  const comparisonsQuery = useQuery<ComparisonAnalysis[]>({
    queryKey: QUERY_KEYS.AD_HOC.BI_COMPARISONS_BASE,
    queryFn: async () => {
      const res = await listComparisons();
      if (res.success && res.data) {
        return res.data.items || [];
      }
      return [];
    },
    staleTime: 5 * 60 * 1000,
  });
  const comparisons = useMemo(() => comparisonsQuery.data ?? [], [comparisonsQuery.data]);
  useEffect(() => {
    if (comparisons.length > 0 && !currentComparisonId) {
      setCurrentComparisonId(comparisons[0].id);
    }
  }, [comparisons, currentComparisonId]);
  const comparisonResultQuery = useQuery<ComparisonRow[]>({
    queryKey: [...QUERY_KEYS.AD_HOC.BI_COMPARISON_RESULT_BASE, currentComparisonId],
    queryFn: async () => {
      if (!currentComparisonId) return [];
      const res = await getComparisonResult(currentComparisonId);
      if (res.success && res.data) {
        const result: ComparisonResult = res.data;
        return result.data.map((item, index) => ({
          id: `${index + 1}`,
          comparisonItem: item.indicator,
          indicatorA: item.value_a,
          indicatorB: item.value_b,
          difference: item.difference,
          changeRate: item.change_rate,
        }));
      }
      return [];
    },
    enabled: !!currentComparisonId,
    staleTime: 5 * 60 * 1000,
  });
  const data = useMemo(() => comparisonResultQuery.data ?? [], [comparisonResultQuery.data]);
  const loading = comparisonResultQuery.isLoading;
  useEffect(() => {
    if (comparisonResultQuery.isError) {
      logger.error('Failed to load comparison data:', comparisonResultQuery.error);
      setError(i18n.t('bi.bi_comparison_page.fail'));
    } else {
      setError(null);
    }
  }, [comparisonResultQuery.isError, comparisonResultQuery.error]);
  useEffect(() => {
    setFilteredData(data);
    setPage(0);
  }, [timeRange, comparisonDimension, data]);
  const runMutation = useMutation({
    mutationFn: (id: string) => runComparison(id),
    onSuccess: (res) => {
      if (res.success) {
        queryClient.invalidateQueries({
          queryKey: [...QUERY_KEYS.AD_HOC.BI_COMPARISON_RESULT_BASE, currentComparisonId],
          exact: false,
          refetchType: 'active',
        });
      }
    },
    onError: (e: unknown) => {
      logger.error('Failed to run comparison:', e);
      setError(i18n.t('bi.bi_comparison_page.fail_1'));
    },
  });
  const createMutation = useMutation({
    mutationFn: (payload: Partial<ComparisonAnalysis>) => createComparison(payload),
    onSuccess: (res) => {
      queryClient.invalidateQueries({
        queryKey: QUERY_KEYS.AD_HOC.BI_COMPARISONS_BASE,
        exact: false,
        refetchType: 'active',
      });
      const createdId = (res?.data as ComparisonAnalysis | undefined)?.id;
      if (createdId) setCurrentComparisonId(createdId);
      setCreateOpen(false);
      setCreateForm({ name: '', dimensionA: '', dimensionB: '', indicators: '' });
    },
    onError: (e: unknown) => {
      logger.error('Failed to create comparison:', e);
      setError(i18n.t('bi.bi_comparison_page.fail_1'));
    },
  });
  const renameMutation = useMutation({
    mutationFn: ({ id, name }: { id: string; name: string }) => updateComparison(id, { name }),
    onSuccess: () => {
      queryClient.invalidateQueries({
        queryKey: QUERY_KEYS.AD_HOC.BI_COMPARISONS_BASE,
        exact: false,
        refetchType: 'active',
      });
      setRenameOpen(false);
    },
    onError: (e: unknown) => {
      logger.error('Failed to rename comparison:', e);
      setError(i18n.t('bi.bi_comparison_page.fail_1'));
    },
  });
  const deleteMutation = useMutation({
    mutationFn: (id: string) => deleteComparison(id),
    onSuccess: () => {
      queryClient.invalidateQueries({
        queryKey: QUERY_KEYS.AD_HOC.BI_COMPARISONS_BASE,
        exact: false,
        refetchType: 'active',
      });
      setDeleteTarget(null);
      setCurrentComparisonId(null);
    },
    onError: (e: unknown) => {
      logger.error('Failed to delete comparison:', e);
      setError(i18n.t('bi.bi_comparison_page.fail_1'));
    },
  });
  const currentComparison = comparisons.find((c) => c.id === currentComparisonId) ?? null;
  const handleCreateComparison = () => {
    const indicators = createForm.indicators
      .split(',')
      .map((item) => item.trim())
      .filter(Boolean);
    createMutation.mutate({
      name: createForm.name.trim(),
      comparison_type: comparisonDimension,
      dimension_a: createForm.dimensionA.trim(),
      dimension_b: createForm.dimensionB.trim(),
      indicators,
    } as Partial<ComparisonAnalysis>);
  };
  const handleRefresh = () => {
    if (!currentComparisonId) {
      setError(i18n.t('bi.bi_comparison_page.create'));
      return;
    }
    setError(null);
    runMutation.mutate(currentComparisonId);
  };
  const handleChangePage = (_: unknown, newPage: number) => {
    setPage(newPage);
  };
  const handleChangeRowsPerPage = (event: React.ChangeEvent<HTMLInputElement>) => {
    setRowsPerPage(parseInt(event.target.value, 10));
    setPage(0);
  };
  const exportData = filteredData.map((item) => ({
    [i18n.t('pages.bi_comparison_page.k0')]: item.comparisonItem,
    [i18n.t('pages.bi_comparison_page.a_1')]: item.indicatorA,
    [i18n.t('pages.bi_comparison_page.b_2')]: item.indicatorB,
    [i18n.t('pages.bi_comparison_page.k3')]: item.difference,
    [i18n.t('pages.bi_comparison_page.k4')]: `${item.changeRate.toFixed(2)}%`,
  }));
  // 构建统计数据卡片
  const statsCards: StatCard[] = [
    {
      id: 'total-items',
      title: i18n.t('bi.bi_comparison_page.total_comparison_items'),
      value: filteredData.length,
      icon: <TrendingUp size={24} />,
      color: 'primary',
    },
    {
      id: 'positive-change',
      title: i18n.t('bi.bi_comparison_page.increased_items_count'),
      value: filteredData.filter((d) => d.changeRate > 0).length,
      icon: <TrendingUp size={24} />,
      color: 'success',
    },
    {
      id: 'negative-change',
      title: i18n.t('bi.bi_comparison_page.decreased_items_count'),
      value: filteredData.filter((d) => d.changeRate < 0).length,
      icon: <TrendingDown size={24} />,
      color: 'error',
    },
  ];
  // 构建对比图表数据
  const chartData = filteredData.map((item) => ({
    name: item.comparisonItem,
    [i18n.t('pages.bi_comparison_page.a_5')]: item.indicatorA,
    [i18n.t('pages.bi_comparison_page.b_6')]: item.indicatorB,
  }));
  if (loading) {
    return (
      <Box
        sx={{
          minHeight: '100vh',
          bgcolor: 'var(--surface-2)',
          display: 'flex',
          alignItems: 'center',
          justifyContent: 'center',
        }}
      >
        <LoadingSpinner size='lg' />
      </Box>
    );
  }
  return (
    <PageContainer
      title={i18n.t('bi.bi_comparison_page.comparison_analysis_title')}
      subtitle={i18n.t('bi.bi_comparison_page.time')}
      padding={false}
      maxWidth={false}
    >
      <DashboardTemplate
        autoTitle={false}
        title=''
        subtitle=''
        breadcrumbs={[
          { label: i18n.t('bi.bi_comparison_page.home'), href: '/dashboard' },
          { label: 'BI' },
          { label: i18n.t('bi.bi_comparison_page.comparison_analysis_tab') },
        ]}
        stats={statsCards}
        loading={loading}
        onRefresh={handleRefresh}
      >
        {error && (
          <Alert
            severity='error'
            sx={{ mb: 3 }}
          >
            {error}
          </Alert>
        )}
        {comparisons.length === 0 && (
          <Card sx={{ mb: 3 }}>
            <CardContent>
              <Box sx={{ textAlign: 'center', py: 8 }}>
                <Typography
                  variant='h6'
                  sx={{ mb: 2 }}
                >
                  {i18n.t('pages.bi_comparison_page.k7')}
                </Typography>
                <Typography
                  variant='body2'
                  color='textSecondary'
                >
                  {i18n.t('pages.bi_comparison_page.k8')}
                </Typography>
              </Box>
            </CardContent>
          </Card>
        )}
        {/* Filter conditions */}
        <Card sx={{ mb: 3 }}>
          <CardContent>
            <Box sx={{ display: 'flex', alignItems: 'center', gap: 2 }}>
              <Filter sx={{ color: 'text.secondary' }} />
              <Typography
                variant='subtitle2'
                sx={{ fontWeight: 600, color: 'grey.700' }}
              >
                {i18n.t('pages.bi_comparison_page.k9')}
              </Typography>
            </Box>
            <Box sx={{ display: 'flex', gap: 2, mt: 2 }}>
              {comparisons.length > 0 && (
                <FormControl
                  size='small'
                  sx={{ minWidth: 200 }}
                >
                  <InputLabel>{i18n.t('bi.bi_comparison_page.k0')}</InputLabel>
                  <Select
                    value={currentComparisonId || ''}
                    label={i18n.t('bi.bi_comparison_page.comparison_scheme')}
                    onChange={(e) => setCurrentComparisonId(e.target.value)}
                  >
                    {comparisons.map((comp) => (
                      <MenuItem
                        key={comp.id}
                        value={comp.id}
                      >
                        {comp.name}
                      </MenuItem>
                    ))}
                  </Select>
                </FormControl>
              )}
              <FormControl
                size='small'
                sx={{ minWidth: 150 }}
              >
                <InputLabel>{i18n.t('bi.bi_comparison_page.k1')}</InputLabel>
                <Select
                  value={timeRange}
                  label={i18n.t('bi.bi_comparison_page.time_1')}
                  onChange={(e) => setTimeRange(e.target.value)}
                >
                  <MenuItem value='all'>{i18n.t('bi.bi_comparison_page.k2')}</MenuItem>
                  <MenuItem value='2024H1'>{i18n.t('bi.bi_comparison_page.k13')}</MenuItem>
                  <MenuItem value='2024H2'>{i18n.t('bi.bi_comparison_page.k14')}</MenuItem>
                  <MenuItem value='2023'>{i18n.t('bi.bi_comparison_page.k15')}</MenuItem>
                </Select>
              </FormControl>
              <FormControl
                size='small'
                sx={{ minWidth: 150 }}
              >
                <InputLabel>{i18n.t('bi.bi_comparison_page.k3')}</InputLabel>
                <Select
                  value={comparisonDimension}
                  label={i18n.t('bi.bi_comparison_page.comparison_dimension')}
                  onChange={(e) => setComparisonDimension(e.target.value)}
                >
                  <MenuItem value='halfYear'>{i18n.t('bi.bi_comparison_page.k4')}</MenuItem>
                  <MenuItem value='quarterly'>{i18n.t('bi.bi_comparison_page.k5')}</MenuItem>
                  <MenuItem value='monthly'>{i18n.t('bi.bi_comparison_page.k6')}</MenuItem>
                  <MenuItem value='yearly'>{i18n.t('bi.bi_comparison_page.k7')}</MenuItem>
                </Select>
              </FormControl>
              <Box sx={{ flex: 1 }} />
              <Button
                variant='contained'
                startIcon={<Plus size={16} />}
                onClick={() => setCreateOpen(true)}
              >
                {i18n.t('bi.bi_comparison_page.k40')}
              </Button>
              <Button
                variant='outlined'
                startIcon={<Pencil size={16} />}
                disabled={!currentComparison}
                onClick={() => {
                  setRenameName(currentComparison?.name ?? '');
                  setRenameOpen(true);
                }}
              >
                {i18n.t('bi.bi_comparison_page.k41')}
              </Button>
              <Button
                variant='outlined'
                color='error'
                startIcon={<Trash2 size={16} />}
                disabled={!currentComparison}
                onClick={() => setDeleteTarget(currentComparison)}
              >
                {i18n.t('bi.bi_comparison_page.k42')}
              </Button>
              <Button
                variant='outlined'
                onClick={() => navigate(BI_PATHS.dashboard)}
              >
                {i18n.t('pages.bi_comparison_page.k10')}
              </Button>
              <ExportButton
                data={exportData}
                columns={[
                  i18n.t('bi.bi_comparison_page.comparison_item_label'),
                  i18n.t('bi.bi_comparison_page.scheme_a_label'),
                  i18n.t('bi.bi_comparison_page.scheme_b_label'),
                  i18n.t('bi.bi_comparison_page.difference'),
                  i18n.t('bi.bi_comparison_page.k18'),
                ]}
                filename='bi-comparison-data'
              />
            </Box>
          </CardContent>
        </Card>
        {/* Comparison chart */}
        <Card sx={{ mb: 3 }}>
          <CardHeader
            title={i18n.t('bi.bi_comparison_page.trend_comparison_title')}
            subheader={i18n.t('bi.bi_comparison_page.change_rate_trend')}
          />
          <CardContent>
            <ResponsiveContainer
              width='100%'
              height={300}
            >
              <BarChart data={chartData}>
                <CartesianGrid
                  strokeDasharray='3 3'
                  stroke={ct.border.default}
                />
                <XAxis
                  dataKey='name'
                  tick={{ fill: theme.palette.text.secondary, fontSize: 12 }}
                  angle={-45}
                  textAnchor='end'
                  height={80}
                />
                <YAxis tick={{ fill: theme.palette.text.secondary, fontSize: 12 }} />
                <Tooltip />
                <Legend
                  formatter={(v) => <span style={{ color: 'var(--text-secondary)' }}>{v}</span>}
                />
                <Bar
                  dataKey={i18n.t('bi.bi_comparison_page.scheme_a_label')}
                  fill={BIChartColors.series[0]}
                  radius={[4, 4, 0, 0]}
                />
                <Bar
                  dataKey={i18n.t('bi.bi_comparison_page.scheme_b_label')}
                  fill={BIChartColors.series[1]}
                  radius={[4, 4, 0, 0]}
                />
              </BarChart>
            </ResponsiveContainer>
          </CardContent>
        </Card>
        {/* Comparison data table */}
        <Card>
          <CardHeader
            title={i18n.t('bi.bi_comparison_page.comparison_details_title')}
            subheader={i18n.t('bi.bi_comparison_page.comparison_item_details')}
          />
          <CardContent>
            <Paper sx={{ overflow: 'auto' }}>
              <Table>
                <TableHead>
                  <TableRow>
                    <TableCell sx={{ fontWeight: 600, bgcolor: 'var(--surface-2)' }}>
                      {i18n.t('bi.bi_comparison_page.k8')}
                    </TableCell>
                    <TableCell sx={{ fontWeight: 600, bgcolor: 'var(--surface-2)' }}>
                      {i18n.t('bi.bi_comparison_page.a_9')}
                    </TableCell>
                    <TableCell sx={{ fontWeight: 600, bgcolor: 'var(--surface-2)' }}>
                      {i18n.t('bi.bi_comparison_page.b_10')}
                    </TableCell>
                    <TableCell sx={{ fontWeight: 600, bgcolor: 'var(--surface-2)' }}>
                      {i18n.t('bi.bi_comparison_page.k11')}
                    </TableCell>
                    <TableCell sx={{ fontWeight: 600, bgcolor: 'var(--surface-2)' }}>
                      {i18n.t('bi.bi_comparison_page.k12')}
                    </TableCell>
                  </TableRow>
                </TableHead>
                <TableBody>
                  {filteredData
                    .slice(page * rowsPerPage, page * rowsPerPage + rowsPerPage)
                    .map((row) => (
                      <TableRow
                        key={row.id}
                        hover
                      >
                        <TableCell sx={{ fontWeight: 500 }}>{row.comparisonItem}</TableCell>
                        <TableCell>{row.indicatorA.toLocaleString()}</TableCell>
                        <TableCell>{row.indicatorB.toLocaleString()}</TableCell>
                        <TableCell
                          sx={{
                            color:
                              row.difference > 0
                                ? 'error.main'
                                : row.difference < 0
                                  ? 'success.main'
                                  : 'grey.600',
                            fontWeight: 500,
                          }}
                        >
                          <Box
                            sx={{
                              display: 'flex',
                              alignItems: 'center',
                              gap: 0.5,
                            }}
                          >
                            {row.difference > 0 ? (
                              <TrendingUp size={14} />
                            ) : row.difference < 0 ? (
                              <TrendingDown size={14} />
                            ) : (
                              <Minus size={14} />
                            )}
                            {row.difference > 0 ? '+' : ''}
                            {row.difference.toLocaleString()}
                          </Box>
                        </TableCell>
                        <TableCell
                          sx={{
                            color:
                              row.changeRate > 0
                                ? 'error.main'
                                : row.changeRate < 0
                                  ? 'success.main'
                                  : 'grey.600',
                            fontWeight: 500,
                          }}
                        >
                          <Box
                            sx={{
                              display: 'flex',
                              alignItems: 'center',
                              gap: 0.5,
                            }}
                          >
                            {row.changeRate > 0 ? (
                              <TrendingUp size={14} />
                            ) : row.changeRate < 0 ? (
                              <TrendingDown size={14} />
                            ) : (
                              <Minus size={14} />
                            )}
                            {row.changeRate > 0 ? '+' : ''}
                            {row.changeRate.toFixed(2)}%
                          </Box>
                        </TableCell>
                      </TableRow>
                    ))}
                </TableBody>
              </Table>
              <ClampedTablePagination
                rowsPerPageOptions={[5, 10, 20, 50]}
                component='div'
                count={filteredData.length}
                page={page}
                onPageChange={handleChangePage}
                rowsPerPage={rowsPerPage}
                onRowsPerPageChange={handleChangeRowsPerPage}
                labelRowsPerPage={i18n.t('bi.bi_comparison_page.rows_per_page')}
              />
            </Paper>
          </CardContent>
        </Card>
      </DashboardTemplate>
      <Dialog
        open={createOpen}
        onClose={() => setCreateOpen(false)}
        maxWidth='sm'
        fullWidth
      >
        <DialogTitle>{i18n.t('bi.bi_comparison_page.k40')}</DialogTitle>
        <DialogContent sx={{ mt: 1 }}>
          <TextField
            label={i18n.t('bi.bi_comparison_page.k43')}
            fullWidth
            value={createForm.name}
            onChange={(e) => setCreateForm((prev) => ({ ...prev, name: e.target.value }))}
            sx={{ mt: 2, mb: 2 }}
          />
          <Box sx={{ display: 'flex', gap: 2 }}>
            <TextField
              label={i18n.t('bi.bi_comparison_page.k49')}
              value={createForm.dimensionA}
              onChange={(e) => setCreateForm((prev) => ({ ...prev, dimensionA: e.target.value }))}
              sx={{ flex: 1 }}
            />
            <TextField
              label={i18n.t('bi.bi_comparison_page.k50')}
              value={createForm.dimensionB}
              onChange={(e) => setCreateForm((prev) => ({ ...prev, dimensionB: e.target.value }))}
              sx={{ flex: 1 }}
            />
          </Box>
          <TextField
            label={i18n.t('bi.bi_comparison_page.k44')}
            fullWidth
            value={createForm.indicators}
            onChange={(e) => setCreateForm((prev) => ({ ...prev, indicators: e.target.value }))}
            sx={{ mt: 2 }}
          />
        </DialogContent>
        <DialogActions>
          <Button onClick={() => setCreateOpen(false)}>
            {i18n.t('bi.bi_comparison_page.k48')}
          </Button>
          <Button
            variant='contained'
            disabled={
              createMutation.isPending ||
              !createForm.name.trim() ||
              !createForm.dimensionA.trim() ||
              !createForm.dimensionB.trim()
            }
            onClick={handleCreateComparison}
          >
            {i18n.t('bi.bi_comparison_page.k47')}
          </Button>
        </DialogActions>
      </Dialog>
      <Dialog
        open={renameOpen}
        onClose={() => setRenameOpen(false)}
        maxWidth='xs'
        fullWidth
      >
        <DialogTitle>{i18n.t('bi.bi_comparison_page.k41')}</DialogTitle>
        <DialogContent>
          <TextField
            label={i18n.t('bi.bi_comparison_page.k43')}
            fullWidth
            value={renameName}
            onChange={(e) => setRenameName(e.target.value)}
            sx={{ mt: 2 }}
          />
        </DialogContent>
        <DialogActions>
          <Button onClick={() => setRenameOpen(false)}>
            {i18n.t('bi.bi_comparison_page.k48')}
          </Button>
          <Button
            variant='contained'
            disabled={renameMutation.isPending || !renameName.trim() || !currentComparison}
            onClick={() =>
              currentComparison &&
              renameMutation.mutate({ id: currentComparison.id, name: renameName.trim() })
            }
          >
            {i18n.t('bi.bi_comparison_page.k47')}
          </Button>
        </DialogActions>
      </Dialog>
      <Dialog
        open={!!deleteTarget}
        onClose={() => setDeleteTarget(null)}
        maxWidth='xs'
        fullWidth
      >
        <DialogTitle>{i18n.t('bi.bi_comparison_page.k42')}</DialogTitle>
        <DialogContent>
          <Typography variant='body2'>
            {i18n.t('bi.bi_comparison_page.k46')}
            {deleteTarget ? ` (${deleteTarget.name})` : ''}
          </Typography>
        </DialogContent>
        <DialogActions>
          <Button onClick={() => setDeleteTarget(null)}>
            {i18n.t('bi.bi_comparison_page.k48')}
          </Button>
          <Button
            variant='contained'
            color='error'
            disabled={deleteMutation.isPending}
            onClick={() => deleteTarget && deleteMutation.mutate(deleteTarget.id)}
          >
            {i18n.t('bi.bi_comparison_page.k42')}
          </Button>
        </DialogActions>
      </Dialog>
    </PageContainer>
  );
};
export default BIComparisonPage;
