import React, { useState, useCallback, useMemo } from 'react';
import styles from './AiDocumentAnalysisPage.module.css';
import { useQuery } from '@tanstack/react-query';
import {
  Alert,
  Box,
  Typography,
  Button,
  Paper,
  Tabs,
  Tab,
  TextField,
  Avatar,
  Divider,
  CircularProgress,
  List,
  ListItem,
  ListItemIcon,
  ListItemText,
  FormControl,
  InputLabel,
  Select,
  MenuItem,
  useTheme,
} from '@mui/material';
import {
  FileText,
  Languages,
  FileSearch,
  MessageSquare,
  Upload,
  Sparkles,
  Copy,
  RefreshCw,
  BookOpen,
  Lightbulb,
  Zap,
} from 'lucide-react';
import { useTranslation } from 'react-i18next';
import { AiToolPageTemplate } from '@/components/templates';
import { useNotificationStore } from '@/store';
import { designTokens } from '@/theme/tokens';
import i18n from '@/i18n';
import { aiApi, type Document } from '@/api/ai';
import { formatDate } from '@/utils/date';
import { LINE_HEIGHT } from '@topems/tokens';

type AnalysisTab = 'summary' | 'translate' | 'qa' | 'extract' | 'ocr';

type RecentDocument = {
  id: string;
  name: string;
  size: string;
  date: string;
};

type QaMessage = {
  q: string;
  a: string;
};

const formatFileSize = (bytes?: number): string => {
  if (typeof bytes !== 'number' || !Number.isFinite(bytes) || bytes < 0) return '-';
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
};

const formatDocumentDate = (value?: string): string => {
  if (!value) return '-';
  const date = new Date(value);
  return Number.isNaN(date.getTime()) ? value : formatDate(value);
};

const normalizeDocuments = (payload: unknown): Document[] => {
  if (Array.isArray(payload)) return payload as Document[];
  if (payload && typeof payload === 'object') {
    const candidate = payload as { items?: Document[]; documents?: Document[] };
    if (Array.isArray(candidate.items)) return candidate.items;
    if (Array.isArray(candidate.documents)) return candidate.documents;
  }
  return [];
};

const toRecentDocument = (doc: Document): RecentDocument => ({
  id: doc.id,
  name: doc.title || doc.filename || doc.id,
  size: formatFileSize(doc.filesize),
  date: formatDocumentDate(doc.updated_at || doc.created_at),
});

