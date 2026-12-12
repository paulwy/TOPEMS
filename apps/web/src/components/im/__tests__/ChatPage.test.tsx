import React from 'react';
import { describe, it, expect, vi, beforeEach } from 'vitest';
import { renderWithProviders, screen, waitFor, fireEvent } from '@/__tests__/test-utils';

import ChatPage from '../ChatPage';
import type { ImWsMessage } from '@/hooks/useImWebSocket';

// 捕获 useImWebSocket 注入的回调，测试内可直接驱动 WS 帧与重连边沿。
const wsHandlers = vi.hoisted(() => ({
  onMessage: undefined as undefined | ((message: unknown) => void),
  onOpen: undefined as undefined | (() => void),
}));

// 桩化 react-query：沿用项目组件测试范式（不维护真实 cache），但把
// setQueryData / invalidateQueries 暴露为可断言句柄，用于校验 WS 帧路由。
const rq = vi.hoisted(() => ({
  setQueryData: vi.fn(),
  invalidateQueries: vi.fn(),
}));

vi.mock('@tanstack/react-query', () => {
  const useQuery = ({ queryKey, queryFn, enabled = true }: any) => {
    const [data, setData] = React.useState<any>(undefined);
    const [isLoading, setIsLoading] = React.useState<boolean>(enabled);

    React.useEffect(() => {
      if (!enabled || !queryFn) {
        setIsLoading(false);
        return;
      }
      let alive = true;
      Promise.resolve()
        .then(() => queryFn())
        .then((res: any) => {
          if (alive) {
            setData(res);
            setIsLoading(false);
          }
        })
        .catch(() => {
          if (alive) setIsLoading(false);
        });
      return () => {
        alive = false;
      };
    }, [JSON.stringify(queryKey), enabled]);

    return {
      data,
      isLoading,
      isError: false,
      error: null,
      refetch: vi.fn(),
      isSuccess: data !== undefined,
      isPending: false,
    };
  };

  const useMutation = ({ mutationFn, onSuccess }: any) => {
    const [isPending, setIsPending] = React.useState(false);
    const mutate = (variables: any) => {
      setIsPending(true);
      Promise.resolve()
        .then(() => mutationFn(variables))
        .then((res: any) => onSuccess?.(res))
        .catch(() => {})
        .finally(() => setIsPending(false));
    };
    return { mutate, mutateAsync: vi.fn(), isPending, isError: false, error: null };
  };

  return {
    useQuery,
    useMutation,
    useQueryClient: () => rq,
    QueryClientProvider: ({ children }: any) => children,
    QueryClient: vi.fn(function QueryClient() {
      return rq;
    }),
  };
});

vi.mock('@/hooks/useImWebSocket', () => ({
  useImWebSocket: (options: { onMessage?: (message: unknown) => void; onOpen?: () => void }) => {
    wsHandlers.onMessage = options.onMessage;
    wsHandlers.onOpen = options.onOpen;
    return { isConnected: true, subscribeRoom: vi.fn(), leaveRoom: vi.fn(), reconnect: vi.fn() };
  },
}));

const apiMocks = vi.hoisted(() => ({
  listChatRooms: vi.fn(),
  searchChatRooms: vi.fn(),
  listChatMessages: vi.fn(),
  createChatMessage: vi.fn(),
  markChatRoomRead: vi.fn(),
  listLocationMessages: vi.fn(),
  sendLocationMessage: vi.fn(),
}));

const {
  listChatRooms,
  searchChatRooms,
  listChatMessages,
  createChatMessage,
  markChatRoomRead,
  listLocationMessages,
  sendLocationMessage,
} = apiMocks;

vi.mock('@/api/im', () => ({
  imApi: {
    listChatRooms: (...args: unknown[]) => apiMocks.listChatRooms(...args),
    searchChatRooms: (...args: unknown[]) => apiMocks.searchChatRooms(...args),
    listChatMessages: (...args: unknown[]) => apiMocks.listChatMessages(...args),
    createChatMessage: (...args: unknown[]) => apiMocks.createChatMessage(...args),
    markChatRoomRead: (...args: unknown[]) => apiMocks.markChatRoomRead(...args),
    listLocationMessages: (...args: unknown[]) => apiMocks.listLocationMessages(...args),
    sendLocationMessage: (...args: unknown[]) => apiMocks.sendLocationMessage(...args),
  },
}));

const roomsPayload = {
  success: true,
  data: {
    items: [
      {
        id: 'room-a',
        name: '研发讨论组',
        room_type: 'group',
        last_message_at: '2026-12-01T10:00:00+08:00',
      },
      { id: 'room-b', name: '与张三的会话', room_type: 'direct' },
    ],
    total: 2,
  },
};

