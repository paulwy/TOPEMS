/**
 * ERP · MDM 网关联调台（/erp/master-data/gateway）
 *
 * 后端 `master_data_gateway.rs` 的路由/批量/聚合/统计四条。
 * 实现是**进程内内存态**网关（lazy_static ApiGatewayStore，路由表硬编码、响应不落库也不转发下游），
 * 页面据此定位为「联调/自测台」，并在顶部明确标注，避免被当成生产级网关能力。
 */
import { designTokens } from '@topems/tokens';
import React, { useState } from 'react';
import {
  Alert,
  Box,
  Button,
  Card,
  CardContent,
  Chip,
  CircularProgress,
  Divider,
  Paper,
  Table,
  TableBody,
  TableCell,
  TableContainer,
  TableHead,
  TableRow,
  TextField,
  Typography,
} from '@mui/material';
import { Send, Layers, BarChart3, Radio } from 'lucide-react';
import { useMutation, useQuery } from '@tanstack/react-query';
import { PageContainer } from '@/components/common';
import { useNotificationStore } from '@/store';
import { extractErrorMessage } from '@/utils/errors';
import {
  mdmGatewayApi,
  type GatewayRouteRequest,
  type GatewayResponse,
} from '@/api/erp/mdmGateway';
import i18n from '@/i18n';

const DEFAULT_BODY = '{\n  "success": true\n}';

const parseBody = (raw: string): unknown => {
  const trimmed = raw.trim();
  if (!trimmed) return undefined;
  return JSON.parse(trimmed) as unknown;
};

