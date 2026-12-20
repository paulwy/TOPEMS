import { Box, Typography, Chip, Stack, useTheme } from '@mui/material';
import React, { useState, useMemo, useCallback } from 'react';
import { BookOpen, FolderOpen, FileText } from 'lucide-react';
import { useQuery, useMutation, useQueryClient } from '@tanstack/react-query';

import { useNotificationStore } from '@/store';
import { TreePageTemplate, type TreeNode } from '@/components/templates';
import CrudPage, { type CrudApiAdapter } from '@/components/templates/CrudPage';
import { PageContainer } from '@/components/common';
import { documentSchema } from '@/schemas/doc';
import i18n from '@/i18n';
import { docApi } from '@/api/doc';
import { CACHE_DURATIONS, QUERY_KEYS } from '@/lib/reactQuery';

interface KBFolder {
  id: string;
  name: string;
  description: string | null;
  parentId: string | null;
}

interface KBDoc {
  id: string;
  title: string;
  folderId: string | null;
  status: string;
  author: string;
  updatedAt: string;
  contentType: string | null;
}

/** unified-core `/folders` 原始结构（裸数组，兼容分页对象）。 */
interface RawFolder {
  id: string;
  name: string;
  description?: string | null;
  parentId?: string | null;
  parent_id?: string | null;
}

/** unified-core `/documents` 原始结构（裸数组，兼容分页对象）。 */
interface RawDoc {
  id: string;
  title?: string | null;
  file_name?: string | null;
  folder_id?: string | null;
  status?: string | null;
  content_type?: string | null;
  created_by?: string | null;
  updated_at?: string;
}

const UNCATEGORIZED_ID = '__uncategorized__';

const collectSubtreeIds = (folderId: string, folders: KBFolder[]): Set<string> => {
  const ids = new Set<string>([folderId]);
  let added = true;
  while (added) {
    added = false;
    for (const f of folders) {
      if (f.parentId && ids.has(f.parentId) && !ids.has(f.id)) {
        ids.add(f.id);
        added = true;
      }
    }
  }
  return ids;
};

