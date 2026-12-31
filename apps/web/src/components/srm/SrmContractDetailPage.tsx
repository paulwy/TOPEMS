import { designTokens } from '@topems/tokens';
import React, { useEffect, useMemo, useState } from 'react';
import {
  Box,
  Typography,
  Chip,
  Avatar,
  InputLabel,
  useTheme,
  Button,
  Dialog,
  DialogActions,
  DialogContent,
  DialogTitle,
  IconButton,
  Table,
  TableBody,
  TableCell,
  TableContainer,
  TableHead,
  TableRow,
  TextField,
} from '@mui/material';
import { FileText, Building2, Calendar, DollarSign, List, Plus, Trash2 } from 'lucide-react';
import { useParams } from 'react-router-dom';
import {
  srmApi,
  type SupplierContract,
  type ContractTerm,
  type CreateContractTermInput,
} from '@/api/srm';
import { SRM_PATHS } from '@/module-configs/srm/config';
import { apiLogger } from '@/utils/logger';
import { PageContainer } from '@/components/common';
import { DetailPageTemplate, type SectionConfig } from '@/components/templates';
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { useNotificationStore } from '@/store';
import { extractErrorMessage } from '@/utils/errors';

import { QUERY_KEYS } from '@/lib/reactQuery';
import i18n from '@/i18n';
import { localizedName } from '@/utils/i18n';

const statusLabels: Record<string, string> = {
  pending: i18n.t('pages.srm_contract_detail_page.k4'),
  signed: i18n.t('pages.srm_contract_detail_page.k5'),
  expired: i18n.t('pages.srm_contract_detail_page.k6'),
  terminated: i18n.t('pages.srm_contract_detail_page.k7'),
  active: i18n.t('pages.srm_contract_detail_page.k8'),
};

