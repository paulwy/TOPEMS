import React, { useEffect, useMemo, useState } from 'react';
import {
  Alert,
  Box,
  Button,
  CircularProgress,
  Dialog,
  DialogActions,
  DialogContent,
  DialogTitle,
  MenuItem,
  Select,
  Table,
  TableBody,
  TableCell,
  TableContainer,
  TableHead,
  TableRow,
  Typography,
} from '@mui/material';
import { useMutation, useQuery } from '@tanstack/react-query';
import i18n from '@/i18n';
import { positionApi } from '@/api/iam/positions';
import { useNotificationStore } from '@/store';
import { extractErrorMessage } from '@/utils/errors';

export interface PositionDialogProps {
  open: boolean;
  user: { id: string; username: string } | null;
  onClose: () => void;
  onSaved?: () => void;
}

/**
 * 用户岗位分配（`GET /iam/users/{id}/positions` + `POST /iam/users/{id}/positions`）。
 * 后端只提供「分配」（幂等插入），没有解除分配的端点，因此这里只做追加，不假装支持删除。
 */
const PositionDialog: React.FC<PositionDialogProps> = ({ open, user, onClose, onSaved }) => {
  const addNotification = useNotificationStore((state) => state.addNotification);
  const [pick, setPick] = useState('');

  const userId = user?.id ?? '';

  const positionsQuery = useQuery({
    queryKey: ['iam', 'positions'],
    queryFn: () => positionApi.list(),
    enabled: open,
  });

  const currentQuery = useQuery({
    queryKey: ['iam', 'user-positions', userId],
    queryFn: () => positionApi.userPositions(userId),
    enabled: open && Boolean(userId),
  });

  const allPositions = useMemo(() => positionsQuery.data ?? [], [positionsQuery.data]);
  const current = useMemo(() => currentQuery.data ?? [], [currentQuery.data]);

  useEffect(() => {
    if (!open) setPick('');
  }, [open]);

  const assignMutation = useMutation({
    mutationFn: (positionId: string) => positionApi.assign(userId, positionId),
    onSuccess: () => {
      addNotification({ message: i18n.t('iam.position_dialog.assigned'), type: 'success' });
      setPick('');
      void currentQuery.refetch();
      onSaved?.();
    },
    onError: (error) => addNotification({ message: extractErrorMessage(error), type: 'error' }),
  });

  const alreadyIds = current.map((item) => item.id);
  const options = allPositions.filter((item) => !alreadyIds.includes(item.id));

  return (
    <Dialog
      open={open}
      onClose={onClose}
      maxWidth='sm'
      fullWidth
    >
      <DialogTitle>
        {i18n.t('iam.position_dialog.title')} · {user?.username ?? ''}
      </DialogTitle>
      <DialogContent dividers>
        {currentQuery.isLoading ? (
          <Box sx={{ display: 'flex', justifyContent: 'center', py: 3 }}>
            <CircularProgress size={22} />
          </Box>
        ) : current.length === 0 ? (
          <Alert
            severity='info'
            sx={{ mb: 2 }}
          >
            {i18n.t('iam.position_dialog.empty')}
          </Alert>
        ) : (
          <TableContainer sx={{ mb: 2 }}>
            <Table size='small'>
              <TableHead>
                <TableRow>
                  <TableCell>{i18n.t('iam.position_dialog.col_name')}</TableCell>
                  <TableCell>{i18n.t('iam.position_dialog.col_code')}</TableCell>
                  <TableCell>{i18n.t('iam.position_dialog.col_department')}</TableCell>
                </TableRow>
              </TableHead>
              <TableBody>
                {current.map((item) => (
                  <TableRow
                    key={item.id}
                    hover
                  >
                    <TableCell>{item.name}</TableCell>
                    <TableCell>{item.code}</TableCell>
                    <TableCell>{item.department_id ?? '-'}</TableCell>
                  </TableRow>
                ))}
              </TableBody>
            </Table>
          </TableContainer>
        )}

        <Typography
          variant='subtitle2'
          sx={{ mb: 1 }}
        >
          {i18n.t('iam.position_dialog.add_title')}
        </Typography>
        <Box sx={{ display: 'flex', gap: 2, alignItems: 'center' }}>
          <Select
            size='small'
            displayEmpty
            value={pick}
            onChange={(event) => setPick(event.target.value)}
            sx={{ minWidth: 260 }}
          >
            <MenuItem value=''>{i18n.t('iam.position_dialog.placeholder')}</MenuItem>
            {options.map((item) => (
              <MenuItem
                key={item.id}
                value={item.id}
              >
                {item.name} ({item.code})
              </MenuItem>
            ))}
          </Select>
          <Button
            variant='contained'
            disabled={!pick || assignMutation.isPending}
            onClick={() => pick && assignMutation.mutate(pick)}
          >
            {i18n.t('iam.position_dialog.assign')}
          </Button>
        </Box>
        {positionsQuery.isError ? (
          <Typography
            variant='caption'
            color='error'
            sx={{ mt: 1, display: 'block' }}
          >
            {i18n.t('iam.position_dialog.load_failed')}
          </Typography>
        ) : null}
      </DialogContent>
      <DialogActions>
        <Button onClick={onClose}>{i18n.t('iam.position_dialog.close')}</Button>
      </DialogActions>
    </Dialog>
  );
};

export default PositionDialog;
