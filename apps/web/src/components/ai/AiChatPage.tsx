import { designTokens } from '@topems/tokens';
import { semanticTileSx } from '@/theme/semanticTile';
import styles from './AiChatPage.module.css';
/**
 * AI 对话页面 - V4.0 标准化改造 + ChatPageTemplate 迁移
 *
 * @module pages/ai
 * @path /ai/chat
 */

import React, { useState, useRef, useEffect, useCallback } from 'react';
import { useQuery } from '@tanstack/react-query';
import { chatApi } from '@/api/ai/chat';
import {
  MessageSquare,
  Send,
  Plus,
  Copy,
  RefreshCw,
  Sparkles,
  User,
  FileText,
  Code,
  Lightbulb,
  FileCode,
  ChevronRight,
  X,
  Check,
} from 'lucide-react';
import {
  Box,
  Typography,
  IconButton,
  TextField,
  Button,
  Avatar,
  Paper,
  Chip,
  Select,
  MenuItem,
  FormControl,
  InputLabel,
  Tabs,
  Tab,
  Dialog,
  DialogTitle,
  DialogContent,
  DialogActions,
  useTheme,
  useMediaQuery,
} from '@mui/material';

import { useTranslation } from 'react-i18next';

import { ChatPageTemplate } from '@/components/templates';
import { EmptyState } from '@/components';
import { AI_PATHS } from '@/module-configs/ai/config';
import { useNotificationStore } from '@/store';
import i18n from '@/i18n';

interface Message {
  id: string;
  role: 'user' | 'assistant';
  content: string;
  timestamp: Date;
  type?: 'text' | 'code' | 'summary' | 'qa' | 'general';
}

interface ChatSession {
  id: string;
  title: string;
  messages: Message[];
  timestamp: Date;
  type: 'qa' | 'summary' | 'code' | 'general';
}

const quickPrompts = [
  { id: '1', label: 'quick_prompt.analyze', icon: <Lightbulb size={16} />, category: 'qa' },
  { id: '2', label: 'quick_prompt.summarize', icon: <FileText size={16} />, category: 'summary' },
  { id: '3', label: 'quick_prompt.generate_code', icon: <Code size={16} />, category: 'code' },
  { id: '4', label: 'quick_prompt.explain_code', icon: <FileCode size={16} />, category: 'code' },
];

interface AiConversationRow {
  id: string;
  title: string;
  created_at?: string | null;
  updated_at?: string | null;
}

const toSession = (c: AiConversationRow): ChatSession => ({
  id: c.id,
  title: c.title,
  messages: [],
  timestamp: new Date(c.updated_at ?? c.created_at ?? Date.now()),
  type: 'qa',
});

const getTypeIcon = (type: ChatSession['type']) => {
  const icons = {
    qa: <Lightbulb size={16} />,
    summary: <FileText size={16} />,
    code: <Code size={16} />,
    general: <MessageSquare size={16} />,
  };
  return icons[type];
};

const getTypeLabel = (type: Message['type']) => {
  const labels: Record<string, string> = {
    qa: 'qa',
    summary: 'summary',
    code: 'code',
    general: 'general',
    text: 'text',
  };
  return labels[type || 'text'];
};

