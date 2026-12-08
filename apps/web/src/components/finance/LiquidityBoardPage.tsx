import React, { useMemo, useState } from 'react';
import { useMutation, useQuery } from '@tanstack/react-query';
import {
  Alert,
  Box,
  Button,
  Card,
  CardContent,
  Chip,
  CircularProgress,
  Table,
  TableBody,
  TableCell,
  TableContainer,
  TableHead,
  TableRow,
  Typography,
} from '@mui/material';
import { Gauge, Play, RefreshCw } from 'lucide-react';
import { useTranslation } from 'react-i18next';
import { PageContainer } from '@/components/common';
import { ErrorEmptyState, ListEmptyState } from '@topems/shared-components';
import { treasuryV58Api, type OptimizationResult } from '@/api/finance/treasuryV58';
import { useNotification } from '@/hooks/useNotification';

const SNAPSHOT_KEY = ['finance', 'treasury-v58', 'liquidity-snapshot'] as const;

const formatMoney = (value: number): string =>
  value.toLocaleString('zh-CN', { minimumFractionDigits: 2, maximumFractionDigits: 2 });

const positionColor = (position: string): 'error' | 'warning' | 'success' | 'default' => {
  if (position === 'below_minimum') return 'error';
  if (position === 'above_maximum') return 'warning';
  if (position === 'within_range') return 'success';
  return 'default';
};

