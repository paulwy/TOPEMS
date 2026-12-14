import React, { useMemo, useState } from 'react';
import {
  Box,
  Button,
  Dialog,
  DialogActions,
  DialogContent,
  DialogTitle,
  MenuItem,
  Select,
  TextField,
  Typography,
} from '@mui/material';
import { useMutation, useQuery } from '@tanstack/react-query';
import i18n from '@/i18n';
import { positionApi } from '@/api/iam/positions';
import { useNotificationStore } from '@/store';
import { extractErrorMessage } from '@/utils/errors';

export interface BatchPositionDialogProps {
  open: boolean;
  onClose: () => void;
  onSaved?: () => void;
}

const UUID_RE = /^[0-9a-fA-F-]{36}$/;

/**
 * 批量分配岗位（`POST /iam/users/batch-positions`，body `{user_ids:[],position_id}`）。
 * 页面没有多选能力，所以这里用「粘贴用户 ID（逗号/换行分隔）」的方式收集目标用户，提交前本地校验 UUID 形状。
 */
const BatchPositionDialog: React.FC<BatchPositionDialogProps> = ({ open, onClose, onSaved }) => {
  const addNotification = useNotificationStore((state) => state.addNotification);
  const [raw, setRaw] = useState('');
  const [pick, setPick] = useState('');

  const positionsQuery = useQuery({
    queryKey: ['iam', 'positions'],
    queryFn: () => positionApi.list(),
    enabled: open,
  });

  const positions = useMemo(() => positionsQuery.data ?? [], [positionsQuery.data]);

  const parseIds = (text: string): string[] =>
    text
      .split(/[,，\s]+/)
      .map((s) => s.trim())
      .filter(Boolean);

  const ids = parseIds(raw);
  const invalid = ids.filter((id) => !UUID_RE.test(id));
  const canSubmit = Boolean(pick) && ids.length > 0 && invalid.length === 0;

  const batchMutation = useMutation({
    mutationFn: () => positionApi.batchAssign(ids, pick),
    onSuccess: () => {
      addNotification({ message: i18n.t('iam.batch_position_dialog.assigned'), type: 'success' });
      setRaw('');
      setPick('');
      onSaved?.();
      onClose();
    },
    onError: (error) => addNotification({ message: extractErrorMessage(error), type: 'error' }),
  });

  return (
    <Dialog
      open={open}
      onClose={onClose}
      maxWidth='sm'
      fullWidth
    >
      <DialogTitle>{i18n.t('iam.batch_position_dialog.title')}</DialogTitle>
      <DialogContent dividers>
        <Box sx={{ display: 'grid', gap: 2, pt: 1 }}>
          <TextField
            label={i18n.t('iam.batch_position_dialog.user_ids')}
            value={raw}
            onChange={(event) => setRaw(event.target.value)}
            multiline
            minRows={4}
            helperText={i18n.t('iam.batch_position_dialog.user_ids_hint')}
          />
          {ids.length > 0 ? (
            <Typography
              variant='caption'
              color={invalid.length ? 'error' : 'text.secondary'}
            >
              {invalid.length
                ? i18n.t('iam.batch_position_dialog.invalid_ids')
                : `${i18n.t('iam.batch_position_dialog.parsed').replace('{count}', String(ids.length))}`}
            </Typography>
          ) : null}
          <Select
            size='small'
            displayEmpty
            value={pick}
            onChange={(event) => setPick(event.target.value)}
          >
            <MenuItem value=''>{i18n.t('iam.batch_position_dialog.placeholder')}</MenuItem>
            {positions.map((item) => (
              <MenuItem
                key={item.id}
                value={item.id}
              >
                {item.name} ({item.code})
              </MenuItem>
            ))}
          </Select>
        </Box>
      </DialogContent>
      <DialogActions>
        <Button onClick={onClose}>{i18n.t('iam.batch_position_dialog.cancel')}</Button>
        <Button
          variant='contained'
          disabled={!canSubmit || batchMutation.isPending}
          onClick={() => batchMutation.mutate()}
        >
          {i18n.t('iam.batch_position_dialog.submit')}
        </Button>
      </DialogActions>
    </Dialog>
  );
};

export default BatchPositionDialog;
