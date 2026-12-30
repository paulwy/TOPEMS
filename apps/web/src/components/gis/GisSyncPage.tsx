/**
 * GIS · 离线数据同步页（/gis/sync）
 *
 * 承接两条离线回放端点（后端 `svc/gis/src/modules/sync.rs`）：
 * 1. 位置批量上报 `POST /sync/positions/batch`：一批同一设备的多点轨迹，逐点写
 *    `gis.device_location_records.position`（jsonb，原样落库），返回写入条数；
 * 2. 取证批量上传 `POST /sync/evidence/batch`：逐条插入 `gis.evidence_records`，
 *    按 local_id 回传成功/失败，失败项不影响其余项。
 * 页面用 JSON 文本录入（这是离线客户端导出的原始形态），前端只校验结构与必填字段，
 * 不替用户臆造字段映射；`recorded_by` 为取证记录的上传人 UUID，由数据本身携带。
 */
import { designTokens } from '@topems/tokens';
import React from 'react';
import {
  Alert,
  Box,
  Button,
  CircularProgress,
  Paper,
  Stack,
  Table,
  TableBody,
  TableCell,
  TableContainer,
  TableHead,
  TableRow,
  TextField,
  Typography,
} from '@mui/material';
import { CloudUpload, MapPin, ShieldCheck } from 'lucide-react';
import { useMutation } from '@tanstack/react-query';
import { PageContainer } from '@/components/common';
import {
  syncApi,
  type GisPositionItem,
  type GisEvidenceUploadItem,
  type GisSyncResponse,
} from '@/api/gis/sync';
import { useNotificationStore } from '@/store';
import { extractErrorMessage } from '@/utils/errors';
import i18n from '@/i18n';

const POSITION_TEMPLATE = `[
  {
    "position": { "longitude": 116.391, "latitude": 39.907 },
    "altitude": 45.2,
    "speed": 1.5,
    "heading": 90,
    "accuracy": 5,
    "battery_level": 80,
    "timestamp": "2026-12-09T10:00:00Z"
  }
]`;

// 示例载荷里的 title/tags 是给用户看的样板文案，随语言切换，必须走 i18n；
// 其余字段（local_id / 坐标 / 时间戳 / hash）是协议字段，保持恒定。
const buildEvidenceTemplate = (): string => `[
  {
    "local_id": "dev-0001",
    "title": ${JSON.stringify(i18n.t('gis.sync_page.evidence_sample_title'))},
    "evidence_type": "photo",
    "position": { "longitude": 116.391, "latitude": 39.907 },
    "file_url": "https://example.com/evidence/1.jpg",
    "file_size": 204800,
    "file_hash": "sha256:...",
    "recorded_by": "00000000-0000-0000-0000-000000000000",
    "recorded_at": "2026-12-09T10:00:00Z",
    "tags": [
      ${JSON.stringify(i18n.t('gis.sync_page.evidence_sample_tag_type'))},
      ${JSON.stringify(i18n.t('gis.sync_page.evidence_sample_tag_location'))}
    ]
  }
]`;

const parseArray = (
  text: string
): { ok: true; value: unknown[] } | { ok: false; reason: string } => {
  let parsed: unknown;
  try {
    parsed = JSON.parse(text);
  } catch {
    return { ok: false, reason: 'invalid_json' };
  }
  if (!Array.isArray(parsed)) return { ok: false, reason: 'not_array' };
  return { ok: true, value: parsed };
};

const UUID_PATTERN =
  /^[0-9a-fA-F]{8}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{12}$/;