const LiquidityBoardPage: React.FC = () => {
  const { t } = useTranslation();
  const { success, error: notifyError } = useNotification();
  const [optimization, setOptimization] = useState<OptimizationResult[]>([]);

  const snapshotQuery = useQuery({
    queryKey: SNAPSHOT_KEY,
    queryFn: async () => {
      const res = await treasuryV58Api.getLiquiditySnapshot();
      if (!res.success) throw new Error(res.message);
      return res.data;
    },
  });

  const optimizeMutation = useMutation({
    mutationFn: () => treasuryV58Api.optimizeLiquidity({}),
    onSuccess: (res) => {
      if (!res.success) {
        notifyError(res.message);
        return;
      }
      setOptimization(res.data ?? []);
      success(t('finance.liquidity.optimize_success'));
    },
    onError: (err: unknown) => notifyError(err instanceof Error ? err.message : String(err)),
  });

  const snapshot = snapshotQuery.data;
  const entities = useMemo(() => snapshot?.entities ?? [], [snapshot]);

  const renderContent = () => {
    if (snapshotQuery.isPending) {
      return (
        <Box sx={{ display: 'flex', justifyContent: 'center', py: 8 }}>
          <CircularProgress />
        </Box>
      );
    }
    if (snapshotQuery.isError) {
      return (
        <ErrorEmptyState
          error={snapshotQuery.error instanceof Error ? snapshotQuery.error.message : undefined}
          onRetry={() => void snapshotQuery.refetch()}
        />
      );
    }
    if (!snapshot || entities.length === 0) {
      return (
        <ListEmptyState
          title={t('finance.liquidity.empty_title')}
          description={t('finance.liquidity.empty_desc')}
        />
      );
    }
    return (
      <>
        <Alert
          severity='warning'
          sx={{ mb: 2 }}
        >
          {t('finance.liquidity.estimate_warning')}
        </Alert>
        <Box
          sx={{
            display: 'grid',
            gridTemplateColumns: { xs: '1fr', md: 'repeat(3, 1fr)' },
            gap: 2,
            mb: 2,
          }}
        >
          <Card>
            <CardContent>
              <Typography
                variant='caption'
                color='text.secondary'
              >
                {t('finance.liquidity.summary_entities')}
              </Typography>
              <Typography variant='h5'>{snapshot.entity_count}</Typography>
            </CardContent>
          </Card>
          <Card>
            <CardContent>
              <Typography
                variant='caption'
                color='text.secondary'
              >
                {t('finance.liquidity.summary_target')}
              </Typography>
              <Typography variant='h5'>{formatMoney(snapshot.total_target_balance)}</Typography>
            </CardContent>
          </Card>
          <Card>
            <CardContent>
              <Typography
                variant='caption'
                color='text.secondary'
              >
                {t('finance.liquidity.summary_range')}
              </Typography>
              <Typography variant='h6'>
                {`${formatMoney(snapshot.total_min_balance)} ~ ${formatMoney(
                  snapshot.total_max_balance
                )}`}
              </Typography>
            </CardContent>
          </Card>
        </Box>

        <TableContainer>
          <Table size='small'>
            <TableHead>
              <TableRow>
                <TableCell>{t('finance.liquidity.col_entity')}</TableCell>
                <TableCell>{t('finance.liquidity.col_currency')}</TableCell>
                <TableCell align='right'>{t('finance.liquidity.col_current')}</TableCell>
                <TableCell align='right'>{t('finance.liquidity.col_min')}</TableCell>
                <TableCell align='right'>{t('finance.liquidity.col_max')}</TableCell>
                <TableCell align='right'>{t('finance.liquidity.col_target')}</TableCell>
                <TableCell>{t('finance.liquidity.col_position')}</TableCell>
              </TableRow>
            </TableHead>
            <TableBody>
              {entities.map((item) => (
                <TableRow
                  key={item.entity_id}
                  hover
                >
                  <TableCell>{item.entity_id}</TableCell>
                  <TableCell>{item.currency}</TableCell>
                  <TableCell align='right'>{formatMoney(item.current_balance)}</TableCell>
                  <TableCell align='right'>{formatMoney(item.min_balance)}</TableCell>
                  <TableCell align='right'>{formatMoney(item.max_balance)}</TableCell>
                  <TableCell align='right'>{formatMoney(item.target_balance)}</TableCell>
                  <TableCell>
                    <Chip
                      size='small'
                      color={positionColor(item.position)}
                      label={t(`finance.liquidity.position_${item.position}`, item.position)}
                    />
                  </TableCell>
                </TableRow>
              ))}
            </TableBody>
          </Table>
        </TableContainer>
      </>
    );
  };

  return (
    <PageContainer
      title={t('finance.liquidity.title')}
      subtitle={t('finance.liquidity.subtitle')}
      headerActions={
        <Box sx={{ display: 'flex', gap: 1 }}>
          <Button
            variant='outlined'
            startIcon={<RefreshCw size={16} />}
            onClick={() => void snapshotQuery.refetch()}
            disabled={snapshotQuery.isFetching}
          >
            {t('common.refresh')}
          </Button>
          <Button
            variant='contained'
            startIcon={<Play size={16} />}
            onClick={() => optimizeMutation.mutate()}
            disabled={optimizeMutation.isPending || entities.length === 0}
          >
            {t('finance.liquidity.optimize')}
          </Button>
        </Box>
      }
    >
      <Card>
        <CardContent>{renderContent()}</CardContent>
      </Card>

      {optimization.length > 0 && (
        <Card sx={{ mt: 2 }}>
          <CardContent>
            <Box sx={{ display: 'flex', alignItems: 'center', gap: 1, mb: 1 }}>
              <Gauge size={18} />
              <Typography variant='subtitle1'>{t('finance.liquidity.optimize_result')}</Typography>
            </Box>
            <TableContainer>
              <Table size='small'>
                <TableHead>
                  <TableRow>
                    <TableCell>{t('finance.liquidity.col_entity')}</TableCell>
                    <TableCell align='right'>{t('finance.liquidity.col_savings')}</TableCell>
                    <TableCell>{t('finance.liquidity.col_risk')}</TableCell>
                  </TableRow>
                </TableHead>
                <TableBody>
                  {optimization.map((item) => (
                    <TableRow
                      key={item.id}
                      hover
                    >
                      <TableCell>{item.entity_id}</TableCell>
                      <TableCell align='right'>{formatMoney(item.projected_savings)}</TableCell>
                      <TableCell>{item.risk_level}</TableCell>
                    </TableRow>
                  ))}
                </TableBody>
              </Table>
            </TableContainer>
          </CardContent>
        </Card>
      )}
    </PageContainer>
  );
};

export default LiquidityBoardPage;
