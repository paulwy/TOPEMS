import React from 'react';
import { describe, it, expect, vi, beforeEach } from 'vitest';
import { renderWithProviders, screen, waitFor, fireEvent } from '@/__tests__/test-utils';

import ChatPage from '../ChatPage';

const listChatRooms = vi.fn();
const listChatMessages = vi.fn();
const createChatMessage = vi.fn();

vi.mock('@/api/im', () => ({
  imApi: {
    listChatRooms: (...args: unknown[]) => listChatRooms(...args),
    listChatMessages: (...args: unknown[]) => listChatMessages(...args),
    createChatMessage: (...args: unknown[]) => createChatMessage(...args),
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

describe('im ChatPage', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    localStorage.clear();
    listChatRooms.mockResolvedValue(roomsPayload);
    listChatMessages.mockImplementation((roomId: string) => Promise.resolve(messagesOf(roomId)));
    createChatMessage.mockResolvedValue({ success: true, data: {} });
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

  it('sends the typed content to the active room', async () => {
    renderWithProviders(<ChatPage />);

    await waitFor(() => expect(listChatMessages).toHaveBeenCalledWith('room-a'));

    const input = screen.getByRole('textbox');
    fireEvent.change(input, { target: { value: ' 你好 ' } });
    fireEvent.keyDown(input, { key: 'Enter', shiftKey: false });

    await waitFor(() => {
      expect(createChatMessage).toHaveBeenCalledWith(
        expect.objectContaining({ chat_id: 'room-a', message_type: 'text', content: '你好' })
      );
    });
  });
});
