import { designTokens } from '@topems/tokens';
import React, { useState, useCallback } from 'react';
import styles from './AiCodeAssistantPage.module.css';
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
  Chip,
  IconButton,
  FormControl,
  InputLabel,
  Select,
  MenuItem,
  List,
  Accordion,
  AccordionSummary,
  AccordionDetails,
  useTheme,
} from '@mui/material';
import {
  Code2,
  Bug,
  Sparkles,
  RefreshCw,
  Copy,
  Download,
  PlayCircle,
  AlertTriangle,
  Info,
  Lightbulb,
  Zap,
  ChevronDown,
  FileCode,
} from 'lucide-react';
import { useTranslation } from 'react-i18next';
import { Grid } from '@/components/common';
import { AiToolPageTemplate } from '@/components/templates';
import { useNotificationStore } from '@/store';
import { aiApi } from '@/api/ai';
import { codeApi } from '@/api/ai/code';
import type { ReviewCodeResponse } from '@/api/ai/code';

type CodeTab = 'generate' | 'explain' | 'fix' | 'optimize' | 'review';

const codeTemplateKeys = [
  {
    id: '1',
    nameKey: 'ai.code_assistant.template.react_component',
    language: 'tsx',
    descKey: 'ai.code_assistant.template.react_component_desc',
  },
  {
    id: '2',
    nameKey: 'ai.code_assistant.template.api',
    language: 'typescript',
    descKey: 'ai.code_assistant.template.api_desc',
  },
  {
    id: '3',
    nameKey: 'ai.code_assistant.template.database_query',
    language: 'sql',
    descKey: 'ai.code_assistant.template.database_query_desc',
  },
  {
    id: '4',
    nameKey: 'ai.code_assistant.template.util_function',
    language: 'typescript',
    descKey: 'ai.code_assistant.template.util_function_desc',
  },
];

const sampleCode = `function calculateTotal(items) {
  let total = 0;
  for (let i = 0; i < items.length; i++) {
    total = total + items[i].price * items[i].quantity;
  }
  return total;
}`;

/** 从 axios/普通 Error 里取服务端 message，取不到就用兜底文案。 */
function extractErrorMessage(error: unknown, fallback: string): string {
  if (typeof error === 'object' && error !== null) {
    const response = (error as { response?: { data?: { message?: unknown } } }).response;
    const serverMessage = response?.data?.message;
    if (typeof serverMessage === 'string' && serverMessage.trim()) return serverMessage;
    const raw = (error as { message?: unknown }).message;
    if (typeof raw === 'string' && raw.trim()) return raw;
  }
  return fallback;
}

