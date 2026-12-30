import { designTokens } from '@topems/tokens';
import React, { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import {
  Alert,
  Avatar,
  Box,
  Button,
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
import { MapPin } from 'lucide-react';
import { useTranslation } from 'react-i18next';
import { PageContainer } from '@/components/common';
import { imApi, type ChatMessage, type ChatRoom, type LocationMessage } from '@/api/im';
import { useImWebSocket, type ImWsMessage } from '@/hooks/useImWebSocket';
import { ChatInput } from './ChatInput';
import LocationMessageDialog from './LocationMessageDialog';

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

// WS 出站帧（契约 §4.3）归一化为 ChatMessage：复用与列表一致的字段口径，
// room_id → chat_id；未读状态一期无后端字段，默认 false。
const frameToChatMessage = (frame: ImWsMessage): ChatMessage => ({
  id: frame.id,
  chat_id: frame.room_id,
  sender_id: frame.sender_id ?? '',
  sender_name: frame.sender_name ?? '',
  message_type: frame.message_type,
  content: frame.content,
  created_at: frame.created_at,
  is_read: false,
});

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
  const [locationOpen, setLocationOpen] = useState(false);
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

  // 最新活跃房间 id 供 WS 回调读取，避免闭包持有旧值。
  const activeRoomRef = useRef(activeRoomId);
  activeRoomRef.current = activeRoomId;

  // 按消息 id 幂等合并进当前房间列表缓存；重复帧（含自己发出消息的回环帧）不重复插入。
  const mergeIntoMessages = useCallback(
    (roomId: string, msg: ChatMessage) => {
      queryClient.setQueryData<ChatMessage[]>(['im-messages', roomId], (prev) => {
        const list = prev ?? [];
        if (list.some((x) => x.id === msg.id)) return list;
        return [...list, msg].sort((a, b) =>
          String(a.created_at).localeCompare(String(b.created_at))
        );
      });
    },
    [queryClient]
  );

  const handleImMessage = useCallback(
    (frame: ImWsMessage) => {
      const roomId = frame.room_id;
      if (roomId !== activeRoomRef.current) {
        // 非当前房间：刷新房间列表最新消息/排序；未读数增量留二期。
        void queryClient.invalidateQueries({ queryKey: ['im-rooms'] });
        return;
      }
      // op=read 为已读回执，一期不产生气泡；未读数增量留二期。
      if (frame.op === 'read') return;
      mergeIntoMessages(roomId, frameToChatMessage(frame));
    },
    [queryClient, mergeIntoMessages]
  );

  const { isConnected, subscribeRoom, leaveRoom } = useImWebSocket({
    onMessage: handleImMessage,
    onOpen: () => {
      // 连接/重连恢复后补偿拉取当前房间基线，补齐断连窗口漏掉的消息。
      if (activeRoomRef.current) {
        void queryClient.invalidateQueries({ queryKey: ['im-messages', activeRoomRef.current] });
      }
    },
  });

  // 进入/切换活跃房间：订阅对应房间频道；切房退订旧房间，卸载时退订当前房间。
  useEffect(() => {
    if (!activeRoomId) return;
    subscribeRoom(activeRoomId);
    return () => leaveRoom();
  }, [activeRoomId, subscribeRoom, leaveRoom]);

  // 进入/切换房间后上报已读（fire-and-forget，失败不阻塞消息流）；后端回写
  // last_read_at 并广播 op=read 事件，同房间其他成员据此刷新已读/未读。
  useEffect(() => {
    if (!activeRoomId) return;
    imApi.markChatRoomRead(activeRoomId).catch(() => {});
  }, [activeRoomId]);

  const messagesQuery = useQuery<ChatMessage[]>({
    queryKey: ['im-messages', activeRoomId],
    enabled: Boolean(activeRoomId),
    // WS 在线时不靠轮询（增量由 im_message 帧合并）；断连期间回退 15s 低频拉取兜底。
    refetchInterval: isConnected ? false : 15000,
    queryFn: async () => pickMessages((await imApi.listChatMessages(activeRoomId)).data),
  });

  const messages = messagesQuery.data ?? [];

  const locationQuery = useQuery<LocationMessage[]>({
    queryKey: ['im-location-messages', activeRoomId],
    enabled: Boolean(activeRoomId),
    queryFn: async () => {
      const payload = ((await imApi.listLocationMessages(activeRoomId)).data ?? {}) as {
        items?: LocationMessage[];
      };
      return Array.isArray(payload.items) ? payload.items : [];
    },
  });

  const locationMessages = locationQuery.data ?? [];

  // 文字消息与位置消息按 created_at 混排：位置消息落在独立表（core_location_messages），
  // 不并进聊天流的话，用户发完就只能在别处找。
  type TimelineItem =
    | { kind: 'text'; at: string; message: ChatMessage }
    | { kind: 'location'; at: string; message: LocationMessage };
  const timeline = useMemo<TimelineItem[]>(() => {
    const items: TimelineItem[] = [
      ...messages.map((m) => ({ kind: 'text' as const, at: String(m.created_at), message: m })),
      ...locationMessages.map((m) => ({
        kind: 'location' as const,
        at: String(m.created_at),
        message: m,
      })),
    ];
    return items.sort((a, b) => a.at.localeCompare(b.at));
  }, [messages, locationMessages]);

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
                    <Avatar
                      sx={{ width: 32, height: 32, fontSize: designTokens.typography.fontSize.sm }}
                    >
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
          <Box sx={{ px: 2, py: 1.5, display: 'flex', alignItems: 'center', gap: 1 }}>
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
            <Button
              size='small'
              startIcon={<MapPin size={14} />}
              disabled={!activeRoomId}
              onClick={() => setLocationOpen(true)}
              sx={{ ml: 'auto' }}
            >
              {t('im.location_page.k17')}
            </Button>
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
            ) : timeline.length === 0 ? (
              <Typography
                variant='body2'
                color='text.secondary'
              >
                {t('im.chat_page.k6')}
              </Typography>
            ) : (
              timeline.map((item) => {
                if (item.kind === 'location') {
                  const loc = item.message;
                  const mineLoc = Boolean(currentUserId) && loc.sender_id === currentUserId;
                  const lat = Number(loc.coordinates?.lat);
                  const lng = Number(loc.coordinates?.lng);
                  const mapUrl =
                    Number.isFinite(lat) && Number.isFinite(lng)
                      ? `https://www.openstreetmap.org/?mlat=${lat}&mlon=${lng}#map=16/${lat}/${lng}`
                      : undefined;
                  return (
                    <Box
                      key={`loc-${loc.id}`}
                      data-testid={`im-chat-location-${loc.id}`}
                      sx={{ alignSelf: mineLoc ? 'flex-end' : 'flex-start', maxWidth: '72%' }}
                    >
                      <Typography
                        variant='caption'
                        color='text.secondary'
                      >
                        {loc.sender_name || t('im.chat_page.k7')} · {formatTime(loc.created_at)}
                      </Typography>
                      <Paper
                        variant='outlined'
                        sx={{
                          mt: 0.5,
                          px: 1.5,
                          py: 1,
                          bgcolor: mineLoc ? 'action.selected' : 'background.paper',
                        }}
                      >
                        <Box sx={{ display: 'flex', gap: 1, alignItems: 'flex-start' }}>
                          <MapPin size={16} />
                          <Box sx={{ minWidth: 0 }}>
                            <Typography
                              variant='body2'
                              sx={{ wordBreak: 'break-word' }}
                            >
                              {loc.place_name || loc.address || t('im.location_page.k15')}
                            </Typography>
                            {loc.place_name && loc.address && (
                              <Typography
                                variant='caption'
                                color='text.secondary'
                                sx={{ display: 'block' }}
                              >
                                {loc.address}
                              </Typography>
                            )}
                            {loc.description && (
                              <Typography
                                variant='caption'
                                color='text.secondary'
                                sx={{ display: 'block' }}
                              >
                                {loc.description}
                              </Typography>
                            )}
                            {mapUrl && (
                              <Box
                                component='a'
                                href={mapUrl}
                                target='_blank'
                                rel='noopener noreferrer'
                                sx={{
                                  display: 'inline-block',
                                  mt: 0.5,
                                  fontSize: designTokens.typography.fontSize.xs,
                                  color: 'primary.main',
                                }}
                              >
                                {t('im.location_page.k16')}
                              </Box>
                            )}
                          </Box>
                        </Box>
                      </Paper>
                    </Box>
                  );
                }
                const message = item.message;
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

      <LocationMessageDialog
        open={locationOpen}
        chatId={activeRoomId}
        onClose={() => setLocationOpen(false)}
        onSent={() => {
          setLocationOpen(false);
          void queryClient.invalidateQueries({
            queryKey: ['im-location-messages', activeRoomId],
          });
        }}
      />
    </PageContainer>
  );
};

export default ChatPage;
