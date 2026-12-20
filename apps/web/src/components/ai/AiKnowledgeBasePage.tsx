import React, { useState, useCallback, useEffect, useMemo, useRef } from 'react';
import styles from './AiKnowledgeBasePage.module.css';
import { formatDate } from '@/utils/date';
import {
  Alert,
  Box,
  Typography,
  Button,
  Paper,
  TextField,
  Chip,
  Divider,
  CircularProgress,
  List,
  ListItem,
  ListItemButton,
  ListItemIcon,
  ListItemText,
  Avatar,
  InputAdornment,
  IconButton,
  ListItemSecondaryAction,
  Tooltip,
  useTheme,
} from '@mui/material';
import {
  Search,
  BookOpen,
  FileText,
  RefreshCw,
  Sparkles,
  Clock,
  MessageSquare,
  HelpCircle,
  FolderOpen,
  Upload,
  Trash2,
} from 'lucide-react';
import { AiToolPageTemplate } from '@/components/templates';
import { useNotificationStore } from '@/store';
import { knowledgeApi, type KnowledgeDocument } from '@/api/ai/knowledge';
import i18n from '@/i18n';

const formatFileSize = (bytes: number): string => {
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
};

type KnowledgeDocumentView = {
  id: string;
  title: string;
  type: string;
  size: string;
  updatedAt: string;
};

const toDocumentView = (doc: KnowledgeDocument): KnowledgeDocumentView => ({
  id: doc.id,
  title: doc.title || doc.id,
  type: doc.doc_type || 'manual',
  size: doc.file_size != null ? formatFileSize(doc.file_size) : '-',
  updatedAt: doc.updated_at ? formatDate(doc.updated_at) : '',
});

const getSampleFollowUp = () => [
  i18n.t('ai.ai_knowledge_base_page.k5'),
  i18n.t('ai.ai_knowledge_base_page.k4'),
  i18n.t('ai.ai_knowledge_base_page.k3'),
];

type ChatMessage = {
  id: string;
  type: 'user' | 'ai';
  content: string;
  timestamp: Date;
  sources?: Array<{
    title: string;
    similarity: number;
    document_id?: string;
    score?: number;
  }>;
  confidence?: number;
};