export const AiDocumentAnalysisPage: React.FC = () => {
  const theme = useTheme();
  const addNotification = useNotificationStore((state) => state.addNotification);
  const { t } = useTranslation();
  const [activeTab, setActiveTab] = useState<AnalysisTab>('summary');
  const [selectedDocument, setSelectedDocument] = useState<string>('');
  const [uploadedFile, setUploadedFile] = useState<File | null>(null);
  const [analyzing, setAnalyzing] = useState(false);
  const [analysisComplete, setAnalysisComplete] = useState(false);
  const [analysisError, setAnalysisError] = useState<string | null>(null);
  const [summary, setSummary] = useState('');
  const [keyPoints, setKeyPoints] = useState<string[]>([]);
  const [question, setQuestion] = useState('');
  const [qaLoading, setQaLoading] = useState(false);
  const [qaHistory, setQaHistory] = useState<QaMessage[]>([]);
  const [translateTarget, setTranslateTarget] = useState('en');
  const [translating, setTranslating] = useState(false);
  const [translatedText, setTranslatedText] = useState('');
  const [copied, setCopied] = useState(false);

  const documentsQuery = useQuery({
    queryKey: ['ai', 'document-analysis', 'recent-documents'],
    queryFn: async () => {
      const response = await aiApi.listDocuments({ page: 1, page_size: 10 });
      return normalizeDocuments(response.data);
    },
    retry: false,
    refetchOnWindowFocus: false,
  });

  const recentDocuments = useMemo(
    () => (documentsQuery.data ?? []).map(toRecentDocument),
    [documentsQuery.data]
  );

  const handleAnalyze = useCallback(async () => {
    if (uploadedFile) {
      addNotification({
        title: t('ai.document_analysis.message.notice'),
        message: t('ai.document_analysis.message.upload_not_connected'),
        type: 'warning',
      });
      return;
    }

    if (!selectedDocument) {
      addNotification({
        title: t('ai.document_analysis.message.notice'),
        message: t('ai.document_analysis.message.select_document'),
        type: 'warning',
      });
      return;
    }

    setAnalyzing(true);
    setAnalysisComplete(false);
    setAnalysisError(null);
    setSummary('');
    setKeyPoints([]);

    const [summaryResult, keyPointsResult] = await Promise.allSettled([
      aiApi.summarizeDocument(selectedDocument),
      aiApi.extractKeyPoints(selectedDocument),
    ]);

    const summaryText = 'value' in summaryResult ? (summaryResult.value.data?.summary ?? '') : '';
    const points = 'value' in keyPointsResult ? (keyPointsResult.value.data?.key_points ?? []) : [];

    setSummary(summaryText);
    setKeyPoints(points);
    setAnalyzing(false);

    if (!('value' in summaryResult) || !('value' in keyPointsResult)) {
      setAnalysisError(t('ai.document_analysis.message.analysis_failed'));
      addNotification({
        title: t('ai.document_analysis.message.notice'),
        message: t('ai.document_analysis.message.analysis_failed'),
        type: 'error',
      });
      if (summaryText || points.length > 0) setAnalysisComplete(true);
      return;
    }

    setAnalysisComplete(true);
  }, [selectedDocument, uploadedFile, addNotification, t]);

  const handleAskQuestion = useCallback(async () => {
    const trimmedQuestion = question.trim();
    if (!trimmedQuestion || qaLoading) return;

    if (!selectedDocument) {
      addNotification({
        title: t('ai.document_analysis.message.notice'),
        message: t('ai.document_analysis.message.select_document'),
        type: 'warning',
      });
      return;
    }

    setQaLoading(true);
    try {
      const response = await aiApi.documentQA({
        question: trimmedQuestion,
        document_ids: [selectedDocument],
        top_k: 5,
      });
      const answer = response.data?.answer;
      if (!answer) throw new Error('empty answer');
      setQaHistory((prev) => [...prev, { q: trimmedQuestion, a: answer }]);
      setQuestion('');
    } catch {
      addNotification({
        title: t('ai.document_analysis.message.notice'),
        message: t('ai.document_analysis.message.qa_failed'),
        type: 'error',
      });
    } finally {
      setQaLoading(false);
    }
  }, [question, qaLoading, selectedDocument, addNotification, t]);

  const handleCopy = (text: string) => {
    navigator.clipboard.writeText(text);
    setCopied(true);
    setTimeout(() => setCopied(false), 2000);
    addNotification({
      title: i18n.t('ai.document_analysis.message.copied'),
      message: i18n.t('ai.document_analysis.message.copied_body'),
      type: 'success',
    });
  };

  const handleTranslate = async () => {
    if (!selectedDocument) {
      addNotification({
        title: t('ai.document_analysis.message.notice'),
        message: t('ai.document_analysis.message.select_document'),
        type: 'warning',
      });
      return;
    }

    setTranslating(true);
    try {
      const response = await aiApi.translateDocument(selectedDocument, {
        target_language: translateTarget,
      });
      const content = response.data?.translated_content ?? '';
      if (!content) {
        setTranslatedText('');
        addNotification({
          title: t('ai.document_analysis.message.notice'),
          message: t('ai.document_analysis.message.translate_empty'),
          type: 'warning',
        });
        return;
      }
      setTranslatedText(content);
    } catch {
      addNotification({
        title: t('ai.document_analysis.message.notice'),
        message: t('ai.document_analysis.message.translate_failed'),
        type: 'error',
      });
    } finally {
      setTranslating(false);
    }
  };

  const tabConfig = [
    {
      id: 'summary' as AnalysisTab,
      label: i18n.t('ai.document_analysis.tab.summary'),
      icon: <FileText size={18} />,
    },
    {
      id: 'translate' as AnalysisTab,
      label: i18n.t('ai.document_analysis.tab.translate'),
      icon: <Languages size={18} />,
    },
    {
      id: 'qa' as AnalysisTab,
      label: i18n.t('ai.document_analysis.tab.qa'),
      icon: <MessageSquare size={18} />,
    },
    {
      id: 'extract' as AnalysisTab,
      label: i18n.t('ai.document_analysis.tab.extract'),
      icon: <FileSearch size={18} />,
    },
    {
      id: 'ocr' as AnalysisTab,
      label: i18n.t('ai.document_analysis.tab.ocr'),
      icon: <BookOpen size={18} />,
    },
  ];

  return (
    <AiToolPageTemplate
      title={i18n.t('ai.document_analysis.title')}
      description={i18n.t('ai.document_analysis.subtitle')}
      leftPanelWidth={3}
      pageContainerProps={{
        headerProps: {
          pageIcon: <FileText className={styles.il1} />,
          pageGradient: `linear-gradient(135deg, ${theme.palette.cyan[600]} 0%, ${theme.palette.cyan[300]} 100%)`,
        },
      }}
      leftPanel={
        <>
          <Paper sx={{ p: 3, borderRadius: 'var(--radius-lg, 12px)', mb: 3 }}>
            <Typography
              variant='subtitle1'
              sx={{ fontWeight: 600, mb: 2 }}
            >
              {i18n.t('ai.document_analysis.label.select_document')}
            </Typography>
            <Box
              sx={{
                border: '2px dashed',
                borderColor: 'divider',
                borderRadius: 'var(--radius-lg, 12px)',
                p: 3,
                textAlign: 'center',
                cursor: 'pointer',
                transition: 'all var(--duration-normal)',
                mb: 2,
                '&:hover': {
                  borderColor: 'primary.main',
                  bgcolor: 'primary.50',
                },
              }}
              onClick={() => document.getElementById('doc-upload')?.click()}
            >
              <input
                type='file'
                id='doc-upload'
                accept='.pdf,.docx,.doc,.txt'
                className={styles.il2}
                onChange={(e) => {
                  if (e.target.files?.[0]) {
                    setUploadedFile(e.target.files[0]);
                    setAnalysisComplete(false);
                  }
                }}
              />
              <Upload
                size={32}
                style={{
                  margin: `0 auto ${designTokens.spacing.sm}px`,
                  color: theme.palette.grey[400],
                }}
              />
              <Typography variant='body2'>
                {i18n.t('ai.document_analysis.label.click_upload')}
              </Typography>
              <Typography
                variant='caption'
                color='text.secondary'
              >
                {i18n.t('ai.document_analysis.label.support_format')}
              </Typography>
            </Box>

            {uploadedFile && (
              <Box
                sx={{
                  p: 2,
                  bgcolor: 'primary.50',
                  borderRadius: 'var(--radius-sm, 4px)',
                  mb: 2,
                  display: 'flex',
                  alignItems: 'center',
                  gap: 2,
                }}
              >
                <FileText
                  size={20}
                  style={{ color: theme.palette.primary.main }}
                />
                <Box sx={{ flex: 1, minWidth: 0 }}>
                  <Typography
                    variant='body2'
                    sx={{
                      fontWeight: 500,
                      overflow: 'hidden',
                      textOverflow: 'ellipsis',
                      whiteSpace: 'nowrap',
                    }}
                  >
                    {uploadedFile.name}
                  </Typography>
                  <Typography
                    variant='caption'
                    color='text.secondary'
                  >
                    {(uploadedFile.size / 1024 / 1024).toFixed(2)} MB
                  </Typography>
                </Box>
              </Box>
            )}

            {uploadedFile && (
              <Alert
                severity='info'
                sx={{ mb: 2 }}
                data-testid='ai-document-upload-not-connected'
              >
                {t('ai.document_analysis.message.upload_not_connected')}
              </Alert>
            )}

            <Button
              fullWidth
              variant='contained'
              startIcon={<Sparkles size={18} />}
              onClick={handleAnalyze}
              disabled={analyzing || !!uploadedFile || !selectedDocument}
            >
              {analyzing
                ? i18n.t('ai.document_analysis.button.analyzing')
                : i18n.t('ai.document_analysis.button.start_analysis')}
            </Button>
          </Paper>

          <Paper sx={{ p: 3, borderRadius: 'var(--radius-lg, 12px)' }}>
            <Typography
              variant='subtitle1'
              sx={{ fontWeight: 600, mb: 2 }}
            >
              {i18n.t('ai.document_analysis.label.recent_documents')}
            </Typography>
            {documentsQuery.isLoading && (
              <Box
                sx={{ display: 'flex', justifyContent: 'center', py: 3 }}
                data-testid='ai-document-list-loading'
              >
                <CircularProgress size={24} />
              </Box>
            )}

            {!documentsQuery.isLoading && documentsQuery.isError && (
              <Alert
                severity='error'
                sx={{ mb: 2 }}
                action={
                  <Button
                    color='inherit'
                    size='small'
                    onClick={() => void documentsQuery.refetch()}
                    data-testid='ai-document-list-retry'
                  >
                    {t('ai.document_analysis.button.retry')}
                  </Button>
                }
                data-testid='ai-document-list-error'
              >
                {t('ai.document_analysis.message.load_failed')}
              </Alert>
            )}

            {!documentsQuery.isLoading &&
              !documentsQuery.isError &&
              recentDocuments.length === 0 && (
                <Typography
                  variant='body2'
                  color='text.secondary'
                  sx={{ py: 2 }}
                  data-testid='ai-document-list-empty'
                >
                  {t('ai.document_analysis.label.empty_documents')}
                </Typography>
              )}

            {!documentsQuery.isLoading && !documentsQuery.isError && recentDocuments.length > 0 && (
              <List disablePadding>
                {recentDocuments.map((doc) => (
                  <ListItem
                    key={doc.id}
                    sx={{
                      px: 1,
                      mb: 1,
                      borderRadius: 'var(--radius-sm, 4px)',
                      cursor: 'pointer',
                      bgcolor: selectedDocument === doc.id ? 'primary.50' : 'transparent',
                      '&:hover': { bgcolor: 'var(--surface-2)' },
                    }}
                    onClick={() => {
                      setSelectedDocument(doc.id);
                      setUploadedFile(null);
                      setAnalysisComplete(false);
                      setAnalysisError(null);
                      setSummary('');
                      setKeyPoints([]);
                      setTranslatedText('');
                      setQaHistory([]);
                    }}
                  >
                    <ListItemIcon sx={{ minWidth: 36 }}>
                      <FileText
                        size={18}
                        style={{ color: theme.palette.error.main }}
                      />
                    </ListItemIcon>
                    <ListItemText
                      primary={
                        <Typography
                          variant='body2'
                          sx={{ fontWeight: 500 }}
                          noWrap
                        >
                          {doc.name}
                        </Typography>
                      }
                      secondary={
                        <Typography
                          variant='caption'
                          color='text.secondary'
                        >
                          {doc.size} · {doc.date}
                        </Typography>
                      }
                    />
                  </ListItem>
                ))}
              </List>
            )}
          </Paper>
        </>
      }
      tabs={
        <Tabs
          value={activeTab}
          onChange={(_, v) => setActiveTab(v)}
          sx={{ minHeight: 48 }}
        >
          {tabConfig.map((tab) => (
            <Tab
              key={tab.id}
              label={
                <Box sx={{ display: 'flex', alignItems: 'center', gap: 1 }}>
                  {tab.icon}
                  {tab.label}
                </Box>
              }
              value={tab.id}
              sx={{ minHeight: 48, textTransform: 'none' }}
            />
          ))}
        </Tabs>
      }
      rightPanel={
        <>
          {/* 分析进度 */}
          {analyzing && (
            <Box sx={{ p: 8, textAlign: 'center' }}>
              <CircularProgress
                size={48}
                sx={{ mb: 2 }}
              />
              <Typography variant='body1'>
                {t('ai.document_analysis.message.processing')}
              </Typography>
            </Box>
          )}

          {/* 初始状态 */}
          {!analyzing && !analysisComplete && (
            <Box sx={{ p: 8, textAlign: 'center' }}>
              {analysisError && (
                <Alert
                  severity='error'
                  sx={{ mb: 3, textAlign: 'left' }}
                  data-testid='ai-document-analysis-error'
                >
                  {analysisError}
                </Alert>
              )}
              <Zap
                size={64}
                style={{
                  margin: `0 auto ${designTokens.spacing.md}px`,
                  color: theme.palette.text.disabled,
                }}
              />
              <Typography
                variant='h6'
                sx={{ mb: 1 }}
              >
                {i18n.t('ai.document_analysis.message.select_to_start')}
              </Typography>
              <Typography
                variant='body2'
                color='text.secondary'
              >
                {i18n.t('ai.document_analysis.message.supported_features')}
              </Typography>
            </Box>
          )}

          {/* 分析结果 */}
          {!analyzing && analysisComplete && (
            <Box sx={{ p: 4 }}>
              {/* 文档摘要 */}
              {activeTab === 'summary' && (
                <Box>
                  <Box
                    sx={{
                      display: 'flex',
                      justifyContent: 'space-between',
                      alignItems: 'center',
                      mb: 2,
                    }}
                  >
                    <Typography
                      variant='h6'
                      sx={{ fontWeight: 600 }}
                    >
                      {i18n.t('ai.document_analysis.tab.summary')}
                    </Typography>
                    <Box sx={{ display: 'flex', gap: 1 }}>
                      <Button
                        size='small'
                        variant='outlined'
                        startIcon={<RefreshCw size={16} />}
                        onClick={handleAnalyze}
                      >
                        {i18n.t('ai.document_analysis.button.regenerate')}
                      </Button>
                      <Button
                        size='small'
                        variant='outlined'
                        startIcon={<Copy size={16} />}
                        onClick={() => handleCopy(summary)}
                        disabled={!summary}
                      >
                        {copied
                          ? i18n.t('ai.document_analysis.button.copied')
                          : i18n.t('ai.document_analysis.button.copy')}
                      </Button>
                    </Box>
                  </Box>
                  <Divider sx={{ mb: 3 }} />

                  {summary ? (
                    <Paper
                      variant='outlined'
                      sx={{ p: 3, borderRadius: 'var(--radius-lg, 12px)', mb: 3 }}
                    >
                      <Typography
                        variant='body1'
                        sx={{ lineHeight: LINE_HEIGHT.reading, whiteSpace: 'pre-wrap' }}
                      >
                        {summary}
                      </Typography>
                    </Paper>
                  ) : (
                    <Alert
                      severity='info'
                      sx={{ mb: 3 }}
                      data-testid='ai-document-summary-empty'
                    >
                      {t('ai.document_analysis.message.summary_empty')}
                    </Alert>
                  )}

                  {keyPoints.length > 0 && (
                    <>
                      <Typography
                        variant='subtitle1'
                        sx={{ fontWeight: 600, mb: 2 }}
                      >
                        {t('ai.document_analysis.label.key_points')}
                      </Typography>
                      <List disablePadding>
                        {keyPoints.map((point, index) => (
                          <ListItem
                            key={`${index}-${point}`}
                            sx={{ px: 0, py: 1, alignItems: 'flex-start' }}
                          >
                            <ListItemIcon sx={{ minWidth: 32, pt: 0.5 }}>
                              <Lightbulb
                                size={18}
                                style={{ color: theme.palette.warning[700] }}
                              />
                            </ListItemIcon>
                            <ListItemText primary={point} />
                          </ListItem>
                        ))}
                      </List>
                    </>
                  )}
                </Box>
              )}

              {/* 智能翻译 */}
              {activeTab === 'translate' && (
                <Box>
                  <Box
                    sx={{
                      display: 'flex',
                      justifyContent: 'space-between',
                      alignItems: 'center',
                      mb: 3,
                    }}
                  >
                    <Typography
                      variant='h6'
                      sx={{ fontWeight: 600 }}
                    >
                      {i18n.t('ai.document_analysis.tab.translate')}
                    </Typography>
                    <Box sx={{ display: 'flex', gap: 1, alignItems: 'center' }}>
                      <FormControl
                        size='small'
                        sx={{ width: 150 }}
                      >
                        <InputLabel id='translate-target-label'>
                          {i18n.t('ai.document_analysis.label.target_language')}
                        </InputLabel>
                        <Select
                          labelId='translate-target-label'
                          value={translateTarget}
                          label={i18n.t('ai.document_analysis.label.target_language')}
                          onChange={(e) => setTranslateTarget(e.target.value)}
                        >
                          <MenuItem value='en'>
                            {i18n.t('ai.document_analysis.language.english')}
                          </MenuItem>
                          <MenuItem value='ja'>
                            {i18n.t('ai.document_analysis.language.japanese')}
                          </MenuItem>
                          <MenuItem value='ko'>
                            {i18n.t('ai.document_analysis.language.korean')}
                          </MenuItem>
                          <MenuItem value='fr'>
                            {i18n.t('ai.document_analysis.language.french')}
                          </MenuItem>
                          <MenuItem value='de'>
                            {i18n.t('ai.document_analysis.language.german')}
                          </MenuItem>
                        </Select>
                      </FormControl>
                      <Button
                        variant='contained'
                        size='small'
                        startIcon={
                          translating ? (
                            <CircularProgress
                              size={16}
                              color='inherit'
                            />
                          ) : (
                            <Languages size={16} />
                          )
                        }
                        onClick={() => void handleTranslate()}
                        disabled={translating || !selectedDocument}
                      >
                        {t('ai.document_analysis.button.start_translate')}
                      </Button>
                    </Box>
                  </Box>
                  <Paper
                    variant='outlined'
                    sx={{ p: 3, borderRadius: 'var(--radius-lg, 12px)', minHeight: 300 }}
                  >
                    {translatedText ? (
                      <Box>
                        <Box sx={{ display: 'flex', justifyContent: 'flex-end', mb: 2 }}>
                          <Button
                            size='small'
                            startIcon={<Copy size={16} />}
                            onClick={() => handleCopy(translatedText)}
                          >
                            {i18n.t('ai.document_analysis.button.copy')}
                          </Button>
                        </Box>
                        <Typography
                          variant='body1'
                          sx={{ lineHeight: LINE_HEIGHT.reading }}
                        >
                          {translatedText}
                        </Typography>
                      </Box>
                    ) : (
                      <Box sx={{ textAlign: 'center', py: 8 }}>
                        <Languages
                          size={48}
                          style={{
                            margin: '0 auto var(--space-3)',
                            color: theme.palette.text.disabled,
                          }}
                        />
                        <Typography
                          variant='body2'
                          color='text.secondary'
                        >
                          {i18n.t('ai.document_analysis.message.select_language')}
                        </Typography>
                      </Box>
                    )}
                  </Paper>
                </Box>
              )}

              {/* 文档问答 */}
              {activeTab === 'qa' && (
                <Box>
                  <Typography
                    variant='h6'
                    sx={{ fontWeight: 600, mb: 3 }}
                  >
                    {i18n.t('ai.document_analysis.tab.qa')}
                  </Typography>

                  <Box sx={{ mb: 3 }}>
                    <TextField
                      fullWidth
                      multiline
                      rows={2}
                      placeholder={t('ai.document_analysis.placeholder.qa_input')}
                      value={question}
                      onChange={(e) => setQuestion(e.target.value)}
                      onKeyDown={(e) =>
                        e.key === 'Enter' && !e.shiftKey && void handleAskQuestion()
                      }
                      disabled={qaLoading}
                      sx={{ mb: 2 }}
                    />
                    <Box sx={{ display: 'flex', justifyContent: 'flex-end' }}>
                      <Button
                        variant='contained'
                        startIcon={
                          qaLoading ? (
                            <CircularProgress
                              size={16}
                              color='inherit'
                            />
                          ) : (
                            <MessageSquare size={16} />
                          )
                        }
                        onClick={() => void handleAskQuestion()}
                        disabled={qaLoading || !question.trim()}
                      >
                        {t('ai.document_analysis.button.ask')}
                      </Button>
                    </Box>
                  </Box>

                  <Divider sx={{ mb: 3 }} />

                  {qaHistory.length === 0 ? (
                    <Box sx={{ textAlign: 'center', py: 6 }}>
                      <MessageSquare
                        size={48}
                        style={{
                          margin: '0 auto var(--space-3)',
                          color: theme.palette.text.disabled,
                        }}
                      />
                      <Typography
                        variant='body2'
                        color='text.secondary'
                      >
                        {i18n.t('ai.document_analysis.message.empty_qa')}
                      </Typography>
                    </Box>
                  ) : (
                    <Box sx={{ display: 'flex', flexDirection: 'column', gap: 3 }}>
                      {qaHistory.map((item, index) => (
                        <React.Fragment key={index}>
                          <Box sx={{ display: 'flex', gap: 2, justifyContent: 'flex-end' }}>
                            <Paper
                              sx={{
                                p: 2,
                                maxWidth: '70%',
                                bgcolor: 'primary.main',
                                color: 'common.white',
                                borderRadius: '16px 16px 4px 16px',
                              }}
                            >
                              <Typography variant='body2'>{item.q}</Typography>
                            </Paper>
                          </Box>
                          <Box sx={{ display: 'flex', gap: 2 }}>
                            <Avatar
                              sx={{
                                width: 32,
                                height: 32,
                                bgcolor: 'primary.50',
                                color: 'primary.main',
                              }}
                            >
                              <Sparkles size={16} />
                            </Avatar>
                            <Paper
                              sx={{
                                p: 2,
                                maxWidth: '70%',
                                borderRadius: '16px 16px 16px 4px',
                              }}
                            >
                              <Typography
                                variant='body2'
                                sx={{ whiteSpace: 'pre-wrap' }}
                              >
                                {item.a}
                              </Typography>
                            </Paper>
                          </Box>
                        </React.Fragment>
                      ))}
                    </Box>
                  )}
                </Box>
              )}

              {/* 信息提取 */}
              {activeTab === 'extract' && (
                <Box>
                  <Typography
                    variant='h6'
                    sx={{ fontWeight: 600, mb: 3 }}
                  >
                    {t('ai.document_analysis.tab.extract')}
                  </Typography>
                  <Alert
                    severity='info'
                    data-testid='ai-document-extract-unavailable'
                  >
                    {t('ai.document_analysis.message.extract_unavailable')}
                  </Alert>
                </Box>
              )}

              {/* OCR识别 */}
              {activeTab === 'ocr' && (
                <Box>
                  <Typography
                    variant='h6'
                    sx={{ fontWeight: 600, mb: 3 }}
                  >
                    {t('ai.document_analysis.ocr.title')}
                  </Typography>
                  <Alert
                    severity='info'
                    data-testid='ai-document-ocr-unavailable'
                  >
                    {t('ai.document_analysis.message.ocr_unavailable')}
                  </Alert>
                </Box>
              )}
            </Box>
          )}
        </>
      }
    />
  );
};

export default AiDocumentAnalysisPage;
