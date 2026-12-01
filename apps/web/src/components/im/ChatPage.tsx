import React, { useEffect, useMemo, useRef, useState } from 'react';
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import {
  Alert,
  Avatar,
  Box,
  CircularProgress,
  Divider,
  List,
  ListItemAvatar,
  ListItemButton,
  ListItemText,
  Paper,
  TextField,
  Typography,
} from '@mui/material';
import { useTranslation } from 'react-i18next';
import { PageContainer } from '@/components/common';
import { imApi, type ChatMessage, type ChatRoom } from '@/api/im';
import { ChatInput } from './ChatInput';

interface RoomListPayload {
  items?: ChatRoom[];
  rooms?: ChatRoom[];
}

interface MessageListPayload {
  items?: ChatMessage[];
  messages?: ChatMessage[];
}

// 后端同时返回 items / rooms（rooms 为别名，见 svc/communication/src/im_service.rs）。
// 两个都认，避免后端只调整别名就把整页打空。
export const pickRooms = (data: unknown): ChatRoom[] => {
  const payload = (data ?? {}) as RoomListPayload;
  if (Array.isArray(payload.items)) return payload.items;
  if (Array.isArray(payload.rooms)) return payload.rooms;
  return [];
};

// 后端按 created_at DESC 返回（最新在前），聊天流需要正序渲染。
export const pickMessages = (data: unknown): ChatMessage[] => {
  const payload = (data ?? {}) as MessageListPayload;
  const list = Array.isArray(payload.items)
    ? payload.items
    : Array.isArray(payload.messages)
      ? payload.messages
      : [];
  return [...list].sort((a, b) => String(a.created_at).localeCompare(String(b.created_at)));
};

const readCurrentUserId = (): string => {
  try {
    const raw = localStorage.getItem('user');
    if (!raw) return '';
    const parsed = JSON.parse(raw) as { id?: string };
    return parsed.id ?? '';
  } catch {
    return '';
  }
};

const formatTime = (iso?: string): string => {
  if (!iso) return '';
  const date = new Date(iso);
  if (Number.isNaN(date.getTime())) return '';
  return date.toLocaleTimeString(undefined, { hour: '2-digit', minute: '2-digit' });
};

