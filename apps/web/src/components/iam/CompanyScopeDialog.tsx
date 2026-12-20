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
  Divider,
  IconButton,
  MenuItem,
  Select,
  Table,
  TableBody,
  TableCell,
  TableContainer,
  TableHead,
  TableRow,
  Tooltip,
  Typography,
} from '@mui/material';
import { useMutation, useQuery } from '@tanstack/react-query';
import { Plus, Trash2 } from 'lucide-react';
import i18n from '@/i18n';
import { companyScopeApi, type CompanyScopePayload } from '@/api/iam/companyScopes';
import { companyApi } from '@/api/hrm/company';
import { useNotificationStore } from '@/store';
import { extractErrorMessage } from '@/utils/errors';

export const ACCESS_LEVELS = ['read', 'write', 'consolidate'] as const;

const LEVEL_LABEL_KEYS: Record<string, string> = {
  read: 'iam.company_scope_dialog.level_read',
  write: 'iam.company_scope_dialog.level_write',
  consolidate: 'iam.company_scope_dialog.level_consolidate',
};

export interface CompanyScopeDialogProps {
  open: boolean;
  user: { id: string; username: string } | null;
  onClose: () => void;
  onSaved?: () => void;
}

interface DraftRow {
  company_id: string;
  access_level: string;
}