const GisSyncPage: React.FC = () => {
  const addNotification = useNotificationStore((state) => state.addNotification);

  const [deviceId, setDeviceId] = React.useState('');
  const [positionsText, setPositionsText] = React.useState('');
  const [positionError, setPositionError] = React.useState<string | null>(null);
  const [syncedCount, setSyncedCount] = React.useState<number | null>(null);

  const [evidenceText, setEvidenceText] = React.useState('');
  const [evidenceError, setEvidenceError] = React.useState<string | null>(null);
  const [evidenceResult, setEvidenceResult] = React.useState<GisSyncResponse | null>(null);

  const positionMutation = useMutation({
    mutationFn: async () => {
      if (!UUID_PATTERN.test(deviceId.trim())) {
        throw new Error(i18n.t('gis.sync_page.positions_device_invalid'));
      }
      const parsed = parseArray(positionsText);
      if (!parsed.ok || parsed.value.length === 0) {
        throw new Error(i18n.t(`gis.sync_page.positions_${parsed.ok ? 'empty' : parsed.reason}`));
      }
      const items = parsed.value as Array<Record<string, unknown>>;
      for (const item of items) {
        if (typeof item !== 'object' || item === null || item.position == null) {
          throw new Error(i18n.t('gis.sync_page.positions_bad_item'));
        }
        if (typeof item.timestamp !== 'string') {
          throw new Error(i18n.t('gis.sync_page.positions_bad_item'));
        }
      }
      const res = await syncApi.uploadPositions({
        device_id: deviceId.trim(),
        positions: items as unknown as GisPositionItem[],
      });
      if (!res.success) throw new Error(res.message || i18n.t('gis.sync_page.upload_failed'));
      return res.data ?? 0;
    },
    onSuccess: (count) => {
      setPositionError(null);
      setSyncedCount(count);
      addNotification({
        type: 'success',
        message: i18n.t('gis.sync_page.positions_ok', { count }),
      });
    },
    onError: (err: unknown) => setPositionError(extractErrorMessage(err)),
  });

  const evidenceMutation = useMutation({
    mutationFn: async () => {
      const parsed = parseArray(evidenceText);
      if (!parsed.ok || parsed.value.length === 0) {
        throw new Error(i18n.t(`gis.sync_page.evidence_${parsed.ok ? 'empty' : parsed.reason}`));
      }
      const items = parsed.value as Array<Record<string, unknown>>;
      for (const item of items) {
        if (
          typeof item !== 'object' ||
          item === null ||
          typeof item.local_id !== 'string' ||
          typeof item.title !== 'string' ||
          typeof item.evidence_type !== 'string' ||
          typeof item.recorded_by !== 'string' ||
          typeof item.recorded_at !== 'string' ||
          !('position' in item)
        ) {
          throw new Error(i18n.t('gis.sync_page.evidence_bad_item'));
        }
        if (!UUID_PATTERN.test(item.recorded_by.trim())) {
          throw new Error(i18n.t('gis.sync_page.evidence_recorded_by_invalid'));
        }
      }
      const res = await syncApi.uploadEvidence({
        evidence_list: items as unknown as GisEvidenceUploadItem[],
      });
      if (!res.success) throw new Error(res.message || i18n.t('gis.sync_page.upload_failed'));
      return res.data ?? null;
    },
    onSuccess: (result) => {
      setEvidenceError(null);
      setEvidenceResult(result);
      const failed = (result?.synced_evidence ?? []).filter((r) => !r.success).length;
      addNotification({
        type: failed > 0 ? 'error' : 'success',
        message: i18n.t('gis.sync_page.evidence_ok', {
          ok: (result?.synced_evidence ?? []).length - failed,
          failed,
        }),
      });
    },
    onError: (err: unknown) => setEvidenceError(extractErrorMessage(err)),
  });

  const runPositionsUpload = () => {
    setPositionError(null);
    setSyncedCount(null);
    positionMutation.mutate();
  };

  const runEvidenceUpload = () => {
    setEvidenceError(null);
    setEvidenceResult(null);
    evidenceMutation.mutate();
  };

  return (
    <PageContainer
      title={i18n.t('gis.sync_page.title')}
      subtitle={i18n.t('gis.sync_page.subtitle')}
      maxWidth='lg'
    >
      <Paper
        variant='outlined'
        sx={{ p: 2.5, mb: 3 }}
      >
        <Stack
          direction='row'
          spacing={1}
          sx={{ mb: 1, alignItems: 'center' }}
        >
          <MapPin size={18} />
          <Typography variant='subtitle1'>{i18n.t('gis.sync_page.positions_title')}</Typography>
        </Stack>
        <Typography
          variant='body2'
          color='text.secondary'
          sx={{ mb: 2 }}
        >
          {i18n.t('gis.sync_page.positions_hint')}
        </Typography>
        <Stack spacing={2}>
          <TextField
            label={i18n.t('gis.sync_page.device_id')}
            size='small'
            fullWidth
            value={deviceId}
            onChange={(e) => setDeviceId(e.target.value)}
            helperText={i18n.t('gis.sync_page.device_id_hint')}
          />
          <TextField
            label={i18n.t('gis.sync_page.positions_json')}
            multiline
            minRows={8}
            fullWidth
            value={positionsText}
            placeholder={POSITION_TEMPLATE}
            onChange={(e) => setPositionsText(e.target.value)}
            sx={{
              '& textarea': {
                fontFamily: 'monospace',
                fontSize: designTokens.typography.fontSize.scale['0.8125rem'],
              },
            }}
          />
          {positionError && <Alert severity='error'>{positionError}</Alert>}
          {syncedCount != null && !positionError && (
            <Alert severity='success'>
              {i18n.t('gis.sync_page.positions_ok', { count: syncedCount })}
            </Alert>
          )}
          <Box sx={{ display: 'flex', gap: 1 }}>
            <Button
              variant='contained'
              startIcon={
                positionMutation.isPending ? (
                  <CircularProgress size={14} />
                ) : (
                  <CloudUpload size={16} />
                )
              }
              disabled={positionMutation.isPending}
              onClick={runPositionsUpload}
            >
              {i18n.t('gis.sync_page.upload_positions')}
            </Button>
            <Button
              size='small'
              onClick={() => setPositionsText(POSITION_TEMPLATE)}
            >
              {i18n.t('gis.sync_page.fill_template')}
            </Button>
          </Box>
        </Stack>
      </Paper>

      <Paper
        variant='outlined'
        sx={{ p: 2.5 }}
      >
        <Stack
          direction='row'
          spacing={1}
          sx={{ mb: 1, alignItems: 'center' }}
        >
          <ShieldCheck size={18} />
          <Typography variant='subtitle1'>{i18n.t('gis.sync_page.evidence_title')}</Typography>
        </Stack>
        <Typography
          variant='body2'
          color='text.secondary'
          sx={{ mb: 2 }}
        >
          {i18n.t('gis.sync_page.evidence_hint')}
        </Typography>
        <Stack spacing={2}>
          <TextField
            label={i18n.t('gis.sync_page.evidence_json')}
            multiline
            minRows={8}
            fullWidth
            value={evidenceText}
            placeholder={buildEvidenceTemplate()}
            onChange={(e) => setEvidenceText(e.target.value)}
            sx={{
              '& textarea': {
                fontFamily: 'monospace',
                fontSize: designTokens.typography.fontSize.scale['0.8125rem'],
              },
            }}
          />
          {evidenceError && <Alert severity='error'>{evidenceError}</Alert>}
          <Box sx={{ display: 'flex', gap: 1 }}>
            <Button
              variant='contained'
              startIcon={
                evidenceMutation.isPending ? (
                  <CircularProgress size={14} />
                ) : (
                  <CloudUpload size={16} />
                )
              }
              disabled={evidenceMutation.isPending}
              onClick={runEvidenceUpload}
            >
              {i18n.t('gis.sync_page.upload_evidence')}
            </Button>
            <Button
              size='small'
              onClick={() => setEvidenceText(buildEvidenceTemplate())}
            >
              {i18n.t('gis.sync_page.fill_template')}
            </Button>
          </Box>

          {evidenceResult && (
            <>
              {(evidenceResult.errors ?? []).length > 0 && (
                <Alert severity='warning'>{evidenceResult.errors.join('；')}</Alert>
              )}
              <TableContainer>
                <Table size='small'>
                  <TableHead>
                    <TableRow>
                      <TableCell>{i18n.t('gis.sync_page.col_local_id')}</TableCell>
                      <TableCell>{i18n.t('gis.sync_page.col_server_id')}</TableCell>
                      <TableCell>{i18n.t('gis.sync_page.col_result')}</TableCell>
                      <TableCell>{i18n.t('gis.sync_page.col_error')}</TableCell>
                    </TableRow>
                  </TableHead>
                  <TableBody>
                    {evidenceResult.synced_evidence.map((row, index) => (
                      <TableRow key={`${row.local_id}-${index}`}>
                        <TableCell>
                          <Typography
                            variant='body2'
                            sx={{ fontFamily: 'monospace' }}
                          >
                            {row.local_id}
                          </Typography>
                        </TableCell>
                        <TableCell>
                          <Typography
                            variant='body2'
                            sx={{ fontFamily: 'monospace' }}
                          >
                            {row.server_id}
                          </Typography>
                        </TableCell>
                        <TableCell>
                          <Typography
                            variant='body2'
                            color={row.success ? 'success.main' : 'error.main'}
                          >
                            {i18n.t(
                              row.success
                                ? 'gis.sync_page.result_success'
                                : 'gis.sync_page.result_failed'
                            )}
                          </Typography>
                        </TableCell>
                        <TableCell>
                          <Typography
                            variant='caption'
                            color='text.secondary'
                          >
                            {row.error || '-'}
                          </Typography>
                        </TableCell>
                      </TableRow>
                    ))}
                  </TableBody>
                </Table>
              </TableContainer>
            </>
          )}
        </Stack>
      </Paper>
    </PageContainer>
  );
};

export default GisSyncPage;