const messagesOf = (roomId: string) => ({
  success: true,
  data: {
    items: [
      // 后端按 created_at DESC 返回，页面需翻成正序
      {
        id: `${roomId}-2`,
        room_id: roomId,
        sender_id: 'u2',
        sender_name: '张三',
        message_type: 'text',
        content: '第二条',
        created_at: '2026-12-01T10:02:00+08:00',
      },
      {
        id: `${roomId}-1`,
        room_id: roomId,
        sender_id: 'u2',
        sender_name: '张三',
        message_type: 'text',
        content: '第一条',
        created_at: '2026-12-01T10:01:00+08:00',
      },
    ],
    total: 2,
  },
});

const sentFrame = (overrides: Partial<ImWsMessage> = {}): ImWsMessage => ({
  op: 'sent',
  id: 'f-new',
  room_id: 'room-a',
  sender_id: 'u9',
  sender_name: '李四',
  content: '新消息',
  message_type: 'text',
  created_at: '2026-12-01T10:03:00+08:00',
  is_pinned: false,
  ...overrides,
});

const locationItem = {
  id: 'loc-1',
  chat_id: 'room-a',
  sender_id: 'u2',
  sender_name: '张三',
  location_type: 'point',
  coordinates: { lat: 38.04, lng: 114.51 },
  place_name: '石家庄站',
  address: '河北省石家庄市桥西区',
  map_provider: 'osm',
  map_zoom: 16,
  created_at: '2026-12-01T10:02:30+08:00',
};