export const ChatPage: React.FC = () => {
  const { t } = useTranslation('im');
  const queryClient = useQueryClient();
  const currentUserId = useMemo(readCurrentUserId, []);
  const [activeRoomId, setActiveRoomId] = useState('');
  const [keyword, setKeyword] = useState('');
  const [debouncedKeyword, setDebouncedKeyword] = useState('');
  const listRef = useRef<HTMLDivElement>(null);

  // 300ms 防抖：输入过程不逐字打后端，后端 /im/rooms/search 是 ILIKE 全表扫。
  useEffect(() => {
    const timer = setTimeout(() => setDebouncedKeyword(keyword.trim()), 300);
    return () => clearTimeout(timer);
  }, [keyword]);

  const roomsQuery = useQuery<ChatRoom[]>({
    queryKey: ['im-rooms', debouncedKeyword],
    queryFn: async () => {
      const res = debouncedKeyword
        ? await imApi.searchChatRooms(debouncedKeyword)
        : await imApi.listChatRooms();
      return pickRooms(res.data);
    },
  });

  const rooms = roomsQuery.data ?? [];

  // 默认选中第一个会话，避免右侧长时间空着。
  useEffect(() => {
    if (!activeRoomId && rooms.length > 0) setActiveRoomId(rooms[0].id);
  }, [activeRoomId, rooms]);

  const messagesQuery = useQuery<ChatMessage[]>({
    queryKey: ['im-messages', activeRoomId],
    enabled: Boolean(activeRoomId),
    // 15s 轮询：他人发来的消息目前没有推送通道，靠轮询保持可用；发消息后另有 invalidate。
    refetchInterval: 15000,
    queryFn: async () => pickMessages((await imApi.listChatMessages(activeRoomId)).data),
  });

  const messages = messagesQuery.data ?? [];

  useEffect(() => {
    const el = listRef.current;
    if (el) el.scrollTop = el.scrollHeight;
  }, [messages.length, activeRoomId]);

  const sendMutation = useMutation({
    mutationFn: async (content: string) =>
      imApi.createChatMessage({
        chat_id: activeRoomId,
        message_type: 'text',
        content,
      }),
    onSuccess: async () => {
      await queryClient.invalidateQueries({ queryKey: ['im-messages', activeRoomId] });
      await queryClient.invalidateQueries({ queryKey: ['im-rooms'] });
    },
  });

  const activeRoom = rooms.find((room) => room.id === activeRoomId);

  const handleSend = (content: string) => {
    const text = content.trim();
    if (!activeRoomId || !text) return;
    sendMutation.mutate(text);
  };

  return (
    <PageContainer
      title={t('im.chat_page.k0')}
      subtitle={t('im.chat_page.k1')}
      padding={false}
      maxWidth={false}
    >
      <Box
        sx={{
          display: 'flex',
          gap: 2,
          p: 2,
          height: 'calc(100vh - var(--topbar-height, 64px) - var(--space-12, 48px))',
          minHeight: 480,
        }}
      >
        <Paper
          variant='outlined'
          sx={{ width: 300, flexShrink: 0, display: 'flex', flexDirection: 'column', minHeight: 0 }}
        >
          <Box sx={{ px: 2, pt: 1.5 }}>
            <Typography variant='subtitle1'>{t('im.chat_page.k2')}</Typography>
            <TextField
              value={keyword}
              onChange={(e) => setKeyword(e.target.value)}
              placeholder={t('im.chat_page.k12')}
              size='small'
              fullWidth
              sx={{ mt: 1 }}
              slotProps={{ htmlInput: { 'aria-label': t('im.chat_page.k12') } }}
            />
          </Box>
          <Divider sx={{ mt: 1.5 }} />
          {roomsQuery.isLoading ? (
            <Box sx={{ display: 'flex', justifyContent: 'center', py: 4 }}>
              <CircularProgress size={20} />
            </Box>
          ) : roomsQuery.isError ? (
            <Box sx={{ p: 2 }}>
              <Alert severity='error'>{t('im.chat_page.k9')}</Alert>
            </Box>
          ) : rooms.length === 0 ? (
            <Box sx={{ p: 2 }}>
              <Typography
                variant='body2'
                color='text.secondary'
              >
                {debouncedKeyword ? t('im.chat_page.k13') : t('im.chat_page.k3')}
              </Typography>
            </Box>
          ) : (
            <List
              dense
              sx={{ flex: 1, minHeight: 0, overflowY: 'auto' }}
            >
              {rooms.map((room) => (
                <ListItemButton
                  key={room.id}
                  selected={room.id === activeRoomId}
                  onClick={() => setActiveRoomId(room.id)}
                  data-testid={`im-chat-room-${room.id}`}
                >
                  <ListItemAvatar>
                    <Avatar sx={{ width: 32, height: 32, fontSize: 14 }}>
                      {(room.name || t('im.chat_page.k4')).slice(0, 1)}
                    </Avatar>
                  </ListItemAvatar>
                  <ListItemText
                    primary={room.name || t('im.chat_page.k4')}
                    secondary={room.last_message_at ? formatTime(room.last_message_at) : undefined}
                    slotProps={{ primary: { noWrap: true } }}
                  />
                </ListItemButton>
              ))}
            </List>
          )}
        </Paper>

        <Paper
          variant='outlined'
          sx={{ flex: 1, display: 'flex', flexDirection: 'column', minWidth: 0, minHeight: 0 }}
        >
          <Box sx={{ px: 2, py: 1.5, display: 'flex', alignItems: 'baseline', gap: 1 }}>
            <Typography variant='subtitle1'>
              {activeRoom ? activeRoom.name || t('im.chat_page.k4') : t('im.chat_page.k5')}
            </Typography>
            {messages.length > 0 && (
              <Typography
                variant='caption'
                color='text.secondary'
              >
                {t('im.chat_page.k10', { count: messages.length })}
              </Typography>
            )}
          </Box>
          <Divider />
          <Box
            ref={listRef}
            data-testid='im-chat-messages'
            sx={{
              flex: 1,
              minHeight: 0,
              overflowY: 'auto',
              px: 2,
              py: 1.5,
              display: 'flex',
              flexDirection: 'column',
              gap: 1.5,
            }}
          >
            {!activeRoomId ? (
              <Typography
                variant='body2'
                color='text.secondary'
              >
                {t('im.chat_page.k5')}
              </Typography>
            ) : messagesQuery.isLoading ? (
              <Box sx={{ display: 'flex', justifyContent: 'center', py: 4 }}>
                <CircularProgress size={20} />
              </Box>
            ) : messages.length === 0 ? (
              <Typography
                variant='body2'
                color='text.secondary'
              >
                {t('im.chat_page.k6')}
              </Typography>
            ) : (
              messages.map((message) => {
                const mine = Boolean(currentUserId) && message.sender_id === currentUserId;
                return (
                  <Box
                    key={message.id}
                    data-testid={`im-chat-message-${message.id}`}
                    sx={{ alignSelf: mine ? 'flex-end' : 'flex-start', maxWidth: '72%' }}
                  >
                    <Typography
                      variant='caption'
                      color='text.secondary'
                    >
                      {message.sender_name || t('im.chat_page.k7')} ·{' '}
                      {formatTime(message.created_at)}
                    </Typography>
                    <Paper
                      variant='outlined'
                      sx={{
                        mt: 0.5,
                        px: 1.5,
                        py: 1,
                        bgcolor: mine ? 'action.selected' : 'background.paper',
                      }}
                    >
                      <Typography
                        variant='body2'
                        sx={{ whiteSpace: 'pre-wrap', wordBreak: 'break-word' }}
                      >
                        {message.content}
                      </Typography>
                    </Paper>
                  </Box>
                );
              })
            )}
          </Box>
          {sendMutation.isError && (
            <Alert
              severity='error'
              sx={{ mx: 1.5, mt: 1.5 }}
            >
              {t('im.chat_page.k11')}
            </Alert>
          )}
          {/* ChatInput 自带顶部边框与内边距，这里不再套 Divider/Box，避免双线双 padding */}
          <ChatInput
            disabled={!activeRoomId || sendMutation.isPending}
            onSendMessage={handleSend}
            placeholder={t('im.chat_page.k8')}
          />
        </Paper>
      </Box>
    </PageContainer>
  );
};

export default ChatPage;