const SrmContractDetailPage: React.FC = () => {
  const theme = useTheme();
  const { id } = useParams<{ id: string }>();

  const contractQuery = useQuery<SupplierContract | null>({
    queryKey: QUERY_KEYS.SRM.CONTRACT(id || ''),
    queryFn: async () => {
      if (!id) throw new Error(i18n.t('pages.srm_contract_detail_page.id_0'));
      const res = await srmApi.getContract(id);
      if (res.success && res.data) return res.data;
      throw new Error(res.message || i18n.t('pages.srm_contract_detail_page.k1'));
    },
    enabled: !!id,
    staleTime: 5 * 60 * 1000,
  });

  const contract = contractQuery.data ?? null;
  const queryClient = useQueryClient();
  const addNotification = useNotificationStore((state) => state.addNotification);
  const [termDialogOpen, setTermDialogOpen] = useState(false);
  const [termDrafts, setTermDrafts] = useState<CreateContractTermInput[]>([
    { term_type: '', title: '', content: '', sort_order: 1 },
  ]);

  const termsQuery = useQuery<ContractTerm[]>({
    queryKey: ['srm', 'contract-terms', id],
    queryFn: async () => {
      if (!id) return [];
      const res = await srmApi.getContractTerms(id);
      return res.success ? (res.data ?? []) : [];
    },
    enabled: !!id,
    staleTime: 60 * 1000,
  });

  const terms = termsQuery.data ?? [];

  const addTermsMutation = useMutation({
    mutationFn: async (rows: CreateContractTermInput[]) => {
      if (!id) throw new Error(i18n.t('pages.srm_contract_detail_page.id_0'));
      const res = await srmApi.createContractTerms(id, rows);
      if (!res.success) throw new Error(res.message || '');
      return res;
    },
    onSuccess: () => {
      addNotification({
        type: 'success',
        message: i18n.t('pages.srm_contract_detail_page.terms_added'),
      });
      setTermDialogOpen(false);
      setTermDrafts([{ term_type: '', title: '', content: '', sort_order: 1 }]);
      void queryClient.invalidateQueries({ queryKey: ['srm', 'contract-terms', id] });
    },
    onError: (err: Error) => addNotification({ type: 'error', message: extractErrorMessage(err) }),
  });
  const loading = contractQuery.isLoading;
  const error = contractQuery.isError
    ? contractQuery.error instanceof Error
      ? contractQuery.error.message
      : i18n.t('pages.srm_contract_detail_page.k2')
    : undefined;

  useEffect(() => {
    if (contractQuery.isError) {
      apiLogger.error(i18n.t('pages.srm_contract_detail_page.k3'), contractQuery.error);
    }
  }, [contractQuery.isError, contractQuery.error]);

  const infoCard = useMemo(
    () => ({
      avatar: (
        <FileText
          size={36}
          color={theme.palette.background.paper}
        />
      ),
      title: contract?.title || undefined,
      subtitle: contract?.contractNo || undefined,
      tags: [statusLabels[contract?.status || ''] || contract?.status || undefined].filter(
        (t): t is string => t !== undefined
      ),
    }),
    [contract]
  );

  const timeSection = useMemo<SectionConfig>(() => {
    if (!contract) return { id: 'time', content: null };
    return {
      id: 'time',
      title: i18n.t('pages.srm_contract_detail_page.k9'),
      content: (
        <Box
          sx={{
            display: 'grid',
            gridTemplateColumns: { xs: '1fr', sm: 'repeat(3, 1fr)' },
            gap: 3,
          }}
        >
          {contract.sign_date && (
            <Box sx={{ display: 'flex', alignItems: 'center', gap: 2 }}>
              <Avatar sx={{ bgcolor: 'primary.50', width: 32, height: 32 }}>
                <Calendar sx={{ width: 16, height: 16, color: 'primary.main' }} />
              </Avatar>
              <Box>
                <InputLabel
                  sx={{ fontSize: designTokens.typography.fontSize.xs, color: 'text.secondary' }}
                >
                  {i18n.t('pages.srm_contract_detail_page.k10')}
                </InputLabel>
                <Typography sx={{ mt: 0.5 }}>
                  {new Date(contract.sign_date).toLocaleDateString('zh-CN')}
                </Typography>
              </Box>
            </Box>
          )}
          {contract.start_date && (
            <Box sx={{ display: 'flex', alignItems: 'center', gap: 2 }}>
              <Avatar sx={{ bgcolor: 'primary.50', width: 32, height: 32 }}>
                <Calendar sx={{ width: 16, height: 16, color: 'primary.main' }} />
              </Avatar>
              <Box>
                <InputLabel
                  sx={{ fontSize: designTokens.typography.fontSize.xs, color: 'text.secondary' }}
                >
                  {i18n.t('pages.srm_contract_detail_page.k11')}
                </InputLabel>
                <Typography sx={{ mt: 0.5 }}>
                  {new Date(contract.start_date).toLocaleDateString('zh-CN')}
                </Typography>
              </Box>
            </Box>
          )}
          {contract.end_date && (
            <Box sx={{ display: 'flex', alignItems: 'center', gap: 2 }}>
              <Avatar sx={{ bgcolor: 'primary.50', width: 32, height: 32 }}>
                <Calendar sx={{ width: 16, height: 16, color: 'primary.main' }} />
              </Avatar>
              <Box>
                <InputLabel
                  sx={{ fontSize: designTokens.typography.fontSize.xs, color: 'text.secondary' }}
                >
                  {i18n.t('pages.srm_contract_detail_page.k12')}
                </InputLabel>
                <Typography sx={{ mt: 0.5 }}>
                  {new Date(contract.end_date).toLocaleDateString('zh-CN')}
                </Typography>
              </Box>
            </Box>
          )}
        </Box>
      ),
    };
  }, [contract]);

  const contractInfoSection = useMemo<SectionConfig>(() => {
    if (!contract) return { id: 'contract', content: null };
    return {
      id: 'contract',
      title: i18n.t('pages.srm_contract_detail_page.k13'),
      content: (
        <Box
          sx={{
            display: 'grid',
            gridTemplateColumns: { xs: '1fr', md: 'repeat(2, 1fr)' },
            gap: 3,
          }}
        >
          <Box>
            <InputLabel
              sx={{ fontSize: designTokens.typography.fontSize.xs, color: 'text.secondary' }}
            >
              {i18n.t('pages.srm_contract_detail_page.k14')}
            </InputLabel>
            <Typography sx={{ mt: 0.5 }}>{contract.contract_type}</Typography>
          </Box>
          <Box>
            <InputLabel
              sx={{ fontSize: designTokens.typography.fontSize.xs, color: 'text.secondary' }}
            >
              {i18n.t('pages.srm_contract_detail_page.k15')}
            </InputLabel>
            <Box sx={{ mt: 0.5 }}>
              <Chip
                icon={<Building2 sx={{ width: 14, height: 14 }} />}
                label={
                  localizedName(contract.supplier_name, contract.supplier_name_en) ||
                  i18n.t('pages.srm_contract_detail_page.k16')
                }
                size='small'
              />
            </Box>
          </Box>
          <Box>
            <InputLabel
              sx={{ fontSize: designTokens.typography.fontSize.xs, color: 'text.secondary' }}
            >
              {i18n.t('pages.srm_contract_detail_page.k17')}
            </InputLabel>
            <Box sx={{ mt: 0.5 }}>
              <Chip
                icon={<DollarSign sx={{ width: 14, height: 14 }} />}
                label={`${contract.total_amount?.toLocaleString()} ${contract.currency}`}
                size='small'
              />
            </Box>
          </Box>
          <Box>
            <InputLabel
              sx={{ fontSize: designTokens.typography.fontSize.xs, color: 'text.secondary' }}
            >
              {i18n.t('pages.srm_contract_detail_page.id_18')}
            </InputLabel>
            <Typography sx={{ mt: 0.5 }}>{contract.supplier_id}</Typography>
          </Box>
          {contract.remarks && (
            <Box sx={{ gridColumn: 'span 2' }}>
              <InputLabel
                sx={{ fontSize: designTokens.typography.fontSize.xs, color: 'text.secondary' }}
              >
                {i18n.t('pages.srm_contract_detail_page.k19')}
              </InputLabel>
              <Typography sx={{ mt: 0.5 }}>{contract.remarks}</Typography>
            </Box>
          )}
          <Box>
            <InputLabel
              sx={{ fontSize: designTokens.typography.fontSize.xs, color: 'text.secondary' }}
            >
              {i18n.t('pages.srm_contract_detail_page.k20')}
            </InputLabel>
            <Typography sx={{ mt: 0.5 }}>
              {new Date(contract.created_at).toLocaleString('zh-CN')}
            </Typography>
          </Box>
          <Box>
            <InputLabel
              sx={{ fontSize: designTokens.typography.fontSize.xs, color: 'text.secondary' }}
            >
              {i18n.t('pages.srm_contract_detail_page.k21')}
            </InputLabel>
            <Typography sx={{ mt: 0.5 }}>
              {new Date(contract.updated_at).toLocaleString('zh-CN')}
            </Typography>
          </Box>
        </Box>
      ),
    };
  }, [contract]);

  const termSection = useMemo<SectionConfig>(() => {
    return {
      id: 'terms',
      title: i18n.t('pages.srm_contract_detail_page.terms_title'),
      content: (
        <Box>
          <Box sx={{ display: 'flex', alignItems: 'center', gap: 2, mb: 2 }}>
            <Typography
              variant='body2'
              color='text.secondary'
            >
              {i18n.t('pages.srm_contract_detail_page.terms_hint')}
            </Typography>
            <Box sx={{ flex: 1 }} />
            <Button
              size='small'
              variant='outlined'
              startIcon={<List size={16} />}
              onClick={() => {
                setTermDrafts([
                  { term_type: '', title: '', content: '', sort_order: terms.length + 1 },
                ]);
                setTermDialogOpen(true);
              }}
            >
              {i18n.t('pages.srm_contract_detail_page.terms_add')}
            </Button>
          </Box>
          {terms.length === 0 ? (
            <Typography
              variant='body2'
              color='text.secondary'
            >
              {i18n.t('pages.srm_contract_detail_page.terms_empty')}
            </Typography>
          ) : (
            <TableContainer>
              <Table size='small'>
                <TableHead>
                  <TableRow>
                    <TableCell>{i18n.t('pages.srm_contract_detail_page.terms_col_type')}</TableCell>
                    <TableCell>
                      {i18n.t('pages.srm_contract_detail_page.terms_col_title')}
                    </TableCell>
                    <TableCell>
                      {i18n.t('pages.srm_contract_detail_page.terms_col_content')}
                    </TableCell>
                    <TableCell align='right'>
                      {i18n.t('pages.srm_contract_detail_page.terms_col_order')}
                    </TableCell>
                  </TableRow>
                </TableHead>
                <TableBody>
                  {terms.map((term) => (
                    <TableRow key={term.id}>
                      <TableCell>{term.term_type}</TableCell>
                      <TableCell>{term.title}</TableCell>
                      <TableCell>{term.content || '-'}</TableCell>
                      <TableCell align='right'>{term.sort_order}</TableCell>
                    </TableRow>
                  ))}
                </TableBody>
              </Table>
            </TableContainer>
          )}
        </Box>
      ),
    };
  }, [terms]);

  if (loading) {
    return (
      <PageContainer title={i18n.t('pages.srm_contract_detail_page.k22')}>
        <Box sx={{ display: 'flex', justifyContent: 'center', py: 8 }}>
          <Typography>{i18n.t('pages.srm_contract_detail_page.k0')}</Typography>
        </Box>
      </PageContainer>
    );
  }

  if (error || !contract) {
    return (
      <PageContainer title={i18n.t('pages.srm_contract_detail_page.k23')}>
        <Box sx={{ display: 'flex', justifyContent: 'center', py: 8 }}>
          <Typography color='error'>
            {error || i18n.t('pages.srm_contract_detail_page.k24')}
          </Typography>
        </Box>
      </PageContainer>
    );
  }

  return (
    <>
      <DetailPageTemplate
        title={i18n.t('pages.srm_contract_detail_page.k25')}
        detailItemName={
          contract?.title ||
          contract?.contractNo ||
          contract?.id ||
          i18n.t('pages.srm_contract_detail_page.k26')
        }
        backHref={SRM_PATHS.contract}
        loading={loading}
        error={error || undefined}
        infoCard={infoCard}
        sections={[timeSection, contractInfoSection, termSection]}
      />
      <Dialog
        open={termDialogOpen}
        onClose={() => setTermDialogOpen(false)}
        maxWidth='md'
        fullWidth
      >
        <DialogTitle>{i18n.t('pages.srm_contract_detail_page.terms_add_title')}</DialogTitle>
        <DialogContent dividers>
          <Box sx={{ display: 'grid', gap: 2 }}>
            {termDrafts.map((row, index) => (
              <Box
                key={index}
                sx={{
                  display: 'grid',
                  gridTemplateColumns: { xs: '1fr', md: '1fr 1.4fr 1.6fr 90px 40px' },
                  gap: 1.5,
                  alignItems: 'center',
                }}
              >
                <TextField
                  size='small'
                  label={i18n.t('pages.srm_contract_detail_page.terms_col_type')}
                  value={row.term_type}
                  onChange={(e) =>
                    setTermDrafts((rows) =>
                      rows.map((r, i) => (i === index ? { ...r, term_type: e.target.value } : r))
                    )
                  }
                />
                <TextField
                  size='small'
                  label={i18n.t('pages.srm_contract_detail_page.terms_col_title')}
                  value={row.title}
                  onChange={(e) =>
                    setTermDrafts((rows) =>
                      rows.map((r, i) => (i === index ? { ...r, title: e.target.value } : r))
                    )
                  }
                />
                <TextField
                  size='small'
                  label={i18n.t('pages.srm_contract_detail_page.terms_col_content')}
                  value={row.content ?? ''}
                  onChange={(e) =>
                    setTermDrafts((rows) =>
                      rows.map((r, i) => (i === index ? { ...r, content: e.target.value } : r))
                    )
                  }
                />
                <TextField
                  size='small'
                  type='number'
                  label={i18n.t('pages.srm_contract_detail_page.terms_col_order')}
                  value={row.sort_order}
                  onChange={(e) =>
                    setTermDrafts((rows) =>
                      rows.map((r, i) =>
                        i === index ? { ...r, sort_order: Number(e.target.value) || 0 } : r
                      )
                    )
                  }
                />
                <IconButton
                  aria-label={i18n.t('pages.srm_contract_detail_page.terms_remove_row')}
                  disabled={termDrafts.length === 1}
                  onClick={() => setTermDrafts((rows) => rows.filter((_, i) => i !== index))}
                >
                  <Trash2 size={16} />
                </IconButton>
              </Box>
            ))}
            <Box>
              <Button
                size='small'
                startIcon={<Plus size={14} />}
                onClick={() =>
                  setTermDrafts((rows) => [
                    ...rows,
                    { term_type: '', title: '', content: '', sort_order: rows.length + 1 },
                  ])
                }
              >
                {i18n.t('pages.srm_contract_detail_page.terms_add_row')}
              </Button>
            </Box>
          </Box>
        </DialogContent>
        <DialogActions>
          <Button onClick={() => setTermDialogOpen(false)}>
            {i18n.t('pages.srm_contract_detail_page.terms_cancel')}
          </Button>
          <Button
            variant='contained'
            disabled={
              addTermsMutation.isPending ||
              termDrafts.some((r) => !r.term_type.trim() || !r.title.trim())
            }
            onClick={() => addTermsMutation.mutate(termDrafts)}
          >
            {i18n.t('pages.srm_contract_detail_page.terms_submit')}
          </Button>
        </DialogActions>
      </Dialog>
    </>
  );
};

export default SrmContractDetailPage;