describe('im ChatPage', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    localStorage.clear();
    wsHandlers.onMessage = undefined;
    wsHandlers.onOpen = undefined;
    listChatRooms.mockResolvedValue(roomsPayload);
    searchChatRooms.mockResolvedValue({
      success: true,
      data: {
        items: [{ id: 'room-a', name: '研发讨论组', room_type: 'group' }],
        total: 1,
      },
    });
    listChatMessages.mockImplementation((roomId: string) => Promise.resolve(messagesOf(roomId)));
    createChatMessage.mockResolvedValue({ success: true, data: {} });
    markChatRoomRead.mockResolvedValue({ success: true, data: {} });
    listLocationMessages.mockResolvedValue({ success: true, data: { items: [] } });
    sendLocationMessage.mockResolvedValue({
      success: true,
      data: { message: {}, geofence_alerts: [] },
    });
  });

  it('merges location messages into the timeline with a map link', async () => {
    listLocationMessages.mockResolvedValue({ success: true, data: { items: [locationItem] } });
    renderWithProviders(<ChatPage />);

    // 地图消息要等首屏会话/消息拉取完成后才进时间线；`test:coverage` 是单进程跑全量，
    // 默认 1s 的 waitFor 预算在满载 runner 上会被渲染/调度挤爆（run 48941872151 即此形态，
    // 同一用例在 shard 分片里稳定绿）。给这条等待 10s 预算，仍保留失败语义。
    await waitFor(
      () => {
        expect(screen.getByText('石家庄站')).toBeInTheDocument();
        expect(screen.getByText('在地图中查看')).toBeInTheDocument();
      },
      { timeout: 10000 }
    );
    const mapLink = screen.getByText('在地图中查看').closest('a');
    expect(mapLink).toHaveAttribute(
      'href',
      'https://www.openstreetmap.org/?mlat=38.04&mlon=114.51#map=16/38.04/114.51'
    );
  });

  it('renders rooms, auto-selects the first one and shows messages in chronological order', async () => {
    renderWithProviders(<ChatPage />);

    await waitFor(() => {
      expect(screen.getByTestId('im-chat-room-room-a')).toBeInTheDocument();
    });
    expect(screen.getByTestId('im-chat-room-room-b')).toBeInTheDocument();

    await waitFor(() => {
      expect(listChatMessages).toHaveBeenCalledWith('room-a');
      expect(screen.getByTestId('im-chat-message-room-a-2')).toBeInTheDocument();
    });

    // 正序：第一条在第二条之前
    const first = screen.getByTestId('im-chat-message-room-a-1');
    const second = screen.getByTestId('im-chat-message-room-a-2');
    expect(first.compareDocumentPosition(second) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
  });

  it('switches messages when another room is clicked', async () => {
    renderWithProviders(<ChatPage />);

    await waitFor(() => expect(screen.getByTestId('im-chat-room-room-b')).toBeInTheDocument());
    fireEvent.click(screen.getByTestId('im-chat-room-room-b'));

    await waitFor(() => {
      expect(listChatMessages).toHaveBeenCalledWith('room-b');
      expect(screen.getByTestId('im-chat-message-room-b-1')).toBeInTheDocument();
    });
  });

  it('queries /rooms/search after debounce and narrows the room list', async () => {
    renderWithProviders(<ChatPage />);

    await waitFor(() => expect(screen.getByTestId('im-chat-room-room-b')).toBeInTheDocument());

    fireEvent.change(screen.getByPlaceholderText('搜索会话'), { target: { value: '研发' } });

    await waitFor(() => expect(searchChatRooms).toHaveBeenCalledWith('研发'), { timeout: 2000 });
    await waitFor(() =>
      expect(screen.queryByTestId('im-chat-room-room-b')).not.toBeInTheDocument()
    );
    expect(screen.getByTestId('im-chat-room-room-a')).toBeInTheDocument();
  });

  it('sends the typed content to the active room', async () => {
    renderWithProviders(<ChatPage />);

    await waitFor(() => expect(listChatMessages).toHaveBeenCalledWith('room-a'));

    // 页面此时有两个 textbox（搜索框 + 消息输入框），按 placeholder 精确定位消息框
    const input = screen.getByPlaceholderText('输入消息，Enter 发送，Shift+Enter 换行');
    fireEvent.change(input, { target: { value: ' 你好 ' } });
    fireEvent.keyDown(input, { key: 'Enter', shiftKey: false });

    await waitFor(() => {
      expect(createChatMessage).toHaveBeenCalledWith(
        expect.objectContaining({ chat_id: 'room-a', message_type: 'text', content: '你好' })
      );
    });
  });

  it('merges a sent frame from the active room into the message list', async () => {
    renderWithProviders(<ChatPage />);
    await waitFor(() => expect(screen.getByTestId('im-chat-message-room-a-2')).toBeInTheDocument());

    wsHandlers.onMessage?.(sentFrame({ id: 'f-new', content: '新消息' }));

    await waitFor(() => {
      expect(rq.setQueryData).toHaveBeenCalledWith(['im-messages', 'room-a'], expect.any(Function));
    });

    const updater = rq.setQueryData.mock.calls[0][1] as (prev: any[]) => any[];
    const merged = updater([
      { id: 'room-a-1', chat_id: 'room-a', created_at: '2026-12-01T10:01:00+08:00' },
    ]);
    const mergedMsg = merged.find((m) => m.id === 'f-new');
    expect(mergedMsg).toMatchObject({
      chat_id: 'room-a',
      content: '新消息',
      sender_name: '李四',
    });
  });

  it('does not duplicate a frame with the same message id', async () => {
    renderWithProviders(<ChatPage />);
    await waitFor(() => expect(screen.getByTestId('im-chat-message-room-a-2')).toBeInTheDocument());

    const dup = sentFrame({ id: 'f-dup', content: '重复消息' });
    wsHandlers.onMessage?.(dup);
    wsHandlers.onMessage?.(dup);

    await waitFor(() => expect(rq.setQueryData).toHaveBeenCalledTimes(2));

    const updater = rq.setQueryData.mock.calls[1][1] as (prev: any[]) => any[];
    const once = updater([]);
    const twice = updater(once);
    expect(twice.filter((m) => m.id === 'f-dup')).toHaveLength(1);
  });

  it('ignores frames from other rooms in the active conversation', async () => {
    renderWithProviders(<ChatPage />);
    await waitFor(() => expect(screen.getByTestId('im-chat-message-room-a-2')).toBeInTheDocument());

    wsHandlers.onMessage?.(sentFrame({ id: 'f-other', room_id: 'room-b', content: '隔壁消息' }));

    await waitFor(() => {
      expect(rq.setQueryData).not.toHaveBeenCalled();
      expect(rq.invalidateQueries).toHaveBeenCalledWith(
        expect.objectContaining({ queryKey: ['im-rooms'] })
      );
    });
  });

  it('does not merge a read receipt frame', async () => {
    renderWithProviders(<ChatPage />);
    await waitFor(() => expect(screen.getByTestId('im-chat-message-room-a-2')).toBeInTheDocument());

    wsHandlers.onMessage?.(
      sentFrame({
        op: 'read',
        id: '00000000-0000-0000-0000-000000000000',
        room_id: 'room-a',
        content: '',
      })
    );

    await waitFor(() => expect(rq.setQueryData).not.toHaveBeenCalled());
  });

  it('invalidates the active room baseline when the WS opens', async () => {
    renderWithProviders(<ChatPage />);
    await waitFor(() => expect(listChatMessages).toHaveBeenCalledWith('room-a'));

    wsHandlers.onOpen?.();

    await waitFor(() => {
      expect(rq.invalidateQueries).toHaveBeenCalledWith(
        expect.objectContaining({ queryKey: ['im-messages', 'room-a'] })
      );
    });
  });
});