export const AiCodeAssistantPage: React.FC = () => {
  const theme = useTheme();
  const {} = useQuery({
    queryKey: ['ai', 'codeAssistant'],
    queryFn: async () => {
      try {
        return await aiApi.listTemplates();
      } catch {
        return {};
      }
    },
  });
  const addNotification = useNotificationStore((state) => state.addNotification);
  const { t } = useTranslation();
  const [activeTab, setActiveTab] = useState<CodeTab>('generate');
  const [prompt, setPrompt] = useState('');
  const [language, setLanguage] = useState('typescript');
  const [framework, setFramework] = useState('react');
  const [codeInput, setCodeInput] = useState(sampleCode);
  const [generating, setGenerating] = useState(false);
  const [result, setResult] = useState('');
  const [reviewResult, setReviewResult] = useState<ReviewCodeResponse | null>(null);
  const [errorMessage, setErrorMessage] = useState<string | null>(null);
  const [, setCopied] = useState(false);

  const tabConfig = [
    {
      id: 'generate' as CodeTab,
      label: t('ai.code_assistant.tab.generate'),
      icon: <Code2 size={18} />,
    },
    {
      id: 'explain' as CodeTab,
      label: t('ai.code_assistant.tab.explain'),
      icon: <Lightbulb size={18} />,
    },
    { id: 'fix' as CodeTab, label: t('ai.code_assistant.tab.fix'), icon: <Bug size={18} /> },
    {
      id: 'optimize' as CodeTab,
      label: t('ai.code_assistant.tab.optimize'),
      icon: <Zap size={18} />,
    },
    {
      id: 'review' as CodeTab,
      label: t('ai.code_assistant.tab.review'),
      icon: <FileCode size={18} />,
    },
  ];

  const failWith = useCallback(
    (message: string) => {
      setErrorMessage(message);
      addNotification({
        title: t('ai.code_assistant.message.request_failed'),
        message,
        type: 'error',
      });
    },
    [addNotification, t]
  );

  const runAction = useCallback(
    async (action: () => Promise<void>) => {
      setGenerating(true);
      setErrorMessage(null);
      try {
        await action();
      } catch (error) {
        failWith(extractErrorMessage(error, ''));
      } finally {
        setGenerating(false);
      }
    },
    [failWith]
  );

  const handleGenerate = useCallback(() => {
    if (!prompt.trim()) {
      addNotification({
        title: t('ai.code_assistant.message.notice_title'),
        message: t('ai.code_assistant.message.input_prompt'),
        type: 'warning',
      });
      return;
    }
    setResult('');
    setReviewResult(null);
    void runAction(async () => {
      const res = await codeApi.generateCode({
        prompt: prompt.trim(),
        language,
        framework,
      });
      if (!res.success || !res.data) {
        failWith(res.message || t('ai.code_assistant.message.generate_failed'));
        return;
      }
      setResult(res.data.code);
      addNotification({
        title: t('ai.code_assistant.message.generate_complete'),
        message: t('ai.code_assistant.message.code_generated'),
        type: 'success',
      });
    });
  }, [prompt, language, framework, runAction, failWith, addNotification, t]);

  const handleExplain = useCallback(() => {
    if (!codeInput.trim()) {
      addNotification({
        title: t('ai.code_assistant.message.notice_title'),
        message: t('ai.code_assistant.message.input_explain_code'),
        type: 'warning',
      });
      return;
    }
    setResult('');
    setReviewResult(null);
    void runAction(async () => {
      const res = await codeApi.explainCode({ code: codeInput, language });
      if (!res.success || !res.data) {
        failWith(res.message || t('ai.code_assistant.message.explain_failed'));
        return;
      }
      const { explanation, key_points: keyPoints } = res.data;
      const points = keyPoints.length
        ? `\n\n${t('ai.code_assistant.review.key_points_label')}\n${keyPoints
            .map((point, index) => `${index + 1}. ${point}`)
            .join('\n')}`
        : '';
      setResult(`${explanation}${points}`);
    });
  }, [codeInput, language, runAction, failWith, addNotification, t]);

  const handleFixBug = useCallback(() => {
    if (!codeInput.trim()) {
      addNotification({
        title: t('ai.code_assistant.message.notice_title'),
        message: t('ai.code_assistant.message.input_bug_code'),
        type: 'warning',
      });
      return;
    }
    setResult('');
    setReviewResult(null);
    void runAction(async () => {
      const res = await codeApi.fixCodeBug({ code: codeInput, language });
      if (!res.success || !res.data) {
        failWith(res.message || t('ai.code_assistant.message.fix_failed'));
        return;
      }
      setResult(res.data.fixed_code);
      addNotification({
        title: t('ai.code_assistant.message.fix_complete'),
        message: res.data.fixes.length
          ? res.data.fixes.join('；')
          : t('ai.code_assistant.message.code_updated'),
        type: 'success',
      });
    });
  }, [codeInput, language, runAction, failWith, addNotification, t]);

  const handleOptimize = useCallback(() => {
    if (!codeInput.trim()) {
      addNotification({
        title: t('ai.code_assistant.message.notice_title'),
        message: t('ai.code_assistant.message.input_optimize_code'),
        type: 'warning',
      });
      return;
    }
    setResult('');
    setReviewResult(null);
    void runAction(async () => {
      const res = await codeApi.optimizeCode({ code: codeInput, language });
      if (!res.success || !res.data) {
        failWith(res.message || t('ai.code_assistant.message.optimize_failed'));
        return;
      }
      setResult(res.data.optimized_code);
      addNotification({
        title: t('ai.code_assistant.message.optimize_complete'),
        message: res.data.optimizations.length
          ? res.data.optimizations.join('；')
          : t('ai.code_assistant.message.code_updated'),
        type: 'success',
      });
    });
  }, [codeInput, language, runAction, failWith, addNotification, t]);

  const handleReview = useCallback(() => {
    if (!codeInput.trim()) {
      addNotification({
        title: t('ai.code_assistant.message.notice_title'),
        message: t('ai.code_assistant.message.input_review_code'),
        type: 'warning',
      });
      return;
    }
    setResult('');
    setReviewResult(null);
    void runAction(async () => {
      const res = await codeApi.reviewCode({ code: codeInput, language });
      if (!res.success || !res.data) {
        failWith(res.message || t('ai.code_assistant.message.review_failed'));
        return;
      }
      setReviewResult(res.data);
    });
  }, [codeInput, language, runAction, failWith, addNotification, t]);

  const handleDownload = () => {
    const content =
      activeTab === 'review' && reviewResult ? JSON.stringify(reviewResult, null, 2) : result;
    if (!content) return;
    const blob = new Blob([content], { type: 'text/plain;charset=utf-8' });
    const url = URL.createObjectURL(blob);
    const link = document.createElement('a');
    link.href = url;
    link.download = `code-assistant-${activeTab}.txt`;
    link.click();
    URL.revokeObjectURL(url);
  };

  const handleCopy = (text: string) => {
    navigator.clipboard.writeText(text);
    setCopied(true);
    setTimeout(() => setCopied(false), 2000);
    addNotification({
      title: t('ai.code_assistant.message.copied_title'),
      message: t('ai.code_assistant.message.code_copied'),
      type: 'success',
    });
  };

  const getSeverityIcon = (severity: string) => {
    switch (severity) {
      case 'critical':
        return (
          <AlertTriangle
            size={16}
            style={{ color: theme.palette.error.main }}
          />
        );
      case 'warning':
        return (
          <AlertTriangle
            size={16}
            style={{ color: theme.palette.warning[700] }}
          />
        );
      default:
        return (
          <Info
            size={16}
            style={{ color: theme.palette.primary.main }}
          />
        );
    }
  };

  return (
    <AiToolPageTemplate
      title={t('ai.code_assistant.title')}
      description={t('ai.code_assistant.subtitle')}
      pageContainerProps={{
        headerProps: {
          pageIcon: <Code2 className={styles.il1} />,
          pageGradient: `linear-gradient(135deg, ${theme.palette.pink[300]} 0%, ${theme.palette.pink[500]} 100%)`,
        },
      }}
    >
      <Paper sx={{ borderRadius: 'var(--radius-lg, 12px)', overflow: 'hidden' }}>
        {/* 标签页 */}
        <Box
          sx={{
            borderBottom: 1,
            borderColor: 'divider',
            px: 2,
          }}
        >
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
        </Box>

        <Box sx={{ p: 3 }}>
          {errorMessage && (
            <Alert
              severity='error'
              sx={{ mb: 2 }}
              onClose={() => setErrorMessage(null)}
            >
              {errorMessage}
            </Alert>
          )}
          <Grid
            container
            spacing={3}
          >
            {/* 左侧：输入区域 */}
            <Grid
              item
              xs={12}
              md={6}
            >
              {/* 代码生成 - 输入 */}
              {activeTab === 'generate' && (
                <Box>
                  <Typography
                    variant='subtitle1'
                    sx={{ fontWeight: 600, mb: 2 }}
                  >
                    {t('ai.code_assistant.label.describe_requirement')}
                  </Typography>

                  <Box sx={{ display: 'flex', gap: 2, mb: 2 }}>
                    <FormControl
                      size='small'
                      sx={{ flex: 1 }}
                    >
                      <InputLabel>{t('ai.code_assistant.field.language')}</InputLabel>
                      <Select
                        value={language}
                        label={t('ai.code_assistant.field.language')}
                        onChange={(e) => setLanguage(e.target.value)}
                      >
                        <MenuItem value='typescript'>TypeScript</MenuItem>
                        <MenuItem value='javascript'>JavaScript</MenuItem>
                        <MenuItem value='python'>Python</MenuItem>
                        <MenuItem value='java'>Java</MenuItem>
                        <MenuItem value='go'>Go</MenuItem>
                        <MenuItem value='sql'>SQL</MenuItem>
                      </Select>
                    </FormControl>
                    <FormControl
                      size='small'
                      sx={{ flex: 1 }}
                    >
                      <InputLabel>{t('ai.code_assistant.field.framework')}</InputLabel>
                      <Select
                        value={framework}
                        label={t('ai.code_assistant.field.framework')}
                        onChange={(e) => setFramework(e.target.value)}
                      >
                        <MenuItem value='react'>React</MenuItem>
                        <MenuItem value='vue'>Vue</MenuItem>
                        <MenuItem value='nodejs'>Node.js</MenuItem>
                        <MenuItem value='spring'>Spring Boot</MenuItem>
                        <MenuItem value='none'>
                          {t('ai.code_assistant.option.no_framework')}
                        </MenuItem>
                      </Select>
                    </FormControl>
                  </Box>

                  <TextField
                    fullWidth
                    multiline
                    rows={8}
                    placeholder={t('ai.code_assistant.placeholder.describe_code')}
                    value={prompt}
                    onChange={(e) => setPrompt(e.target.value)}
                    sx={{ mb: 2 }}
                  />

                  <Typography
                    variant='body2'
                    color='text.secondary'
                    sx={{ mb: 1 }}
                  >
                    {t('ai.code_assistant.label.quick_template')}
                  </Typography>
                  <Box sx={{ display: 'flex', flexWrap: 'wrap', gap: 1, mb: 2 }}>
                    {codeTemplateKeys.map((tpl) => (
                      <Chip
                        key={tpl.id}
                        label={t(tpl.nameKey)}
                        size='small'
                        variant='outlined'
                        onClick={() => setPrompt(t(tpl.descKey))}
                        sx={{ cursor: 'pointer' }}
                      />
                    ))}
                  </Box>

                  <Button
                    fullWidth
                    variant='contained'
                    startIcon={
                      generating ? (
                        <RefreshCw
                          size={18}
                          className='animate-spin'
                        />
                      ) : (
                        <Sparkles size={18} />
                      )
                    }
                    onClick={handleGenerate}
                    disabled={generating || !prompt.trim()}
                  >
                    {generating
                      ? t('ai.code_assistant.status.generating')
                      : t('ai.code_assistant.action.generate_code')}
                  </Button>
                </Box>
              )}

              {/* 其他功能 - 代码输入 */}
              {['explain', 'fix', 'optimize', 'review'].includes(activeTab) && (
                <Box>
                  <Typography
                    variant='subtitle1'
                    sx={{ fontWeight: 600, mb: 2 }}
                  >
                    {activeTab === 'explain' && t('ai.code_assistant.label.input_explain')}
                    {activeTab === 'fix' && t('ai.code_assistant.label.input_fix')}
                    {activeTab === 'optimize' && t('ai.code_assistant.label.input_optimize')}
                    {activeTab === 'review' && t('ai.code_assistant.label.input_review')}
                  </Typography>
                  <TextField
                    fullWidth
                    multiline
                    rows={14}
                    value={codeInput}
                    onChange={(e) => setCodeInput(e.target.value)}
                    sx={{
                      mb: 2,
                      '& .MuiInputBase-input': {
                        fontFamily: 'monospace',
                        fontSize: designTokens.typography.fontSize.scale['0.8125rem'],
                      },
                    }}
                  />
                  <Button
                    fullWidth
                    variant='contained'
                    startIcon={
                      generating ? (
                        <RefreshCw
                          size={18}
                          className='animate-spin'
                        />
                      ) : (
                        <PlayCircle size={18} />
                      )
                    }
                    onClick={() => {
                      if (activeTab === 'explain') handleExplain();
                      if (activeTab === 'fix') handleFixBug();
                      if (activeTab === 'optimize') handleOptimize();
                      if (activeTab === 'review') handleReview();
                    }}
                    disabled={generating || !codeInput.trim()}
                  >
                    {generating
                      ? t('ai.code_assistant.status.processing')
                      : activeTab === 'explain'
                        ? t('ai.code_assistant.action.explain_code')
                        : activeTab === 'fix'
                          ? t('ai.code_assistant.action.fix_bug')
                          : activeTab === 'optimize'
                            ? t('ai.code_assistant.action.optimize_code')
                            : t('ai.code_assistant.action.start_review')}
                  </Button>
                </Box>
              )}
            </Grid>

            {/* 右侧：结果区域 */}
            <Grid
              item
              xs={12}
              md={6}
            >
              <Box
                sx={{
                  display: 'flex',
                  justifyContent: 'space-between',
                  alignItems: 'center',
                  mb: 2,
                }}
              >
                <Typography
                  variant='subtitle1'
                  sx={{ fontWeight: 600 }}
                >
                  {activeTab === 'review'
                    ? t('ai.code_assistant.label.review_result')
                    : t('ai.code_assistant.label.generate_result')}
                </Typography>
                {result && (
                  <Box sx={{ display: 'flex', gap: 1 }}>
                    <IconButton
                      size='small'
                      onClick={() => handleCopy(result)}
                      aria-label={t('ai.code_assistant.action.copy')}
                      title={t('ai.code_assistant.action.copy')}
                    >
                      <Copy size={16} />
                    </IconButton>
                    <IconButton
                      size='small'
                      aria-label={t('ai.code_assistant.action.download')}
                      title={t('ai.code_assistant.action.download')}
                      onClick={handleDownload}
                    >
                      <Download size={16} />
                    </IconButton>
                  </Box>
                )}
              </Box>

              {/* 代码审查结果（模型返回；没有结果时不摆占位分数） */}
              {activeTab === 'review' && reviewResult && (
                <Box sx={{ mb: 2 }}>
                  <Paper
                    variant='outlined'
                    sx={{
                      p: 3,
                      borderRadius: 'var(--radius-lg, 12px)',
                      mb: 2,
                      textAlign: 'center',
                    }}
                  >
                    <Typography
                      variant='h3'
                      sx={{
                        fontWeight: 700,
                        color:
                          reviewResult.score >= 80
                            ? 'success.main'
                            : reviewResult.score >= 60
                              ? 'warning.main'
                              : 'error.main',
                      }}
                    >
                      {reviewResult.score}
                    </Typography>
                    <Typography
                      variant='body2'
                      color='text.secondary'
                    >
                      {t('ai.code_assistant.review.quality_score')}
                    </Typography>
                  </Paper>

                  <Typography
                    variant='subtitle2'
                    sx={{ fontWeight: 600, mb: 1 }}
                  >
                    {t('ai.code_assistant.review.issues_found', {
                      count: reviewResult.issues.length,
                    })}
                  </Typography>
                  {reviewResult.issues.length === 0 ? (
                    <Typography
                      variant='body2'
                      color='text.secondary'
                    >
                      {t('ai.code_assistant.review.no_issues')}
                    </Typography>
                  ) : (
                    <List disablePadding>
                      {reviewResult.issues.map((issue, index) => (
                        <Accordion
                          key={`${issue.line}-${index}`}
                          disableGutters
                        >
                          <AccordionSummary expandIcon={<ChevronDown size={16} />}>
                            <Box sx={{ display: 'flex', alignItems: 'center', gap: 1 }}>
                              {getSeverityIcon(issue.severity)}
                              <Typography
                                variant='body2'
                                sx={{ fontWeight: 500 }}
                              >
                                {issue.line > 0
                                  ? `${t('ai.code_assistant.review.line_issue', { line: issue.line })}：`
                                  : ''}
                                {issue.description}
                              </Typography>
                            </Box>
                          </AccordionSummary>
                          <AccordionDetails>
                            <Typography
                              variant='body2'
                              color='text.secondary'
                            >
                              {t('ai.code_assistant.review.suggestion_label')}：{issue.suggestion}
                            </Typography>
                          </AccordionDetails>
                        </Accordion>
                      ))}
                    </List>
                  )}

                  {reviewResult.suggestions.length > 0 && (
                    <Box sx={{ mt: 2 }}>
                      <Typography
                        variant='subtitle2'
                        sx={{ fontWeight: 600, mb: 1 }}
                      >
                        {t('ai.code_assistant.review.suggestions_label')}
                      </Typography>
                      {reviewResult.suggestions.map((item) => (
                        <Typography
                          key={item}
                          variant='body2'
                          color='text.secondary'
                        >
                          • {item}
                        </Typography>
                      ))}
                    </Box>
                  )}
                </Box>
              )}

              {/* 代码/文本结果 */}
              {result && activeTab !== 'review' && (
                <Paper
                  variant='outlined'
                  sx={{
                    p: 2,
                    borderRadius: 'var(--radius-lg, 12px)',
                    maxHeight: 500,
                    overflow: 'auto',
                    bgcolor: 'var(--surface-2)',
                  }}
                >
                  <pre className={styles.il2}>{result}</pre>
                </Paper>
              )}

              {/* 空状态 */}
              {!generating && (activeTab === 'review' ? !reviewResult : !result) && (
                <Box
                  sx={{
                    height: 400,
                    display: 'flex',
                    flexDirection: 'column',
                    alignItems: 'center',
                    justifyContent: 'center',
                    border: '1px dashed',
                    borderColor: 'divider',
                    borderRadius: 'var(--radius-lg, 12px)',
                  }}
                >
                  <Code2
                    size={48}
                    style={{ color: theme.palette.text.disabled, marginBottom: 'var(--space-3)' }}
                  />
                  <Typography
                    variant='body2'
                    color='text.secondary'
                  >
                    {t('ai.code_assistant.empty.result_placeholder')}
                  </Typography>
                </Box>
              )}

              {/* 加载中 */}
              {generating && (
                <Box
                  sx={{
                    height: 400,
                    display: 'flex',
                    flexDirection: 'column',
                    alignItems: 'center',
                    justifyContent: 'center',
                    border: '1px dashed',
                    borderColor: 'divider',
                    borderRadius: 'var(--radius-lg, 12px)',
                  }}
                >
                  <RefreshCw
                    size={32}
                    className='animate-spin'
                    style={{ color: theme.palette.secondary[400], marginBottom: 'var(--space-3)' }}
                  />
                  <Typography variant='body1'>
                    {t('ai.code_assistant.status.ai_processing')}
                  </Typography>
                  <Typography
                    variant='body2'
                    color='text.secondary'
                  >
                    {t('ai.code_assistant.status.please_wait')}
                  </Typography>
                </Box>
              )}
            </Grid>
          </Grid>
        </Box>
      </Paper>
    </AiToolPageTemplate>
  );
};

export default AiCodeAssistantPage;