export const AiKnowledgeBasePage: React.FC = () => {
  const theme = useTheme();
  const addNotification = useNotificationStore((state) => state.addNotification);
  const [query, setQuery] = useState('');
  const [selectedDocs, setSelectedDocs] = useState<string[]>([]);
  const [searching, setSearching] = useState(false);
  const [chatHistory, setChatHistory] = useState<ChatMessage[]>([]);
  const [documentList, setDocumentList] = useState<KnowledgeDocumentView[]>([]);
  const [docsLoading, setDocsLoading] = useState(false);
  const [docsError, setDocsError] = useState<string | null>(null);
  const [documentQuery, setDocumentQuery] = useState('');
  const [filterType, setFilterType] = useState<string>('all');
  const [uploading, setUploading] = useState(false);
  const fileInputRef = useRef<HTMLInputElement>(null);
  const kbIdRef = useRef<string | null>(null);

  // 上传文档：取默认知识库 id（懒加载），无知识库时自动创建默认知识库，multipart 上传后刷新列表
  const ensureKbId = useCallback(async (): Promise<string | null> => {
    if (kbIdRef.current) return kbIdRef.current;
    try {
      const res = await knowledgeApi.listKnowledgeBases({ page_size: 1 });
      const kb = res?.data?.[0];
      if (kb) {
        kbIdRef.current = kb.id;
        return kb.id;
      }
    } catch {
      // 列表查询失败则继续尝试自动创建
    }
    try {
      const created = await knowledgeApi.createKnowledgeBase({
        name: i18n.t('ai.knowledge_base.label.default_kb_name'),
        kb_type: 'general',
      });
      if (!created?.data?.id) return null;
      kbIdRef.current = created.data.id;
      return created.data.id;
    } catch {
      return null;
    }
  }, []);

  const handleUploadClick = () => {
    fileInputRef.current?.click();
  };

  const handleFileChange = async (e: React.ChangeEvent<HTMLInputElement>) => {
    const file = e.target.files?.[0];
    e.target.value = '';
    if (!file) return;
    const kbId = await ensureKbId();
    if (!kbId) {
      addNotification({
        title: i18n.t('ai.knowledge_base.message.notice'),
        message: i18n.t('ai.knowledge_base.message.no_knowledge_base'),
        type: 'warning',
      });
      return;
    }
    setUploading(true);
    try {
      await knowledgeApi.uploadDocument(kbId, file);
      addNotification({
        title: i18n.t('ai.knowledge_base.message.notice'),
        message: i18n.t('ai.knowledge_base.message.upload_success'),
        type: 'success',
      });
      refreshDocuments();
    } catch {
      addNotification({
        title: i18n.t('ai.knowledge_base.message.notice'),
        message: i18n.t('ai.knowledge_base.message.upload_fail'),
        type: 'error',
      });
    } finally {
      setUploading(false);
    }
  };

  const handleDeleteDocument = async (docId: string) => {
    if (!window.confirm(i18n.t('ai.knowledge_base.message.confirm_delete'))) return;
    try {
      await knowledgeApi.deleteDocument(docId);
      setDocumentList((prev) => prev.filter((d) => d.id !== docId));
      setSelectedDocs((prev) => prev.filter((id) => id !== docId));
      addNotification({
        title: i18n.t('ai.knowledge_base.message.notice'),
        message: i18n.t('ai.knowledge_base.message.delete_success'),
        type: 'success',
      });
    } catch {
      addNotification({
        title: i18n.t('ai.knowledge_base.message.notice'),
        message: i18n.t('ai.knowledge_base.message.delete_fail'),
        type: 'error',
      });
    }
  };

  // 知识库列表只展示后端真实文档；空列表和请求失败分别显示空态/错误态，不再回退样例。
  const refreshDocuments = useCallback(async () => {
    setDocsLoading(true);
    setDocsError(null);
    try {
      const res = await knowledgeApi.listDocuments();
      setDocumentList((res?.data ?? []).map(toDocumentView));
    } catch {
      setDocumentList([]);
      setDocsError(i18n.t('ai.knowledge_base.message.load_failed'));
    } finally {
      setDocsLoading(false);
    }
  }, []);

  const filteredDocuments = useMemo(() => {
    const keyword = documentQuery.trim().toLowerCase();
    return documentList.filter((doc) => {
      const matchesType = filterType === 'all' || doc.type === filterType;
      const matchesKeyword = !keyword || doc.title.toLowerCase().includes(keyword);
      return matchesType && matchesKeyword;
    });
  }, [documentList, documentQuery, filterType]);

  useEffect(() => {
    refreshDocuments();
  }, [refreshDocuments]);

  const handleSendQuery = useCallback(async () => {
    if (!query.trim()) {
      addNotification({
        title: i18n.t('ai.knowledge_base.message.notice'),
        message: i18n.t('ai.knowledge_base.message.input_question'),
        type: 'warning',
      });
      return;
    }

    setSearching(true);
    const userMessage: ChatMessage = {
      id: `msg-${Date.now()}`,
      type: 'user',
      content: query,
      timestamp: new Date(),
    };
    setChatHistory((prev) => [...prev, userMessage]);

    // 遗留⑩闭环（2026-09-08）：问答接真实知识库 RAG 接口；失败回退示例答案
    try {
      const res = await knowledgeApi.askQuestion({ question: query, top_k: 5 });
      const data = res?.data;
      if (data?.answer) {
        const aiMessage: ChatMessage = {
          id: `msg-${Date.now()}-ai`,
          type: 'ai',
          content: data.answer,
          timestamp: new Date(),
          sources: (data.sources ?? []).map((s) => ({
            title: s.document_title ?? i18n.t('ai.knowledge_base.label.knowledge_document'),
            similarity: s.score ?? 0,
            document_id: s.document_id,
            score: s.score,
          })),
          confidence: data.confidence,
        };
        setChatHistory((prev) => [...prev, aiMessage]);
        setQuery('');
      } else {
        throw new Error('empty answer');
      }
    } catch {
      addNotification({
        title: i18n.t('ai.knowledge_base.message.notice'),
        message: i18n.t('ai.knowledge_base.message.ask_failed'),
        type: 'error',
      });
    } finally {
      setSearching(false);
    }
  }, [query, addNotification]);

  const handleSelectDocument = (docId: string) => {
    setSelectedDocs((prev) =>
      prev.includes(docId) ? prev.filter((id) => id !== docId) : [...prev, docId]
    );
  };

  const getTypeIcon = (type: string) => {
    switch (type) {
      case 'manual':
        return (
          <BookOpen
            size={16}
            style={{ color: theme.palette.primary.main }}
          />
        );
      case 'guide':
        return (
          <FileText
            size={16}
            style={{ color: theme.palette.info[700] }}
          />
        );
      case 'process':
        return (
          <FolderOpen
            size={16}
            style={{ color: theme.palette.success[700] }}
          />
        );
      default:
        return (
          <FileText
            size={16}
            style={{ color: theme.palette.text.secondary }}
          />
        );
    }
  };

  const getTypeLabel = (type: string) => {
    switch (type) {
      case 'manual':
        return i18n.t('ai.knowledge_base.type.manual');
      case 'guide':
        return i18n.t('ai.knowledge_base.type.guide');
      case 'process':
        return i18n.t('ai.knowledge_base.type.process');
      default:
        return i18n.t('ai.knowledge_base.type.document');
    }
  };

  return (
    <AiToolPageTemplate
      title={i18n.t('ai.knowledge_base.title')}
      description={i18n.t('ai.knowledge_base.subtitle')}
      leftPanelWidth={3}
      leftPanelBreakpoint='lg'
      pageContainerProps={{
        headerProps: {
          pageIcon: <BookOpen className={styles.il1} />,
          pageGradient: `linear-gradient(135deg, ${theme.palette.blue[400]} 0%, ${theme.palette.purple[500]} 100%)`,
        },
      }}
      leftPanel={
        <Paper sx={{ borderRadius: 'var(--radius-lg, 12px)', p: 3, height: '100%' }}>
          <Box
            sx={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', mb: 2 }}
          >
            <Typography
              variant='subtitle1'
              sx={{ fontWeight: 600 }}
            >
              {i18n.t('ai.knowledge_base.label.document_library')}
            </Typography>
            <Button
              size='small'
              variant='outlined'
              startIcon={<Upload size={14} />}
              onClick={handleUploadClick}
              disabled={uploading}
            >
              {uploading
                ? i18n.t('ai.knowledge_base.button.uploading')
                : i18n.t('ai.knowledge_base.button.upload')}
            </Button>
            <input
              ref={fileInputRef}
              type='file'
              hidden
              onChange={handleFileChange}
              accept='.md,.txt,.pdf,.docx,.csv'
            />
          </Box>

          <Box sx={{ mb: 2 }}>
            <TextField
              fullWidth
              size='small'
              placeholder={i18n.t('ai.knowledge_base.label.search_document')}
              value={documentQuery}
              onChange={(event) => setDocumentQuery(event.target.value)}
              slotProps={{
                input: {
                  startAdornment: (
                    <InputAdornment position='start'>
                      <Search size={16} />
                    </InputAdornment>
                  ),
                },
              }}
              sx={{ mb: 2 }}
            />
            <Box sx={{ display: 'flex', gap: 1, flexWrap: 'wrap' }}>
              {['all', 'manual', 'guide', 'process'].map((type) => (
                <Chip
                  key={type}
                  label={
                    type === 'all' ? i18n.t('ai.knowledge_base.label.all') : getTypeLabel(type)
                  }
                  size='small'
                  variant={filterType === type ? 'filled' : 'outlined'}
                  onClick={() => setFilterType(type)}
                  sx={{ cursor: 'pointer' }}
                />
              ))}
            </Box>
          </Box>

          <Divider sx={{ mb: 2 }} />

          <List>
            {docsLoading && (
              <Box
                sx={{ display: 'flex', justifyContent: 'center', py: 3 }}
                data-testid='ai-knowledge-documents-loading'
              >
                <CircularProgress size={24} />
              </Box>
            )}

            {!docsLoading && docsError && (
              <Alert
                severity='error'
                sx={{ mb: 2 }}
                action={
                  <Button
                    color='inherit'
                    size='small'
                    onClick={() => void refreshDocuments()}
                    data-testid='ai-knowledge-documents-retry'
                  >
                    {i18n.t('ai.knowledge_base.button.retry')}
                  </Button>
                }
                data-testid='ai-knowledge-documents-error'
              >
                {docsError}
              </Alert>
            )}

            {!docsLoading && !docsError && filteredDocuments.length === 0 && (
              <Typography
                variant='body2'
                color='text.secondary'
                sx={{ py: 2 }}
                data-testid='ai-knowledge-documents-empty'
              >
                {documentQuery || filterType !== 'all'
                  ? i18n.t('ai.knowledge_base.message.no_search_results')
                  : i18n.t('ai.knowledge_base.message.empty_documents')}
              </Typography>
            )}

            {!docsLoading &&
              !docsError &&
              filteredDocuments.map((doc) => (
                <ListItemButton
                  key={doc.id}
                  onClick={() => handleSelectDocument(doc.id)}
                  sx={{
                    borderRadius: 'var(--radius-md, 8px)',
                    mb: 1,
                    bgcolor: selectedDocs.includes(doc.id) ? 'primary.light' : undefined,
                    '&:hover': { bgcolor: 'var(--surface-2)' },
                  }}
                >
                  <ListItemIcon>{getTypeIcon(doc.type)}</ListItemIcon>
                  <ListItemText
                    primary={doc.title}
                    secondary={`${doc.size} · ${i18n.t('ai.knowledge_base.label.updated_at')} ${doc.updatedAt}`}
                  />
                  <ListItemSecondaryAction>
                    <Tooltip title={i18n.t('ai.knowledge_base.message.confirm_delete')}>
                      <IconButton
                        edge='end'
                        size='small'
                        aria-label='delete'
                        onClick={(e) => {
                          e.stopPropagation();
                          void handleDeleteDocument(doc.id);
                        }}
                      >
                        <Trash2 size={14} />
                      </IconButton>
                    </Tooltip>
                  </ListItemSecondaryAction>
                </ListItemButton>
              ))}
          </List>

          {selectedDocs.length > 0 && (
            <Box sx={{ mt: 2 }}>
              <Typography
                variant='body2'
                color='text.secondary'
                sx={{ mb: 1 }}
              >
                {i18n.t('ai.knowledge_base.label.selected_docs', {
                  count: selectedDocs.length,
                })}
              </Typography>
              <Button
                fullWidth
                size='small'
                variant='outlined'
                onClick={() => setSelectedDocs([])}
              >
                {i18n.t('ai.knowledge_base.label.clear_selection')}
              </Button>
            </Box>
          )}
        </Paper>
      }
      rightPanel={
        <Box sx={{ p: 3, height: '100%', minHeight: 600 }}>
          <Box
            sx={{
              display: 'flex',
              justifyContent: 'space-between',
              alignItems: 'center',
              mb: 3,
            }}
          >
            <Typography
              variant='subtitle1'
              sx={{ fontWeight: 600 }}
            >
              <Box sx={{ display: 'flex', alignItems: 'center', gap: 1 }}>
                <Sparkles
                  size={18}
                  style={{ color: theme.palette.yellow[500] }}
                />
                {i18n.t('ai.knowledge_base.label.smart_qa')}
              </Box>
            </Typography>
            <Box sx={{ display: 'flex', gap: 1 }}>
              <Chip
                label={i18n.t('ai.knowledge_base.label.knowledge_base')}
                size='small'
                color='primary'
                variant='outlined'
              />
              <Chip
                label='AI'
                size='small'
                color='secondary'
              />
            </Box>
          </Box>

          <Box sx={{ flex: 1, overflow: 'auto', mb: 3, maxHeight: 400 }}>
            {chatHistory.length === 0 ? (
              <Box
                sx={{
                  height: 300,
                  display: 'flex',
                  flexDirection: 'column',
                  alignItems: 'center',
                  justifyContent: 'center',
                  border: '1px dashed',
                  borderColor: 'divider',
                  borderRadius: 'var(--radius-lg, 12px)',
                }}
              >
                <HelpCircle
                  size={48}
                  style={{ color: theme.palette.text.disabled, marginBottom: 'var(--space-3)' }}
                />
                <Typography
                  variant='body1'
                  color='text.secondary'
                >
                  {i18n.t('ai.knowledge_base.message.welcome')}
                </Typography>
                <Typography
                  variant='body2'
                  color='text.secondary'
                >
                  {i18n.t('ai.knowledge_base.message.welcome_desc')}
                </Typography>
                <Box sx={{ mt: 3, display: 'flex', gap: 2 }}>
                  {[
                    i18n.t('ai.knowledge_base.mock.q_1'),
                    i18n.t('ai.knowledge_base.example.q_2'),
                    i18n.t('ai.knowledge_base.example.q_3'),
                  ].map((example) => (
                    <Chip
                      key={example}
                      label={example}
                      size='small'
                      variant='outlined'
                      onClick={() => setQuery(example)}
                      sx={{ cursor: 'pointer' }}
                    />
                  ))}
                </Box>
              </Box>
            ) : (
              <List>
                {chatHistory.map((msg) => (
                  <ListItem
                    key={msg.id}
                    sx={{ mb: 2 }}
                  >
                    <Avatar
                      sx={{
                        mr: 2,
                        bgcolor: msg.type === 'user' ? 'primary.main' : 'secondary.main',
                      }}
                    >
                      {msg.type === 'user' ? <MessageSquare size={16} /> : <Sparkles size={16} />}
                    </Avatar>
                    <Box sx={{ flex: 1 }}>
                      <Typography
                        variant='body1'
                        sx={{ fontWeight: msg.type === 'user' ? 500 : 400 }}
                      >
                        {msg.content}
                      </Typography>
                      <Typography
                        variant='body2'
                        color='text.secondary'
                        sx={{ mt: 0.5, display: 'flex', alignItems: 'center', gap: 1 }}
                      >
                        <Clock size={12} />
                        {msg.timestamp.toLocaleTimeString()}
                      </Typography>
                      {msg.sources && msg.sources.length > 0 && (
                        <Box sx={{ mt: 2 }}>
                          <Typography
                            variant='body2'
                            color='text.secondary'
                          >
                            {i18n.t('ai.knowledge_base.label.reference_source')}：
                          </Typography>
                          <Box sx={{ display: 'flex', gap: 1, flexWrap: 'wrap', mt: 1 }}>
                            {msg.sources.map((source, idx) => (
                              <Chip
                                key={idx}
                                label={`${source.title} (${Math.round(source.similarity * 100)}%)`}
                                size='small'
                                variant='outlined'
                              />
                            ))}
                          </Box>
                        </Box>
                      )}
                      {msg.confidence !== undefined && (
                        <Box sx={{ mt: 1 }}>
                          <Chip
                            label={`${i18n.t('ai.knowledge_base.label.confidence')}: ${Math.round(msg.confidence * 100)}%`}
                            size='small'
                            color={msg.confidence >= 0.8 ? 'success' : 'warning'}
                            variant='outlined'
                          />
                        </Box>
                      )}
                    </Box>
                  </ListItem>
                ))}
              </List>
            )}

            {searching && (
              <Box sx={{ display: 'flex', justifyContent: 'center', mt: 4 }}>
                <CircularProgress size={24} />
              </Box>
            )}
          </Box>

          <Divider />

          <Box sx={{ mt: 3, display: 'flex', gap: 2 }}>
            <TextField
              fullWidth
              placeholder={i18n.t('ai.knowledge_base.label.input_question')}
              value={query}
              onChange={(e) => setQuery(e.target.value)}
              onKeyDown={(e) => e.key === 'Enter' && handleSendQuery()}
              disabled={searching}
            />
            <Button
              variant='contained'
              onClick={handleSendQuery}
              disabled={searching || !query.trim()}
              startIcon={
                searching ? (
                  <RefreshCw
                    size={18}
                    className='animate-spin'
                  />
                ) : (
                  <Search size={18} />
                )
              }
            >
              {searching
                ? i18n.t('ai.knowledge_base.button.searching')
                : i18n.t('ai.knowledge_base.button.ask')}
            </Button>
          </Box>

          {chatHistory.length > 0 && !searching && (
            <Box sx={{ mt: 3 }}>
              <Typography
                variant='body2'
                color='text.secondary'
                sx={{ mb: 1 }}
              >
                {i18n.t('ai.knowledge_base.label.related_questions')}：
              </Typography>
              <Box sx={{ display: 'flex', gap: 1, flexWrap: 'wrap' }}>
                {getSampleFollowUp().map((question) => (
                  <Chip
                    key={question}
                    label={question}
                    size='small'
                    variant='outlined'
                    onClick={() => setQuery(question)}
                    sx={{ cursor: 'pointer' }}
                  />
                ))}
              </Box>
            </Box>
          )}
        </Box>
      }
    />
  );
};

export default AiKnowledgeBasePage;