export const AiChatPage: React.FC = () => {
  const addNotification = useNotificationStore((state) => state.addNotification);
  const { t } = useTranslation();
  const theme = useTheme();
  const isDesktop = useMediaQuery(theme.breakpoints.up('md'));
  const [messages, setMessages] = useState<Message[]>([]);
  const [inputValue, setInputValue] = useState('');
  const [selectedModel, setSelectedModel] = useState('gpt-4');
  const [isTyping, setIsTyping] = useState(false);
  const [activeTab, setActiveTab] = useState<'qa' | 'summary' | 'code' | 'general'>('qa');
  const [sessions, setSessions] = useState<ChatSession[]>([]);
  const [selectedSessionId, setSelectedSessionId] = useState('');
  const [showSidebar, setShowSidebar] = useState(true);
  const [copiedId, setCopiedId] = useState<string | null>(null);
  const [docFile, setDocFile] = useState<File | null>(null);
  const [docUploadDialog, setDocUploadDialog] = useState(false);
  const [codeLanguage, setCodeLanguage] = useState('typescript');
  const messagesEndRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    messagesEndRef.current?.scrollIntoView({ behavior: 'smooth' });
  }, [messages]);

  const { data: conversations, isLoading } = useQuery<AiConversationRow[]>({
    queryKey: ['ai-conversations'],
    queryFn: async () => {
      const res = await chatApi.listConversations();
      const arr = res.data as unknown;
      return Array.isArray(arr)
        ? (arr as AiConversationRow[])
        : ((arr as { data?: AiConversationRow[] }).data ?? []);
    },
  });

  useEffect(() => {
    if (conversations && conversations.length > 0) {
      setSessions(conversations.map(toSession));
      setSelectedSessionId((prev) => prev || conversations[0].id);
    }
  }, [conversations]);

  const handleSend = useCallback(async () => {
    if (!inputValue.trim()) return;

    const userMessage: Message = {
      id: String(Date.now()),
      role: 'user',
      content: inputValue,
      timestamp: new Date(),
      type: activeTab,
    };
    setMessages((prev) => [...prev, userMessage]);
    setInputValue('');
    setIsTyping(true);

    try {
      // 后端/代理无响应时不能让“正在输入”永久卡住：30s 超时兜底
      const timeout = new Promise<never>((_, reject) => {
        setTimeout(() => reject(new Error('AI chat request timeout')), 30_000);
      });
      const res = await Promise.race([chatApi.chat({ query: userMessage.content }), timeout]);
      const answer =
        (res as { data?: { answer?: string } }).data?.answer ?? i18n.t('ai.chat.response.default');
      const assistantMessage: Message = {
        id: String(Date.now() + 1),
        role: 'assistant',
        content: answer,
        timestamp: new Date(),
        type: activeTab,
      };
      setMessages((prev) => [...prev, assistantMessage]);
      addNotification({
        title: i18n.t('ai.chat.message.sent_title'),
        message: i18n.t('ai.chat.message.ai_replied'),
        type: 'success',
      });
    } catch {
      addNotification({
        title: i18n.t('ai.chat.message.sent_title'),
        message: i18n.t('ai.chat.message.reply_failed'),
        type: 'error',
      });
    } finally {
      setIsTyping(false);
    }
  }, [inputValue, activeTab, addNotification]);

  const handleKeyPress = (e: React.KeyboardEvent) => {
    if (e.nativeEvent.isComposing) return;
    if (e.key === 'Enter' && !e.shiftKey) {
      e.preventDefault();
      handleSend();
    }
  };

  const handleCopy = (content: string, id: string) => {
    navigator.clipboard.writeText(content);
    setCopiedId(id);
    setTimeout(() => setCopiedId(null), 2000);
    addNotification({
      title: i18n.t('ai.chat.message.copy_success_title'),
      message: i18n.t('ai.chat.message.copy_success_body'),
      type: 'success',
    });
  };

  const handleNewChat = async () => {
    try {
      const res = await chatApi.createConversation();
      const created = res.data;
      const newSession: ChatSession = {
        id: created?.id ?? String(Date.now()),
        title: created?.title ?? i18n.t('ai.chat.session.new_title'),
        messages: [],
        timestamp: new Date(created?.created_at ?? Date.now()),
        type: activeTab,
      };
      setSessions((prev) => [newSession, ...prev]);
      setSelectedSessionId(newSession.id);
      setMessages([]);
      addNotification({
        title: i18n.t('ai.chat.message.new_session_title'),
        message: i18n.t('ai.chat.message.session_created'),
        type: 'info',
      });
    } catch {
      addNotification({
        title: i18n.t('ai.chat.message.new_session_title'),
        message: i18n.t('ai.chat.message.session_created'),
        type: 'error',
      });
    }
  };

  const handleSelectSession = (sessionId: string) => {
    setSelectedSessionId(sessionId);
    const session = sessions.find((s) => s.id === sessionId);
    if (session) {
      setMessages(session.messages);
    }
  };

  const handleDeleteSession = (sessionId: string) => {
    chatApi.deleteConversation(sessionId).catch(() => {
      addNotification({
        title: i18n.t('ai.chat.message.delete_session_title'),
        message: i18n.t('ai.chat.message.reply_failed'),
        type: 'error',
      });
    });
    setSessions((prev) => prev.filter((s) => s.id !== sessionId));
    if (selectedSessionId === sessionId) {
      const remaining = sessions.filter((s) => s.id !== sessionId);
      if (remaining.length > 0) {
        setSelectedSessionId(remaining[0].id);
        setMessages(remaining[0].messages);
      } else {
        setMessages([]);
      }
    }
    addNotification({
      title: i18n.t('ai.chat.message.delete_session_title'),
      message: i18n.t('ai.chat.message.session_deleted'),
      type: 'info',
    });
  };

  const handleQuickPrompt = (prompt: (typeof quickPrompts)[0]) => {
    setInputValue(t(`ai.chat.${prompt.label}`));
    setActiveTab(prompt.category as typeof activeTab);
  };

  const handleFileUpload = (e: React.ChangeEvent<HTMLInputElement>) => {
    const file = e.target.files?.[0];
    if (file) {
      setDocFile(file);
      addNotification({
        title: i18n.t('ai.chat.message.file_upload_title'),
        message: i18n.t('ai.chat.dialog.file_selected', { name: file.name }),
        type: 'info',
      });
    }
  };

  const handleStartSummary = () => {
    if (!docFile) return;
    setDocUploadDialog(false);
    setActiveTab('summary');
    setInputValue(i18n.t('ai.chat.message.summary_prompt'));
    addNotification({
      title: i18n.t('ai.chat.message.start_summary_title'),
      message: i18n.t('ai.chat.message.analyzing_document'),
      type: 'info',
    });
  };

  const formatTime = (date: Date) => {
    const now = new Date();
    const diff = now.getTime() - date.getTime();
    const minutes = Math.floor(diff / 60000);
    const hours = Math.floor(diff / 3600000);
    const days = Math.floor(diff / 86400000);

    if (minutes < 1) return i18n.t('ai.chat.time.just_now');
    if (minutes < 60) return i18n.t('ai.chat.time.minutes_ago', { count: minutes });
    if (hours < 24) return i18n.t('ai.chat.time.hours_ago', { count: hours });
    if (days < 7) return i18n.t('ai.chat.time.days_ago', { count: days });
    return date.toLocaleDateString();
  };

  const selectedSession = sessions.find((s) => s.id === selectedSessionId);

  // 桌面端始终显示侧边栏；移动端由 showSidebar 控制
  const isSidebarVisible = isDesktop || showSidebar;

  const sidebarContent = (
    <>
      <Box sx={{ p: 2, borderBottom: 1, borderColor: 'divider' }}>
        <Button
          fullWidth
          variant='contained'
          startIcon={<Plus size={16} />}
          onClick={handleNewChat}
        >
          {i18n.t('ai.chat.action.new_chat')}
        </Button>
      </Box>

      <Box sx={{ p: 1.5, borderBottom: 1, borderColor: 'divider' }}>
        <Typography
          variant='caption'
          color='text.secondary'
          sx={{ mb: 1, display: 'block' }}
        >
          {i18n.t('ai.chat.sidebar.mode')}
        </Typography>
        <Box sx={{ display: 'flex', flexWrap: 'wrap', gap: 0.5 }}>
          {[
            { id: 'qa', label: i18n.t('ai.chat.mode.qa'), icon: <Lightbulb size={14} /> },
            {
              id: 'summary',
              label: i18n.t('ai.chat.mode.summary'),
              icon: <FileText size={14} />,
            },
            { id: 'code', label: i18n.t('ai.chat.mode.code'), icon: <Code size={14} /> },
            {
              id: 'general',
              label: i18n.t('ai.chat.mode.general'),
              icon: <MessageSquare size={14} />,
            },
          ].map((tab) => (
            <Chip
              key={tab.id}
              icon={tab.icon}
              label={tab.label}
              size='small'
              variant={activeTab === tab.id ? 'filled' : 'outlined'}
              color={activeTab === tab.id ? 'primary' : 'default'}
              onClick={() => setActiveTab(tab.id as typeof activeTab)}
              sx={{ fontSize: 11 }}
            />
          ))}
        </Box>
      </Box>

      <Box sx={{ flex: 1, overflow: 'auto' }}>
        {!isLoading && sessions.length === 0 && (
          <EmptyState
            compact
            icon={<MessageSquare size={28} />}
            title={i18n.t('ai.chat.empty.sessions_title')}
            description={i18n.t('ai.chat.empty.sessions_desc')}
          />
        )}
        {sessions.map((session) => (
          <Paper
            key={session.id}
            sx={{
              p: 1.5,
              m: 1,
              cursor: 'pointer',
              borderRadius: 'var(--radius-sm, 4px)',
              border: 1,
              borderColor: selectedSessionId === session.id ? 'primary.main' : 'transparent',
              bgcolor: selectedSessionId === session.id ? 'primary.50' : 'transparent',
              '&:hover': { bgcolor: 'action.hover' },
            }}
            onClick={() => handleSelectSession(session.id)}
          >
            <Box sx={{ display: 'flex', alignItems: 'center', gap: 1, mb: 0.5 }}>
              <Box
                sx={{
                  width: 24,
                  height: 24,
                  borderRadius: 'var(--radius-xs, 2px)',
                  display: 'flex',
                  alignItems: 'center',
                  justifyContent: 'center',
                  ...semanticTileSx('primary', 0.14),
                }}
              >
                {getTypeIcon(session.type)}
              </Box>
              <Typography
                variant='body2'
                sx={{
                  flex: 1,
                  fontWeight: 500,
                  textOverflow: 'ellipsis',
                  overflow: 'hidden',
                  whiteSpace: 'nowrap',
                }}
              >
                {session.title}
              </Typography>
              <IconButton
                size='small'
                onClick={(e) => {
                  e.stopPropagation();
                  handleDeleteSession(session.id);
                }}
                sx={{ p: 0.5 }}
                aria-label={i18n.t('ai.ai_chat_page.k5')}
              >
                <X size={14} />
              </IconButton>
            </Box>
            <Box sx={{ display: 'flex', alignItems: 'center', gap: 1 }}>
              <Chip
                label={t(`ai.chat.type.${getTypeLabel(session.type)}`)}
                size='small'
                sx={{ fontSize: 10 }}
              />
              <Typography
                variant='caption'
                color='text.secondary'
              >
                {formatTime(session.timestamp)}
              </Typography>
            </Box>
          </Paper>
        ))}
      </Box>

      <Box sx={{ p: 2, borderTop: 1, borderColor: 'divider' }}>
        <Typography
          variant='caption'
          color='text.secondary'
          sx={{ mb: 1, display: 'block' }}
        >
          {i18n.t('ai.chat.sidebar.quick_prompts')}
        </Typography>
        <Box sx={{ display: 'flex', flexWrap: 'wrap', gap: 0.5 }}>
          {quickPrompts.map((prompt) => (
            <Chip
              key={prompt.id}
              icon={prompt.icon}
              label={t(`ai.chat.${prompt.label}`)}
              size='small'
              variant='outlined'
              onClick={() => handleQuickPrompt(prompt)}
              sx={{ fontSize: 11 }}
            />
          ))}
        </Box>
      </Box>
    </>
  );

  const headerContent = (
    <Box
      sx={{
        p: 2,
        display: 'flex',
        alignItems: 'center',
        justifyContent: 'space-between',
      }}
    >
      <Box sx={{ display: 'flex', alignItems: 'center', gap: 1 }}>
        <IconButton
          size='small'
          onClick={() => setShowSidebar(!showSidebar)}
          sx={{ display: { md: 'none' } }}
          aria-label={i18n.t('ai.ai_chat_page.k6')}
        >
          <ChevronRight size={20} />
        </IconButton>
        <Sparkles
          size={20}
          color='primary.main'
        />
        <Typography variant='h6'>
          {selectedSession?.title || i18n.t('ai.chat.title.default')}
        </Typography>
        {selectedSession && (
          <Chip
            label={t(`ai.chat.type.${getTypeLabel(selectedSession.type)}`)}
            size='small'
            color='primary'
          />
        )}
      </Box>
      <Box sx={{ display: 'flex', alignItems: 'center', gap: 1 }}>
        <FormControl
          size='small'
          sx={{ minWidth: 150 }}
        >
          <InputLabel>{i18n.t('ai.chat.field.model')}</InputLabel>
          <Select
            value={selectedModel}
            label={i18n.t('ai.chat.field.model')}
            onChange={(e) => setSelectedModel(e.target.value)}
          >
            <MenuItem value='gpt-4'>GPT-4</MenuItem>
            <MenuItem value='gpt-3.5'>GPT-3.5</MenuItem>
            <MenuItem value='claude'>Claude</MenuItem>
            <MenuItem value='ERNIE'>{i18n.t('ai.chat.model.ernie')}</MenuItem>
          </Select>
        </FormControl>
        <IconButton
          onClick={handleNewChat}
          aria-label={i18n.t('ai.chat.action.new_chat')}
        >
          <RefreshCw size={20} />
        </IconButton>
      </Box>
    </Box>
  );

  const modeTabsContent = (
    <Box sx={{ px: 2, py: 1, borderBottom: 1, borderColor: 'divider', display: { md: 'none' } }}>
      <Tabs
        value={activeTab}
        onChange={(_, v) => setActiveTab(v)}
        variant='scrollable'
        scrollButtons='auto'
        sx={{
          minHeight: 36,
          '& .MuiTab-root': {
            minHeight: 36,
            fontSize: designTokens.typography.fontSize.scale['0.75rem'],
          },
        }}
      >
        <Tab
          label={i18n.t('ai.chat.mode.qa')}
          value='qa'
        />
        <Tab
          label={i18n.t('ai.chat.mode.summary')}
          value='summary'
        />
        <Tab
          label={i18n.t('ai.chat.mode.code')}
          value='code'
        />
        <Tab
          label={i18n.t('ai.chat.mode.general')}
          value='general'
        />
      </Tabs>
    </Box>
  );

  const messagesContent = (
    <>
      {messages.map((msg) => (
        <Box
          key={msg.id}
          sx={{ display: 'flex', gap: 2, mb: 3, alignItems: 'flex-start' }}
        >
          <Avatar sx={{ bgcolor: msg.role === 'user' ? 'primary.main' : 'secondary.main' }}>
            {msg.role === 'user' ? <User size={20} /> : <Sparkles size={20} />}
          </Avatar>
          <Box sx={{ flex: 1 }}>
            <Box sx={{ display: 'flex', alignItems: 'center', gap: 1, mb: 0.5 }}>
              <Typography
                variant='body2'
                sx={{ fontWeight: 500 }}
              >
                {msg.role === 'user'
                  ? i18n.t('ai.chat.role.user')
                  : i18n.t('ai.chat.role.assistant')}
              </Typography>
              <Typography
                variant='caption'
                color='text.secondary'
              >
                {msg.timestamp.toLocaleTimeString()}
              </Typography>
              {msg.type && (
                <Chip
                  label={t(`ai.chat.type.${getTypeLabel(msg.type)}`)}
                  size='small'
                  variant='outlined'
                  sx={{ fontSize: 10 }}
                />
              )}
              <IconButton
                size='small'
                onClick={() => handleCopy(msg.content, msg.id)}
                aria-label={i18n.t('ai.chat.action.copy_message')}
              >
                {copiedId === msg.id ? (
                  <Check
                    size={14}
                    color='success'
                  />
                ) : (
                  <Copy size={14} />
                )}
              </IconButton>
            </Box>
            <Paper
              sx={{
                p: 2,
                bgcolor: msg.role === 'user' ? 'action.selected' : 'background.paper',
                color: 'text.primary',
              }}
            >
              {msg.content.includes('```') ? (
                <Box
                  sx={{
                    fontFamily: 'monospace',
                    fontSize: designTokens.typography.fontSize.scale['0.875rem'],
                  }}
                >
                  {msg.content.split('```').map((part, i) =>
                    i % 2 === 1 ? (
                      <Box
                        key={i}
                        sx={{
                          bg: 'grey.900',
                          color: 'common.white',
                          p: 2,
                          borderRadius: 'var(--radius-sm, 4px)',
                          fontFamily: 'monospace',
                        }}
                      >
                        <pre className={styles.il1}>{part}</pre>
                      </Box>
                    ) : (
                      <Typography
                        key={i}
                        variant='body2'
                        sx={{ whiteSpace: 'pre-wrap' }}
                      >
                        {part}
                      </Typography>
                    )
                  )}
                </Box>
              ) : (
                <Typography
                  variant='body2'
                  sx={{ whiteSpace: 'pre-wrap' }}
                >
                  {msg.content}
                </Typography>
              )}
            </Paper>
          </Box>
        </Box>
      ))}
      {isTyping && (
        <Box sx={{ display: 'flex', gap: 2, mb: 3 }}>
          <Avatar sx={{ bgcolor: 'secondary.main' }}>
            <Sparkles size={20} />
          </Avatar>
          <Paper sx={{ p: 2 }}>
            <Typography
              variant='body2'
              color='text.secondary'
            >
              {i18n.t('ai.chat.status.typing')}
            </Typography>
          </Paper>
        </Box>
      )}
      {messages.length === 0 && (
        <Box sx={{ textAlign: 'center', py: 12 }}>
          <Sparkles
            size={48}
            style={{ margin: `0 auto ${designTokens.spacing.md}px`, color: 'var(--text-tertiary)' }}
          />
          <Typography
            variant='h6'
            sx={{ mb: 2 }}
          >
            {i18n.t('ai.chat.empty.start_title')}
          </Typography>
          <Typography
            variant='body2'
            color='text.secondary'
          >
            {i18n.t('ai.chat.empty.start_subtitle')}
          </Typography>
        </Box>
      )}
      <div ref={messagesEndRef} />
    </>
  );

  const inputContent = (
    <>
      {activeTab === 'code' && (
        <Box sx={{ mb: 2 }}>
          <FormControl
            size='small'
            sx={{ width: 200 }}
          >
            <InputLabel>{i18n.t('ai.chat.field.code_language')}</InputLabel>
            <Select
              value={codeLanguage}
              label={i18n.t('ai.chat.field.code_language')}
              onChange={(e) => setCodeLanguage(e.target.value)}
            >
              <MenuItem value='typescript'>TypeScript</MenuItem>
              <MenuItem value='javascript'>JavaScript</MenuItem>
              <MenuItem value='python'>Python</MenuItem>
              <MenuItem value='java'>Java</MenuItem>
              <MenuItem value='sql'>SQL</MenuItem>
              <MenuItem value='go'>Go</MenuItem>
            </Select>
          </FormControl>
        </Box>
      )}

      <Box sx={{ display: 'flex', gap: 1, alignItems: 'flex-end' }}>
        <Box sx={{ display: 'flex', flexDirection: 'column', gap: 1 }}>
          {activeTab === 'summary' && (
            <Button
              size='small'
              variant='outlined'
              startIcon={<FileText size={16} />}
              onClick={() => setDocUploadDialog(true)}
            >
              {i18n.t('ai.chat.action.upload_document')}
            </Button>
          )}
        </Box>
        <TextField
          fullWidth
          multiline
          maxRows={4}
          placeholder={
            activeTab === 'qa'
              ? i18n.t('ai.chat.placeholder.qa')
              : activeTab === 'summary'
                ? i18n.t('ai.chat.placeholder.summary')
                : activeTab === 'code'
                  ? i18n.t('ai.chat.placeholder.code')
                  : i18n.t('ai.chat.placeholder.general')
          }
          value={inputValue}
          onChange={(e) => setInputValue(e.target.value)}
          onKeyDown={handleKeyPress}
          size='small'
        />
        <Button
          variant='contained'
          onClick={handleSend}
          disabled={!inputValue.trim() || isTyping}
        >
          <Send size={20} />
        </Button>
      </Box>
      <Typography
        variant='caption'
        color='text.secondary'
        sx={{ mt: 1, display: 'block' }}
      >
        {i18n.t('ai.chat.disclaimer_bottom')}
      </Typography>
    </>
  );

  return (
    <>
      <ChatPageTemplate
        pageContainerProps={{
          headerProps: {
            pageIcon: <MessageSquare size={20} />,
            backButton: { href: AI_PATHS.dashboard },
          },
        }}
        sidebar={isSidebarVisible ? sidebarContent : null}
        header={
          <>
            {headerContent}
            {modeTabsContent}
          </>
        }
        messages={messagesContent}
        input={inputContent}
      />

      {/* 文档上传对话框 */}
      <Dialog
        open={docUploadDialog}
        onClose={() => setDocUploadDialog(false)}
        maxWidth='sm'
        fullWidth
      >
        <DialogTitle>{i18n.t('ai.chat.dialog.upload_title')}</DialogTitle>
        <DialogContent>
          <Box sx={{ mt: 2 }}>
            <input
              type='file'
              accept='.txt,.md,.docx,.pdf'
              onChange={handleFileUpload}
              className={styles.il2}
              id='doc-upload'
            />
            <Button
              variant='outlined'
              fullWidth
              component='label'
              htmlFor='doc-upload'
              sx={{ py: 4 }}
            >
              <FileText size={24} />
              <Typography sx={{ ml: 2 }}>
                {docFile
                  ? i18n.t('ai.chat.dialog.file_selected', { name: docFile.name })
                  : i18n.t('ai.chat.dialog.click_to_select')}
              </Typography>
            </Button>
            <Typography
              variant='caption'
              color='text.secondary'
              sx={{ mt: 2, display: 'block' }}
            >
              {i18n.t('ai.chat.dialog.supported_formats')}
            </Typography>
          </Box>
        </DialogContent>
        <DialogActions>
          <Button onClick={() => setDocUploadDialog(false)}>
            {i18n.t('ai.chat.action.cancel')}
          </Button>
          <Button
            variant='contained'
            onClick={handleStartSummary}
            disabled={!docFile}
          >
            {i18n.t('ai.chat.action.start_summary')}
          </Button>
        </DialogActions>
      </Dialog>
    </>
  );
};

export default AiChatPage;
