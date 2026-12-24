import React, { useState, useMemo, useRef } from 'react';
import styles from './DocumentPage.module.css';
import {
  Box,
  Card,
  CardContent,
  Typography,
  Chip,
  Dialog,
  DialogTitle,
  DialogContent,
  DialogActions,
  Button,
  IconButton,
  Tooltip,
  List,
  ListItem,
  ListItemText,
  ListItemIcon,
  useTheme,
} from '@mui/material';
import {
  FileText,
  Upload,
  Download,
  Eye,
  History,
  Clock,
  CheckCircle,
  AlertCircle,
  Plus,
} from 'lucide-react';
import { useQuery, useMutation, useQueryClient } from '@tanstack/react-query';

import CrudPage from '@/components/templates/CrudPage';
import { createCrudPageAdapter } from '@/schema-dsl/crudPageAdapter';
import { documentSchema } from '@/schemas/pdm';
import { documentApi } from '@/api/pdm/document';
import { pickCurrentVersion, isPreviewable, openDocumentUrl } from './documentFile';
import type {
  PdmDocument as Document,
  DocumentVersion,
  CreatePdmDocumentRequest as CreateDocumentRequest,
} from '@/api/pdm/document';
import { PageContainer } from '@/components/common';
import { designTokens } from '@/theme/tokens';
import { useNotificationStore } from '@/store';
import { extractErrorMessage } from '@/utils/errors';

import { QUERY_KEYS } from '@/lib/reactQuery';
import { useTranslation } from 'react-i18next';
import i18n from '@/i18n';

const baseAdapter = createCrudPageAdapter<Document, CreateDocumentRequest>({
  list: documentApi.list,
  create: documentApi.create,
  update: documentApi.update,
  delete: documentApi.delete,
});

const statusColorMap: Record<string, { bg: string; color: string }> = {
  draft: { bg: 'grey.100', color: 'text.secondary' },

  review: { bg: 'warning.50', color: 'warning.700' },
  approved: { bg: 'info.50', color: 'info.700' },
  published: { bg: 'success.50', color: 'success.700' },
  archived: { bg: 'grey.100', color: 'text.secondary' },
};

const statusLabelMap: Record<string, string> = {
  draft: i18n.t('pdm.document_page.k0'),
  review: i18n.t('pdm.document_page.k1'),
  approved: i18n.t('pdm.document_page.k2'),
  published: i18n.t('pdm.document_page.k3'),
  archived: i18n.t('pdm.document_page.k4'),
};

const typeLabelMap: Record<string, string> = {
  specification: i18n.t('pdm.document_page.k5'),
  manual: i18n.t('pdm.document_page.k6'),
  drawing: i18n.t('pdm.document_page.k7'),
  report: i18n.t('pdm.document_page.k8'),
  procedure: i18n.t('pdm.document_page.k9'),
  other: i18n.t('pdm.document_page.k10'),
};

function extractListData(response: unknown): Document[] {
  if (!response || typeof response !== 'object') return [];
  const obj = response as Record<string, unknown>;
  const data = obj.data;
  if (!data) return [];
  if (Array.isArray(data)) return data as Document[];
  if (typeof data === 'object') {
    const d = data as Record<string, unknown>;
    if (Array.isArray(d.items)) return d.items as Document[];
    if (Array.isArray(d.documents)) return d.documents as Document[];
    if (Array.isArray(d.data)) return d.data as Document[];
  }
  return [];
}