const CompanyScopeDialog: React.FC<CompanyScopeDialogProps> = ({
  open,
  user,
  onClose,
  onSaved,
}) => {
  const addNotification = useNotificationStore((state) => state.addNotification);
  const [rows, setRows] = useState<DraftRow[]>([]);
  const [pickCompany, setPickCompany] = useState('');
  const [pickLevel, setPickLevel] = useState<string>('read');
  const [loaded, setLoaded] = useState(false);

  const userId = user?.id ?? '';

  const scopesQuery = useQuery({
    queryKey: ['iam', 'company-scopes', userId],
    queryFn: () => companyScopeApi.get(userId),
    enabled: open && Boolean(userId),
  });

  const companiesQuery = useQuery({
    queryKey: ['hrm', 'companies-for-scope'],
    queryFn: () => companyApi.list({ page: 1, pageSize: 100 }),
    enabled: open,
  });

  const companies = useMemo(() => companiesQuery.data?.data?.items ?? [], [companiesQuery.data]);

  useEffect(() => {
    if (!open) {
      setLoaded(false);
      return;
    }
    if (scopesQuery.data && !loaded) {
      const scopes = scopesQuery.data.data?.scopes ?? [];
      setRows(scopes.map((s) => ({ company_id: s.company_id, access_level: s.access_level })));
      setLoaded(true);
    }
  }, [open, scopesQuery.data, loaded]);

  const companyById = useMemo(() => {
    const map = new Map<string, { code?: string; name: string }>();
    companies.forEach((c) => map.set(c.id, { code: c.code, name: c.name }));
    (scopesQuery.data?.data?.scopes ?? []).forEach((s) =>
      map.set(s.company_id, { code: s.company_code, name: s.company_name })
    );
    return map;
  }, [companies, scopesQuery.data]);

  const availableCompanies = useMemo(
    () => companies.filter((c) => !rows.some((r) => r.company_id === c.id)),
    [companies, rows]
  );

  const saveMutation = useMutation({
    mutationFn: (payload: CompanyScopePayload[]) => companyScopeApi.update(userId, payload),
    onSuccess: () => {
      addNotification({
        message: i18n.t('iam.company_scope_dialog.saved'),
        type: 'success',
      });
      onSaved?.();
      onClose();
    },
    onError: (error) => {
      addNotification({ message: extractErrorMessage(error), type: 'error' });
    },
  });

  const addRow = () => {
    if (!pickCompany) return;
    setRows((prev) => [...prev, { company_id: pickCompany, access_level: pickLevel }]);
    setPickCompany('');
    setPickLevel('read');
  };

  const removeRow = (companyId: string) => {
    setRows((prev) => prev.filter((row) => row.company_id !== companyId));
  };

  const setLevel = (companyId: string, level: string) => {
    setRows((prev) =>
      prev.map((row) => (row.company_id === companyId ? { ...row, access_level: level } : row))
    );
  };

  const invalidLevel = rows.some(
    (row) => !(ACCESS_LEVELS as readonly string[]).includes(row.access_level)
  );

  const handleSave = () => {
    if (invalidLevel) return;
    saveMutation.mutate(
      rows.map((row) => ({ company_id: row.company_id, access_level: row.access_level }))
    );
  };

  const loading = scopesQuery.isLoading || companiesQuery.isLoading;

  return (
    <Dialog
      open={open}
      onClose={onClose}
      maxWidth='md'
      fullWidth
    >
      <DialogTitle>
        {i18n.t('iam.company_scope_dialog.title')}
        {user ? ` · ${user.username}` : ''}
      </DialogTitle>
      <DialogContent dividers>
        <Typography
          variant='body2'
          color='text.secondary'
          sx={{ mb: 2 }}
        >
          {i18n.t('iam.company_scope_dialog.description')}
        </Typography>

        {rows.length === 0 && !loading ? (
          <Alert
            severity='warning'
            sx={{ mb: 2 }}
          >
            {i18n.t('iam.company_scope_dialog.empty_warning')}
          </Alert>
        ) : null}

        {loading ? (
          <Box sx={{ display: 'flex', justifyContent: 'center', py: 4 }}>
            <CircularProgress size={26} />
          </Box>
        ) : (
          <TableContainer
            sx={{
              border: '1px solid',
              borderColor: 'divider',
              borderRadius: 'var(--radius-sm, 4px)',
            }}
          >
            <Table size='small'>
              <TableHead>
                <TableRow>
                  <TableCell>{i18n.t('iam.company_scope_dialog.col_code')}</TableCell>
                  <TableCell>{i18n.t('iam.company_scope_dialog.col_name')}</TableCell>
                  <TableCell sx={{ width: 180 }}>
                    {i18n.t('iam.company_scope_dialog.col_level')}
                  </TableCell>
                  <TableCell
                    sx={{ width: 72 }}
                    align='right'
                  >
                    {i18n.t('iam.company_scope_dialog.col_actions')}
                  </TableCell>
                </TableRow>
              </TableHead>
              <TableBody>
                {rows.length === 0 ? (
                  <TableRow>
                    <TableCell
                      colSpan={4}
                      align='center'
                      sx={{ py: 4 }}
                    >
                      <Typography
                        variant='body2'
                        color='text.secondary'
                      >
                        {i18n.t('iam.company_scope_dialog.no_rows')}
                      </Typography>
                    </TableCell>
                  </TableRow>
                ) : (
                  rows.map((row) => {
                    const info = companyById.get(row.company_id);
                    return (
                      <TableRow
                        key={row.company_id}
                        hover
                      >
                        <TableCell>{info?.code || row.company_id}</TableCell>
                        <TableCell>{info?.name || '-'}</TableCell>
                        <TableCell>
                          <Select
                            size='small'
                            fullWidth
                            value={row.access_level}
                            onChange={(event) => setLevel(row.company_id, event.target.value)}
                          >
                            {ACCESS_LEVELS.map((level) => (
                              <MenuItem
                                key={level}
                                value={level}
                              >
                                {i18n.t(LEVEL_LABEL_KEYS[level] ?? level)}
                              </MenuItem>
                            ))}
                          </Select>
                        </TableCell>
                        <TableCell align='right'>
                          <Tooltip title={i18n.t('iam.company_scope_dialog.remove')}>
                            <IconButton
                              size='small'
                              aria-label={i18n.t('iam.company_scope_dialog.remove')}
                              onClick={() => removeRow(row.company_id)}
                            >
                              <Trash2 size={16} />
                            </IconButton>
                          </Tooltip>
                        </TableCell>
                      </TableRow>
                    );
                  })
                )}
              </TableBody>
            </Table>
          </TableContainer>
        )}

        <Divider sx={{ my: 2 }} />

        <Box sx={{ display: 'flex', gap: 2, alignItems: 'center', flexWrap: 'wrap' }}>
          <Select
            size='small'
            displayEmpty
            value={pickCompany}
            onChange={(event) => setPickCompany(event.target.value)}
            sx={{ minWidth: 260 }}
            inputProps={{ 'aria-label': i18n.t('iam.company_scope_dialog.pick_company') }}
          >
            <MenuItem value=''>{i18n.t('iam.company_scope_dialog.pick_company')}</MenuItem>
            {availableCompanies.map((company) => (
              <MenuItem
                key={company.id}
                value={company.id}
              >
                {company.code ? `${company.code} · ${company.name}` : company.name}
              </MenuItem>
            ))}
          </Select>
          <Select
            size='small'
            value={pickLevel}
            onChange={(event) => setPickLevel(event.target.value)}
            sx={{ minWidth: 150 }}
            inputProps={{ 'aria-label': i18n.t('iam.company_scope_dialog.col_level') }}
          >
            {ACCESS_LEVELS.map((level) => (
              <MenuItem
                key={level}
                value={level}
              >
                {i18n.t(LEVEL_LABEL_KEYS[level] ?? level)}
              </MenuItem>
            ))}
          </Select>
          <Button
            variant='outlined'
            startIcon={<Plus size={16} />}
            disabled={!pickCompany}
            onClick={addRow}
          >
            {i18n.t('iam.company_scope_dialog.add')}
          </Button>
        </Box>

        {companies.length === 0 ? (
          <Typography
            variant='caption'
            color='text.secondary'
            sx={{ mt: 1, display: 'block' }}
          >
            {i18n.t('iam.company_scope_dialog.no_companies')}
          </Typography>
        ) : null}
      </DialogContent>
      <DialogActions>
        <Button onClick={onClose}>{i18n.t('iam.company_scope_dialog.cancel')}</Button>
        <Button
          variant='contained'
          disabled={loading || invalidLevel || saveMutation.isPending}
          onClick={handleSave}
        >
          {i18n.t('iam.company_scope_dialog.save')}
        </Button>
      </DialogActions>
    </Dialog>
  );
};

export default CompanyScopeDialog;