const MdmGatewayPage: React.FC = () => {
  const addNotification = useNotificationStore((state) => state.addNotification);

  const [path, setPath] = useState('/api/erp/master-data/entities');
  const [method, setMethod] = useState('GET');
  const [body, setBody] = useState(DEFAULT_BODY);
  const [batchPaths, setBatchPaths] = useState(
    '/api/erp/master-data/entities\n/api/erp/master-data/sync'
  );
  const [singleResult, setSingleResult] = useState<GatewayResponse | null>(null);
  const [batchResult, setBatchResult] = useState<GatewayResponse[] | null>(null);

  const statsQuery = useQuery({
    queryKey: ['erp', 'mdm-gateway', 'stats'],
    queryFn: async () => {
      const res = await mdmGatewayApi.stats();
      return res.data ?? null;
    },
    staleTime: 30 * 1000,
  });

  const routeMutation = useMutation({
    mutationFn: (req: GatewayRouteRequest) => mdmGatewayApi.route(req),
    onSuccess: (res) => {
      setSingleResult(res.data ?? null);
      addNotification({ type: 'success', message: i18n.t('erp.mdm_gateway_page.route_ok') });
      void statsQuery.refetch();
    },
    onError: (err) => addNotification({ type: 'error', message: extractErrorMessage(err) }),
  });

  const batchMutation = useMutation({
    mutationFn: (requests: GatewayRouteRequest[]) => mdmGatewayApi.batch(requests),
    onSuccess: (res) => {
      setBatchResult(res.data ?? []);
      addNotification({ type: 'success', message: i18n.t('erp.mdm_gateway_page.batch_ok') });
      void statsQuery.refetch();
    },
    onError: (err) => addNotification({ type: 'error', message: extractErrorMessage(err) }),
  });

  const handleRoute = () => {
    try {
      routeMutation.mutate({
        path: path.trim(),
        method,
        body: parseBody(body),
      });
    } catch {
      addNotification({ type: 'error', message: i18n.t('erp.mdm_gateway_page.invalid_json') });
    }
  };

  const handleBatch = () => {
    const requests: GatewayRouteRequest[] = batchPaths
      .split('\n')
      .map((line) => line.trim())
      .filter(Boolean)
      .map((line) => ({ path: line, method }));
    if (requests.length === 0) return;
    batchMutation.mutate(requests);
  };

  const stats = statsQuery.data;

  return (
    <PageContainer
      title={i18n.t('erp.mdm_gateway_page.title')}
      subtitle={i18n.t('erp.mdm_gateway_page.subtitle')}
      maxWidth='lg'
    >
      <Alert
        severity='info'
        sx={{ mb: 3 }}
      >
        {i18n.t('erp.mdm_gateway_page.memory_notice')}
      </Alert>

      <Box sx={{ display: 'grid', gap: 3 }}>
        <Card>
          <CardContent>
            <Typography
              variant='subtitle1'
              sx={{ display: 'flex', alignItems: 'center', gap: 1 }}
            >
              <Radio size={18} />
              {i18n.t('erp.mdm_gateway_page.stats_title')}
            </Typography>
            {statsQuery.isLoading ? (
              <CircularProgress
                size={20}
                sx={{ mt: 2 }}
              />
            ) : (
              <Box sx={{ display: 'flex', gap: 2, mt: 2, flexWrap: 'wrap' }}>
                <Chip
                  icon={<BarChart3 size={14} />}
                  label={`${i18n.t('erp.mdm_gateway_page.stat_requests')}: ${stats?.total_requests ?? 0}`}
                />
                <Chip
                  label={`${i18n.t('erp.mdm_gateway_page.stat_errors')}: ${stats?.error_count ?? 0}`}
                />
                <Chip
                  label={`${i18n.t('erp.mdm_gateway_page.stat_latency')}: ${stats?.avg_latency_ms ?? 0} ms`}
                />
                <Chip
                  label={`${i18n.t('erp.mdm_gateway_page.stat_routes')}: ${stats?.routes_count ?? 0}`}
                />
              </Box>
            )}
            {stats?.routes && stats.routes.length > 0 && (
              <TableContainer
                component={Paper}
                sx={{ mt: 2 }}
              >
                <Table size='small'>
                  <TableHead>
                    <TableRow>
                      <TableCell>{i18n.t('erp.mdm_gateway_page.col_path')}</TableCell>
                      <TableCell>{i18n.t('erp.mdm_gateway_page.col_target')}</TableCell>
                      <TableCell>{i18n.t('erp.mdm_gateway_page.col_methods')}</TableCell>
                      <TableCell>{i18n.t('erp.mdm_gateway_page.col_rate')}</TableCell>
                    </TableRow>
                  </TableHead>
                  <TableBody>
                    {stats.routes.map((route) => (
                      <TableRow key={route.path}>
                        <TableCell>{route.path}</TableCell>
                        <TableCell>{route.target_service}</TableCell>
                        <TableCell>{route.methods.join(' / ')}</TableCell>
                        <TableCell>{route.rate_limit}</TableCell>
                      </TableRow>
                    ))}
                  </TableBody>
                </Table>
              </TableContainer>
            )}
          </CardContent>
        </Card>

        <Card>
          <CardContent>
            <Typography
              variant='subtitle1'
              sx={{ display: 'flex', alignItems: 'center', gap: 1 }}
            >
              <Send size={18} />
              {i18n.t('erp.mdm_gateway_page.route_title')}
            </Typography>
            <Box sx={{ display: 'grid', gap: 2, mt: 2 }}>
              <Box sx={{ display: 'flex', gap: 2, flexWrap: 'wrap' }}>
                <TextField
                  label={i18n.t('erp.mdm_gateway_page.field_path')}
                  size='small'
                  sx={{ flex: '2 1 320px' }}
                  value={path}
                  onChange={(e) => setPath(e.target.value)}
                />
                <TextField
                  label={i18n.t('erp.mdm_gateway_page.field_method')}
                  size='small'
                  sx={{ flex: '1 1 120px' }}
                  value={method}
                  onChange={(e) => setMethod(e.target.value.toUpperCase())}
                />
              </Box>
              <TextField
                label={i18n.t('erp.mdm_gateway_page.field_body')}
                multiline
                minRows={4}
                value={body}
                onChange={(e) => setBody(e.target.value)}
              />
              <Box>
                <Button
                  variant='contained'
                  disabled={routeMutation.isPending || !path.trim()}
                  onClick={handleRoute}
                >
                  {i18n.t('erp.mdm_gateway_page.send')}
                </Button>
              </Box>
            </Box>
            {singleResult && (
              <>
                <Divider sx={{ mt: 2, mb: 1 }} />
                <Typography
                  variant='caption'
                  color='text.secondary'
                >
                  {i18n.t('erp.mdm_gateway_page.result')} · HTTP {singleResult.status} ·{' '}
                  {singleResult.latency_ms} ms
                </Typography>
                <Box
                  component='pre'
                  sx={{
                    mt: 1,
                    p: 2,
                    bgcolor: 'action.hover',
                    borderRadius: 'var(--radius-sm, 4px)',
                    overflow: 'auto',
                  }}
                >
                  {JSON.stringify(singleResult.body, null, 2)}
                </Box>
              </>
            )}
          </CardContent>
        </Card>

        <Card>
          <CardContent>
            <Typography
              variant='subtitle1'
              sx={{ display: 'flex', alignItems: 'center', gap: 1 }}
            >
              <Layers size={18} />
              {i18n.t('erp.mdm_gateway_page.batch_title')}
            </Typography>
            <Box sx={{ display: 'grid', gap: 2, mt: 2 }}>
              <TextField
                label={i18n.t('erp.mdm_gateway_page.field_batch_paths')}
                helperText={i18n.t('erp.mdm_gateway_page.field_batch_hint')}
                multiline
                minRows={3}
                value={batchPaths}
                onChange={(e) => setBatchPaths(e.target.value)}
              />
              <Box>
                <Button
                  variant='contained'
                  disabled={batchMutation.isPending || !batchPaths.trim()}
                  onClick={handleBatch}
                >
                  {i18n.t('erp.mdm_gateway_page.send_batch')}
                </Button>
              </Box>
            </Box>
            {batchResult && batchResult.length > 0 && (
              <>
                <Divider sx={{ mt: 2, mb: 1 }} />
                <TableContainer component={Paper}>
                  <Table size='small'>
                    <TableHead>
                      <TableRow>
                        <TableCell>#</TableCell>
                        <TableCell>{i18n.t('erp.mdm_gateway_page.col_status')}</TableCell>
                        <TableCell>{i18n.t('erp.mdm_gateway_page.col_latency')}</TableCell>
                        <TableCell>{i18n.t('erp.mdm_gateway_page.col_body')}</TableCell>
                      </TableRow>
                    </TableHead>
                    <TableBody>
                      {batchResult.map((res, index) => (
                        <TableRow key={index}>
                          <TableCell>{index}</TableCell>
                          <TableCell>{res.status}</TableCell>
                          <TableCell>{res.latency_ms}</TableCell>
                          <TableCell>
                            <Box
                              component='code'
                              sx={{ fontSize: designTokens.typography.fontSize.xs }}
                            >
                              {JSON.stringify(res.body)}
                            </Box>
                          </TableCell>
                        </TableRow>
                      ))}
                    </TableBody>
                  </Table>
                </TableContainer>
              </>
            )}
          </CardContent>
        </Card>
      </Box>
    </PageContainer>
  );
};

export default MdmGatewayPage;