const DocumentKnowledgeBasePage: React.FC = () => {
  const theme = useTheme();
  const addNotification = useNotificationStore((state) => state.addNotification);
  const queryClient = useQueryClient();

  const [searchQuery, setSearchQuery] = useState('');
  const [selectedNode, setSelectedNode] = useState<TreeNode | null>(null);
  const [selectedFolderId, setSelectedFolderId] = useState<string | null>(null);

  const { data: folders = [], isPending: foldersPending } = useQuery<KBFolder[]>({
    queryKey: QUERY_KEYS.DOC.FOLDERS,
    queryFn: async () => {
      const res = await docApi.listFolders();
      if (!res.success || !res.data) return [];
      const raw = res.data as unknown as
        RawFolder[] | { folders?: RawFolder[]; items?: RawFolder[] };
      const list = Array.isArray(raw) ? raw : (raw.folders ?? raw.items ?? []);
      return list.map((f) => ({
        id: f.id,
        name: f.name,
        description: f.description ?? null,
        parentId: f.parentId ?? f.parent_id ?? null,
      }));
    },
    staleTime: CACHE_DURATIONS.MEDIUM,
  });

  const { data: docs = [], isPending: docsPending } = useQuery<KBDoc[]>({
    queryKey: QUERY_KEYS.DOC.DOCUMENTS,
    queryFn: async () => {
      const res = await docApi.list();
      if (!res.success || !res.data) return [];
      const raw = res.data as unknown as RawDoc[] | { files?: RawDoc[]; items?: RawDoc[] };
      const list = Array.isArray(raw) ? raw : (raw.files ?? raw.items ?? []);
      return list.map((d) => ({
        id: d.id,
        title: d.title || d.file_name || i18n.t('pages.knowledge_base_page.k38'),
        folderId: d.folder_id ?? null,
        status: d.status ?? 'draft',
        author: d.created_by ?? '',
        updatedAt: d.updated_at ?? '',
        contentType: d.content_type ?? null,
      }));
    },
    staleTime: CACHE_DURATIONS.MEDIUM,
  });

  const deleteMutation = useMutation({
    mutationFn: (id: string) => docApi.delete(id),
    onSuccess: () => {
      queryClient.invalidateQueries({ queryKey: QUERY_KEYS.DOC.DOCUMENTS });
    },
  });

  const folderNameById = useCallback(
    (folderId: string): string => folders.find((f) => f.id === folderId)?.name ?? '',
    [folders]
  );

  const treeData = useMemo((): TreeNode[] => {
    const search = searchQuery.trim().toLowerCase();
    const matchDoc = (d: KBDoc) => !search || d.title.toLowerCase().includes(search);
    const matchFolder = (f: KBFolder) => !search || f.name.toLowerCase().includes(search);

    const docItem = (doc: KBDoc): TreeNode => ({
      id: doc.id,
      name: doc.title,
      type: 'item',
      data: doc,
      icon: (
        <Box
          sx={{
            width: 28,
            height: 28,
            borderRadius: 'var(--radius-sm, 4px)',
            display: 'flex',
            alignItems: 'center',
            justifyContent: 'center',
            bgcolor: 'var(--surface-2)',
          }}
        >
          <FileText
            size={14}
            style={{ color: theme.palette.text.secondary }}
          />
        </Box>
      ),
    });

    const buildFolder = (folder: KBFolder): TreeNode | null => {
      const childFolders = folders.filter((f) => f.parentId === folder.id);
      const childNodes = childFolders.map(buildFolder).filter((n): n is TreeNode => n !== null);
      const folderDocs = docs.filter((d) => d.folderId === folder.id && matchDoc(d));
      if (childNodes.length === 0 && folderDocs.length === 0 && !matchFolder(folder)) {
        return null;
      }
      return {
        id: folder.id,
        name: folder.name,
        type: 'folder',
        icon: (
          <Box
            sx={{
              width: 28,
              height: 28,
              borderRadius: 'var(--radius-sm, 4px)',
              display: 'flex',
              alignItems: 'center',
              justifyContent: 'center',
              bgcolor: 'primary.50',
            }}
          >
            <FolderOpen sx={{ width: 16, height: 16, color: 'primary.main' }} />
          </Box>
        ),
        children: [...childNodes, ...folderDocs.map(docItem)],
      };
    };

    const roots = folders
      .filter((f) => !f.parentId)
      .map(buildFolder)
      .filter((n): n is TreeNode => n !== null);

    const uncategorized = docs.filter((d) => !d.folderId && matchDoc(d));
    if (uncategorized.length > 0) {
      roots.push({
        id: UNCATEGORIZED_ID,
        name: i18n.t('pages.knowledge_base_page.k43'),
        type: 'folder',
        icon: (
          <Box
            sx={{
              width: 28,
              height: 28,
              borderRadius: 'var(--radius-sm, 4px)',
              display: 'flex',
              alignItems: 'center',
              justifyContent: 'center',
              bgcolor: 'var(--surface-2)',
            }}
          >
            <FolderOpen sx={{ width: 16, height: 16, color: 'text.secondary' }} />
          </Box>
        ),
        children: uncategorized.map(docItem),
      });
    }

    return roots;
  }, [folders, docs, searchQuery, theme]);

  const handleSelectNode = useCallback(
    (node: TreeNode | null) => {
      setSelectedNode(node);
      if (!node) {
        setSelectedFolderId(null);
        return;
      }
      if (node.type === 'folder') {
        setSelectedFolderId(node.id);
      } else if (node.type === 'item' && node.data) {
        const doc = node.data as KBDoc;
        addNotification({
          title: i18n.t('pages.knowledge_base_page.k36'),
          message: `${i18n.t('pages.knowledge_base_page.k1')}${doc.title}"...`,
          type: 'info',
        });
      }
    },
    [addNotification]
  );

  const selectedFolder = useMemo(() => {
    if (!selectedFolderId) return null;
    if (selectedFolderId === UNCATEGORIZED_ID) {
      return {
        id: UNCATEGORIZED_ID,
        name: i18n.t('pages.knowledge_base_page.k43'),
        description: null as string | null,
      };
    }
    return folders.find((f) => f.id === selectedFolderId) ?? null;
  }, [selectedFolderId, folders]);

  const scopeDocs = useMemo(() => {
    if (!selectedFolder) return [];
    if (selectedFolder.id === UNCATEGORIZED_ID) {
      return docs.filter((d) => !d.folderId);
    }
    const ids = collectSubtreeIds(selectedFolder.id, folders);
    return docs.filter((d) => d.folderId && ids.has(d.folderId));
  }, [selectedFolder, docs, folders]);

  const publishedCount = useMemo(
    () => scopeDocs.filter((d) => d.status === 'published').length,
    [scopeDocs]
  );

  const apiAdapter: CrudApiAdapter = useMemo(
    () => ({
      list: async (params) => {
        const search = (params?.search as string | undefined)?.toLowerCase();
        const rows = scopeDocs.map((doc) => ({
          id: doc.id,
          name: doc.title,
          author: doc.author,
          updated_at: doc.updatedAt,
          status: doc.status,
          folder_id: doc.folderId,
          folder_name: doc.folderId ? folderNameById(doc.folderId) : '',
          category: doc.folderId
            ? folderNameById(doc.folderId)
            : i18n.t('pages.knowledge_base_page.k43'),
          content_type: doc.contentType ?? 'text/html',
          size: 0,
          created_at: doc.updatedAt,
        }));
        const filtered = search
          ? rows.filter((r) => String(r.name).toLowerCase().includes(search))
          : rows;
        return { data: filtered, total: filtered.length };
      },
      create: async () => ({}),
      update: async () => ({}),
      delete: async (id: string) => {
        await deleteMutation.mutateAsync(id);
      },
    }),
    [scopeDocs, folderNameById, deleteMutation]
  );

  const detailPanel = useCallback(
    (node: TreeNode | null) => {
      if (!node || !selectedFolder) {
        return (
          <Box sx={{ textAlign: 'center', py: 8 }}>
            <BookOpen
              size={48}
              style={{
                color: theme.palette.text.disabled,
                margin: `0 auto 16px`,
              }}
            />
            <Typography color='text.secondary'>
              {i18n.t('pages.knowledge_base_page.k37')}
            </Typography>
          </Box>
        );
      }

      return (
        <Box>
          <Box sx={{ mb: 3, pb: 2, borderBottom: 1, borderColor: 'divider' }}>
            <Stack
              direction='row'
              spacing={1}
              sx={{ alignItems: 'center', mb: 1 }}
            >
              <Box
                sx={{
                  width: 36,
                  height: 36,
                  borderRadius: 'var(--radius-sm, 4px)',
                  display: 'flex',
                  alignItems: 'center',
                  justifyContent: 'center',
                  bgcolor: 'primary.50',
                }}
              >
                <FolderOpen sx={{ width: 20, height: 20, color: 'primary.main' }} />
              </Box>
              <Box>
                <Typography
                  variant='h6'
                  sx={{ fontWeight: 600 }}
                >
                  {selectedFolder.name}
                </Typography>
                {selectedFolder.description && (
                  <Typography
                    variant='body2'
                    color='text.secondary'
                  >
                    {selectedFolder.description}
                  </Typography>
                )}
              </Box>
            </Stack>
            <Stack
              direction='row'
              spacing={2}
              sx={{ mt: 2 }}
            >
              <Chip
                size='small'
                label={`${i18n.t('pages.knowledge_base_page.k44')} ${scopeDocs.length}`}
                sx={{ bgcolor: 'primary.50', color: 'primary.main' }}
              />
              <Chip
                size='small'
                label={`${i18n.t('pages.knowledge_base_page.k3')} ${publishedCount}`}
                sx={{ bgcolor: 'success.50', color: 'success.700' }}
              />
            </Stack>
          </Box>

          <CrudPage
            schema={documentSchema}
            apiAdapter={apiAdapter}
            breadcrumbs={[]}
          />
        </Box>
      );
    },
    [selectedFolder, scopeDocs, publishedCount, apiAdapter, theme]
  );

  return (
    <PageContainer
      headerProps={{
        pageIcon: <BookOpen size={20} />,
        backButton: {
          href: '/document/dashboard',
        },
      }}
    >
      <TreePageTemplate
        title=''
        subtitle=''
        data={treeData}
        loading={foldersPending || docsPending}
        searchPlaceholder={i18n.t('pages.knowledge_base_page.k5')}
        onSearch={setSearchQuery}
        onSelect={handleSelectNode}
        selectedId={selectedNode?.id}
        detailPanel={detailPanel}
        detailPanelTitle={selectedFolder ? i18n.t('pages.knowledge_base_page.k38') : undefined}
        onRefresh={() => {
          addNotification({
            title: i18n.t('pages.knowledge_base_page.k39'),
            message: i18n.t('pages.knowledge_base_page.k40'),
            type: 'success',
          });
        }}
        showRefresh={true}
        emptyState={{
          emoji: '📚',
          title: i18n.t('pages.knowledge_base_page.k41'),
          description: i18n.t('pages.knowledge_base_page.k42'),
        }}
      />
    </PageContainer>
  );
};

export default DocumentKnowledgeBasePage;