export const DocumentPage: React.FC = () => {
  const theme = useTheme();
  const { t } = useTranslation('pdm');
  const queryClient = useQueryClient();
  const addNotification = useNotificationStore((state) => state.addNotification);
  const [selectedDocId, setSelectedDocId] = useState<string | null>(null);
  const [versionDialogOpen, setVersionDialogOpen] = useState(false);
  const [uploadDialogOpen, setUploadDialogOpen] = useState(false);
  // 上传入口：版本对话框内「上传新版本」与「上传文档」对话框各一个隐藏 input
  const versionUploadInputRef = useRef<HTMLInputElement>(null);
  const uploadDialogInputRef = useRef<HTMLInputElement>(null);

  const { data: docsResp } = useQuery({
    queryKey: QUERY_KEYS.PDM.DOCUMENTS,
    queryFn: async () => documentApi.list(),
    staleTime: 5 * 60 * 1000,
  });

  const documents = extractListData(docsResp);

  const { data: versions = [] } = useQuery<DocumentVersion[]>({
    queryKey: QUERY_KEYS.PDM.DOCUMENT_VERSIONS(selectedDocId || ''),
    queryFn: async () => {
      if (!selectedDocId) return [];
      const response = await documentApi.listVersions(selectedDocId);
      if (response.success && response.data) {
        return response.data as DocumentVersion[];
      }
      return [];
    },
    staleTime: 5 * 60 * 1000,
    enabled: !!selectedDocId,
  });

  const stats = useMemo(() => {
    return {
      total: documents.length,
      published: documents.filter((d) => d.status === 'published').length,
      review: documents.filter((d) => d.status === 'review').length,
    };
  }, [documents]);

  const publishMutation = useMutation({
    mutationFn: (id: string) => documentApi.updateStatus(id, 'published'),
    onSuccess: () => {
      addNotification({
        title: t('pdm.document_page.k12'),
        message: t('pdm.document_page.k11'),
        type: 'success',
      });
      queryClient.invalidateQueries({
        queryKey: QUERY_KEYS.PDM.DOCUMENTS,
        exact: false,
        refetchType: 'active',
      });
    },
    onError: () => {
      addNotification({
        title: t('pdm.document_page.k14'),
        message: t('pdm.document_page.k13'),
        type: 'error',
      });
    },
  });

  const approveMutation = useMutation({
    mutationFn: (id: string) => documentApi.updateStatus(id, 'approved'),
    onSuccess: () => {
      addNotification({
        title: t('pdm.document_page.k16'),
        message: t('pdm.document_page.k15'),
        type: 'success',
      });
      queryClient.invalidateQueries({
        queryKey: QUERY_KEYS.PDM.DOCUMENTS,
        exact: false,
        refetchType: 'active',
      });
    },
    onError: () => {
      addNotification({
        title: t('pdm.document_page.k18'),
        message: t('pdm.document_page.k17'),
        type: 'error',
      });
    },
  });

  const uploadVersionMutation = useMutation({
    mutationFn: ({ documentId, file }: { documentId: string; file: File }) =>
      documentApi.upload(documentId, file),
    onSuccess: (_res, vars) => {
      addNotification({
        title: i18n.t('pdm.document_page.k12'),
        message: i18n.t('pdm.document_page.upload_success'),
        type: 'success',
      });
      queryClient.invalidateQueries({
        queryKey: QUERY_KEYS.PDM.DOCUMENT_VERSIONS(vars.documentId),
        exact: false,
        refetchType: 'active',
      });
      queryClient.invalidateQueries({
        queryKey: QUERY_KEYS.PDM.DOCUMENTS,
        exact: false,
        refetchType: 'active',
      });
      setUploadDialogOpen(false);
    },
    onError: () => {
      addNotification({
        title: i18n.t('pdm.document_page.k14'),
        message: i18n.t('pdm.document_page.upload_failed'),
        type: 'error',
      });
    },
  });

  /** 取某个版本的可用下载地址（后端优先 file_url，否则 data:base64） */
  const resolveVersionUrl = async (
    documentId: string,
    version: DocumentVersion
  ): Promise<string | null> => {
    const response = await documentApi.downloadVersion(documentId, version.id);
    const url = typeof response?.data === 'string' ? response.data : '';
    return response?.success && url ? url : null;
  };

  const handlePreviewDocument = async (doc: Document) => {
    try {
      const versionsResp = await documentApi.listVersions(doc.id);
      const list = (versionsResp?.data ?? []) as DocumentVersion[];
      const version = pickCurrentVersion(list, doc.current_version);
      if (!version) {
        addNotification({
          title: i18n.t('pdm.document_page.k22'),
          message: i18n.t('pdm.document_page.download_no_file'),
          type: 'warning',
        });
        return;
      }
      const url = await resolveVersionUrl(doc.id, version);
      if (!url) {
        addNotification({
          title: i18n.t('pdm.document_page.k22'),
          message: i18n.t('pdm.document_page.download_no_file'),
          type: 'warning',
        });
        return;
      }
      if (!isPreviewable(version.file_type, url)) {
        addNotification({
          title: i18n.t('pdm.document_page.k22'),
          message: i18n.t('pdm.document_page.preview_unsupported'),
          type: 'info',
        });
        return;
      }
      openDocumentUrl(url, `${doc.document_no}_v${version.version_number}`, true);
    } catch (err) {
      addNotification({
        title: i18n.t('pdm.document_page.k25'),
        message: extractErrorMessage(err, i18n.t('pdm.document_page.preview_failed')),
        type: 'error',
      });
    }
  };

  const handleDownloadDocument = async (doc: Document, version?: DocumentVersion) => {
    try {
      let target = version;
      if (!target) {
        const versionsResp = await documentApi.listVersions(doc.id);
        target =
          pickCurrentVersion(
            (versionsResp?.data ?? []) as DocumentVersion[],
            doc.current_version
          ) ?? undefined;
      }
      if (!target) {
        addNotification({
          title: i18n.t('pdm.document_page.k25'),
          message: i18n.t('pdm.document_page.download_no_file'),
          type: 'warning',
        });
        return;
      }
      const url = await resolveVersionUrl(doc.id, target);
      if (!url) {
        addNotification({
          title: i18n.t('pdm.document_page.k25'),
          message: i18n.t('pdm.document_page.download_no_file'),
          type: 'warning',
        });
        return;
      }
      openDocumentUrl(url, `${doc.document_no}_v${target.version_number}`, false);
    } catch (err) {
      addNotification({
        title: i18n.t('pdm.document_page.k25'),
        message: extractErrorMessage(err, i18n.t('pdm.document_page.download_failed')),
        type: 'error',
      });
    }
  };

  const handleVersionFilePicked = (event: React.ChangeEvent<HTMLInputElement>) => {
    const file = event.target.files?.[0];
    event.target.value = '';
    if (!file || !selectedDocId) return;
    uploadVersionMutation.mutate({ documentId: selectedDocId, file });
  };

  const handleUploadDialogFilePicked = (event: React.ChangeEvent<HTMLInputElement>) => {
    const file = event.target.files?.[0];
    event.target.value = '';
    if (!file || !selectedDocId) return;
    uploadVersionMutation.mutate({ documentId: selectedDocId, file });
  };

  const customRowActions = [
    {
      label: t('pdm.document_page.k19'),
      icon: <History size={16} />,
      color: 'info' as const,
      onClick: (row: Record<string, unknown>) => {
        const doc = row as unknown as Document;
        setSelectedDocId(doc.id);
        setVersionDialogOpen(true);
      },
    },
    {
      label: t('pdm.document_page.k20'),
      icon: <Eye size={16} />,
      color: 'primary' as const,
      onClick: (row: Record<string, unknown>) => {
        void handlePreviewDocument(row as unknown as Document);
      },
    },
    {
      label: t('pdm.document_page.k39'),
      icon: <Upload size={16} />,
      color: 'info' as const,
      onClick: (row: Record<string, unknown>) => {
        const doc = row as unknown as Document;
        setSelectedDocId(doc.id);
        setUploadDialogOpen(true);
      },
    },
    {
      label: t('pdm.document_page.k23'),
      icon: <Download size={16} />,
      color: 'success' as const,
      onClick: (row: Record<string, unknown>) => {
        void handleDownloadDocument(row as unknown as Document);
      },
    },
    {
      label: t('pdm.document_page.k26'),
      icon: <CheckCircle size={16} />,
      color: 'success' as const,
      onClick: (row: Record<string, unknown>) => {
        const doc = row as unknown as Document;
        approveMutation.mutate(doc.id);
      },
      show: (row: Record<string, unknown>) => {
        const doc = row as unknown as Document;
        return doc.status === 'review';
      },
    },
    {
      label: t('pdm.document_page.k27'),
      icon: <Upload size={16} />,
      color: 'primary' as const,
      onClick: (row: Record<string, unknown>) => {
        const doc = row as unknown as Document;
        publishMutation.mutate(doc.id);
      },
      show: (row: Record<string, unknown>) => {
        const doc = row as unknown as Document;
        return doc.status === 'approved';
      },
      divider: true,
    },
  ];

  const headerContent = () => (
    <Box
      sx={{
        display: 'grid',
        gridTemplateColumns: { xs: 'repeat(1, 1fr)', sm: 'repeat(2, 1fr)', md: 'repeat(3, 1fr)' },
        gap: 2,
        mb: 3,
      }}
    >
      <Card>
        <CardContent sx={{ p: 2 }}>
          <Box sx={{ display: 'flex', alignItems: 'center', gap: 1.5 }}>
            <Box
              sx={{
                width: 40,
                height: 40,
                bgcolor: 'primary.50',
                borderRadius: 'var(--radius-lg, 12px)',
                display: 'flex',
                alignItems: 'center',
                justifyContent: 'center',
              }}
            >
              <FileText sx={{ width: 20, height: 20, color: 'primary.700' }} />
            </Box>
            <Box>
              <Typography
                variant='body2'
                sx={{
                  color: 'text.secondary',
                  fontSize: designTokens.typography.fontSize.scale['0.875rem'],
                }}
              >
                {t('pdm.document_page.e1')}
              </Typography>
              <Typography
                variant='h5'
                sx={{ fontWeight: 700 }}
              >
                {stats.total}
              </Typography>
            </Box>
          </Box>
        </CardContent>
      </Card>
      <Card>
        <CardContent sx={{ p: 2 }}>
          <Box sx={{ display: 'flex', alignItems: 'center', gap: 1.5 }}>
            <Box
              sx={{
                width: 40,
                height: 40,
                bgcolor: 'success.50',
                borderRadius: 'var(--radius-lg, 12px)',
                display: 'flex',
                alignItems: 'center',
                justifyContent: 'center',
              }}
            >
              <CheckCircle sx={{ width: 20, height: 20, color: 'success.700' }} />
            </Box>
            <Box>
              <Typography
                variant='body2'
                sx={{
                  color: 'text.secondary',
                  fontSize: designTokens.typography.fontSize.scale['0.875rem'],
                }}
              >
                {t('pdm.document_page.e2')}
              </Typography>
              <Typography
                variant='h5'
                sx={{ fontWeight: 700, color: 'success.700' }}
              >
                {stats.published}
              </Typography>
            </Box>
          </Box>
        </CardContent>
      </Card>
      <Card>
        <CardContent sx={{ p: 2 }}>
          <Box sx={{ display: 'flex', alignItems: 'center', gap: 1.5 }}>
            <Box
              sx={{
                width: 40,
                height: 40,
                bgcolor: 'warning.50',
                borderRadius: 'var(--radius-lg, 12px)',
                display: 'flex',
                alignItems: 'center',
                justifyContent: 'center',
              }}
            >
              <AlertCircle sx={{ width: 20, height: 20, color: 'warning.700' }} />
            </Box>
            <Box>
              <Typography
                variant='body2'
                sx={{
                  color: 'text.secondary',
                  fontSize: designTokens.typography.fontSize.scale['0.875rem'],
                }}
              >
                {t('pdm.document_page.e3')}
              </Typography>
              <Typography
                variant='h5'
                sx={{ fontWeight: 700, color: 'warning.700' }}
              >
                {stats.review}
              </Typography>
            </Box>
          </Box>
        </CardContent>
      </Card>
    </Box>
  );

  const detailContent = (row: Record<string, unknown>) => {
    const doc = row as unknown as Document;
    const statusColors = statusColorMap[doc.status] || {
      bg: 'grey.100',
      color: 'text.secondary',
    };
    const statusLabel = statusLabelMap[doc.status] || doc.status;
    const typeLabel = typeLabelMap[doc.type] || doc.type;

    return (
      <Box
        sx={{
          pt: 2,
          display: 'grid',
          gridTemplateColumns: '1fr 1fr',
          gap: 2,
        }}
      >
        <Box>
          <Box
            component='span'
            sx={{
              color: 'text.secondary',
              fontSize: designTokens.typography.fontSize.scale['0.875rem'],
            }}
          >
            {t('pdm.document_page.e4')}
          </Box>
          <Box sx={{ fontWeight: 500 }}>{doc.document_no}</Box>
        </Box>
        <Box>
          <Box
            component='span'
            sx={{
              color: 'text.secondary',
              fontSize: designTokens.typography.fontSize.scale['0.875rem'],
            }}
          >
            {t('pdm.document_page.e5')}
          </Box>
          <Box>{typeLabel}</Box>
        </Box>
        <Box sx={{ gridColumn: '1 / -1' }}>
          <Box
            component='span'
            sx={{
              color: 'text.secondary',
              fontSize: designTokens.typography.fontSize.scale['0.875rem'],
            }}
          >
            {t('pdm.document_page.e6')}
          </Box>
          <Box>{doc.name}</Box>
        </Box>
        <Box>
          <Box
            component='span'
            sx={{
              color: 'text.secondary',
              fontSize: designTokens.typography.fontSize.scale['0.875rem'],
            }}
          >
            {t('pdm.document_page.e7')}
          </Box>
          <Box>v{doc.current_version || '1.0'}</Box>
        </Box>
        <Box>
          <Box
            component='span'
            sx={{
              color: 'text.secondary',
              fontSize: designTokens.typography.fontSize.scale['0.875rem'],
            }}
          >
            {t('pdm.document_page.e8')}
          </Box>
          <Box>{doc.version_count || 1}</Box>
        </Box>
        <Box>
          <Box
            component='span'
            sx={{
              color: 'text.secondary',
              fontSize: designTokens.typography.fontSize.scale['0.875rem'],
            }}
          >
            {t('pdm.document_page.e9')}
          </Box>
          <Box>{doc.category || '-'}</Box>
        </Box>
        <Box>
          <Box
            component='span'
            sx={{
              color: 'text.secondary',
              fontSize: designTokens.typography.fontSize.scale['0.875rem'],
            }}
          >
            {t('pdm.bom_page.e6')}
          </Box>
          <Box sx={{ mt: 0.5 }}>
            <Chip
              label={statusLabel}
              size='small'
              sx={{
                backgroundColor: statusColors.bg,
                color: statusColors.color,
                fontWeight: 500,
              }}
            />
          </Box>
        </Box>
        <Box>
          <Box
            component='span'
            sx={{
              color: 'text.secondary',
              fontSize: designTokens.typography.fontSize.scale['0.875rem'],
            }}
          >
            {t('pdm.document_page.e11')}
          </Box>
          <Box>{doc.uploader_name || '-'}</Box>
        </Box>
        <Box>
          <Box
            component='span'
            sx={{
              color: 'text.secondary',
              fontSize: designTokens.typography.fontSize.scale['0.875rem'],
            }}
          >
            {t('pdm.bom_page.e8')}
          </Box>
          <Box>{doc.created_at ? new Date(doc.created_at).toLocaleDateString('zh-CN') : '-'}</Box>
        </Box>
        {doc.description && (
          <Box sx={{ gridColumn: '1 / -1' }}>
            <Box
              component='span'
              sx={{
                color: 'text.secondary',
                fontSize: designTokens.typography.fontSize.scale['0.875rem'],
              }}
            >
              {t('pdm.bom_page.e9')}
            </Box>
            <Box>{doc.description}</Box>
          </Box>
        )}
      </Box>
    );
  };

  const selectedDoc = documents.find((d) => d.id === selectedDocId);

  return (
    <PageContainer
      headerProps={{
        pageIcon: <FileText className={styles.il1} />,
        pageGradient: `linear-gradient(135deg, ${theme.palette.primary.main} 0%, ${theme.palette.primary.dark} 100%)`,
      }}
      maxWidth='xl'
    >
      <CrudPage
        schema={documentSchema}
        apiAdapter={baseAdapter}
        breadcrumbs={[{ label: 'PDM' }, { label: t('pdm.document_page.k28') }]}
        headerContent={headerContent}
        detailContent={detailContent}
        detailMaxWidth='lg'
        customRowActions={customRowActions}
      />

      <Dialog
        open={versionDialogOpen}
        onClose={() => setVersionDialogOpen(false)}
        maxWidth='md'
        fullWidth
      >
        <DialogTitle>{t('pdm.document_page.r1', { v1: selectedDoc?.name || '' })}</DialogTitle>
        <DialogContent dividers>
          {versions.length === 0 ? (
            <Box sx={{ py: 4, textAlign: 'center', color: 'text.secondary' }}>
              {t('pdm.document_page.k29')}
            </Box>
          ) : (
            <List>
              {versions.map((version, index) => (
                <ListItem
                  key={version.id}
                  divider={index < versions.length - 1}
                  secondaryAction={
                    <Box sx={{ display: 'flex', gap: 1 }}>
                      <Tooltip title={t('pdm.document_page.k30')}>
                        <IconButton
                          size='small'
                          aria-label={t('pdm.document_page.k31')}
                          onClick={() => {
                            if (!selectedDoc) return;
                            void handleDownloadDocument(selectedDoc, version);
                          }}
                        >
                          <Download size={16} />
                        </IconButton>
                      </Tooltip>
                      <Tooltip title={t('pdm.document_page.k32')}>
                        <IconButton
                          size='small'
                          aria-label={t('pdm.document_page.k33')}
                          onClick={() => {
                            if (!selectedDoc) return;
                            if (!isPreviewable(version.file_type, version.file_url)) {
                              addNotification({
                                title: i18n.t('pdm.document_page.k22'),
                                message: i18n.t('pdm.document_page.preview_unsupported'),
                                type: 'info',
                              });
                              return;
                            }
                            void resolveVersionUrl(selectedDoc.id, version).then((url) => {
                              if (url) {
                                openDocumentUrl(
                                  url,
                                  `${selectedDoc.document_no}_v${version.version_number}`,
                                  true
                                );
                              } else {
                                addNotification({
                                  title: i18n.t('pdm.document_page.k22'),
                                  message: i18n.t('pdm.document_page.download_no_file'),
                                  type: 'warning',
                                });
                              }
                            });
                          }}
                        >
                          <Eye size={16} />
                        </IconButton>
                      </Tooltip>
                    </Box>
                  }
                >
                  <ListItemIcon>
                    <Clock
                      size={18}
                      color='disabled'
                    />
                  </ListItemIcon>
                  <ListItemText
                    primary={
                      <Box sx={{ display: 'flex', alignItems: 'center', gap: 1 }}>
                        <Typography
                          variant='body2'
                          sx={{ fontWeight: 600 }}
                        >
                          v{version.version_number}
                        </Typography>
                        {index === 0 && (
                          <Chip
                            label={t('pdm.document_page.k34')}
                            size='small'
                            sx={{
                              backgroundColor: 'success.50',
                              color: 'success.700',
                              fontWeight: 500,
                              fontSize: designTokens.typography.fontSize.scale['0.75rem'],
                            }}
                          />
                        )}
                      </Box>
                    }
                    secondary={
                      <Box>
                        <Typography
                          variant='caption'
                          sx={{ color: 'text.secondary', display: 'block' }}
                        >
                          {version.changes.join(', ') ||
                            version.description ||
                            t('pdm.document_page.k35')}
                        </Typography>
                        <Typography
                          variant='caption'
                          sx={{ color: 'text.secondary' }}
                        >
                          {version.created_at
                            ? new Date(version.created_at).toLocaleString('zh-CN')
                            : ''}
                        </Typography>
                      </Box>
                    }
                  />
                </ListItem>
              ))}
            </List>
          )}
        </DialogContent>
        <DialogActions>
          <Button onClick={() => setVersionDialogOpen(false)}>{t('pdm.document_page.k36')}</Button>
          <Button
            variant='outlined'
            startIcon={<Plus size={16} />}
            disabled={uploadVersionMutation.isPending || !selectedDocId}
            onClick={() => versionUploadInputRef.current?.click()}
          >
            {uploadVersionMutation.isPending
              ? t('pdm.document_page.uploading')
              : t('pdm.document_page.e14')}
          </Button>
          <input
            ref={versionUploadInputRef}
            type='file'
            hidden
            onChange={handleVersionFilePicked}
          />
        </DialogActions>
      </Dialog>

      <Dialog
        open={uploadDialogOpen}
        onClose={() => setUploadDialogOpen(false)}
        maxWidth='sm'
        fullWidth
      >
        <DialogTitle>
          {t('pdm.document_page.k39')}
          {selectedDoc ? ` - ${selectedDoc.name}` : ''}
        </DialogTitle>
        <DialogContent>
          <Box
            sx={{
              mt: 2,
              p: 4,
              border: '2px dashed',
              borderColor: 'divider',
              borderRadius: 'var(--radius-md, 8px)',
              textAlign: 'center',
              cursor: 'pointer',
              '&:hover': {
                borderColor: 'primary.main',
                backgroundColor: 'action.hover',
              },
            }}
            onClick={() => uploadDialogInputRef.current?.click()}
          >
            <Upload
              size={32}
              style={{ margin: `0 auto ${designTokens.spacing.sm}px`, opacity: 0.5 }}
            />
            <Typography
              variant='body2'
              sx={{ color: 'text.secondary' }}
            >
              {t('pdm.document_page.e15')}
            </Typography>
          </Box>
        </DialogContent>
        <DialogActions>
          <Button onClick={() => setUploadDialogOpen(false)}>{t('pdm.document_page.k42')}</Button>
          <Button
            variant='contained'
            disabled={uploadVersionMutation.isPending || !selectedDocId}
            onClick={() => uploadDialogInputRef.current?.click()}
          >
            {uploadVersionMutation.isPending
              ? t('pdm.document_page.uploading')
              : t('pdm.document_page.e16')}
          </Button>
          <input
            ref={uploadDialogInputRef}
            type='file'
            hidden
            onChange={handleUploadDialogFilePicked}
          />
        </DialogActions>
      </Dialog>
    </PageContainer>
  );
};

export default DocumentPage;
