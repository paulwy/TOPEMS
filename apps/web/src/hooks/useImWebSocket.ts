import { useCallback, useEffect, useRef, useState } from 'react';
import { webSocketService, type WebSocketMessage } from './useWebSocket';
import { logger } from '@/utils/logger';

/**
 * 后端出站帧 payload（契约 §4.3，字段白名单；不透传 tenant_id / reader_id）。
 * `room_id` 在页面合并时归一化为 `ChatMessage.chat_id`。
 */
export interface ImWsMessage {
  /** sent | updated | deleted | read */
  op: string;
  /** 服务端消息 id（前端按此幂等去重） */
  id: string;
  room_id: string;
  sender_id?: string | null;
  sender_name?: string | null;
  content: string;
  message_type: string;
  created_at: string;
  is_pinned: boolean;
}

interface UseImWebSocketOptions {
  /** 是否建立单例连接（默认 true） */
  enabled?: boolean;
  /** 收到 `im_message` 帧（已按白名单解析） */
  onMessage?: (message: ImWsMessage) => void;
  onOpen?: () => void;
  onClose?: () => void;
}

const IM_CHANNEL_PREFIX = 'im:room:';

const imChannel = (roomId: string): string => `${IM_CHANNEL_PREFIX}${roomId}`;

/**
 * IM 实时通道：复用 `webSocketService` 单例（与通知/看板同一条 WS），不再独立建连。
 * 对外暴露房间频道订阅生命周期 + 帧分发；断线重连由单例内部退避，
 * 已订频道在 `resubscribeAll` 中自动补发。
 */
export function useImWebSocket(options: UseImWebSocketOptions = {}) {
  const { enabled = true, onMessage, onOpen, onClose } = options;

  const [isConnected, setIsConnected] = useState(false);
  const handlersRef = useRef({ onMessage, onOpen, onClose });
  handlersRef.current = { onMessage, onOpen, onClose };

  const unsubscribeRef = useRef<(() => void) | null>(null);
  const subscribedRoomRef = useRef<string>('');
  const prevConnectedRef = useRef(false);

  // 单例连接：仅触发 connect；重连/心跳/退避由 service 内部负责。
  useEffect(() => {
    if (!enabled) return;
    let disposed = false;

    const connect = async () => {
      try {
        await webSocketService.connect();
        if (!disposed) {
          setIsConnected(true);
          handlersRef.current.onOpen?.();
        }
      } catch (err) {
        logger.warn('[useImWebSocket] connect failed:', err);
        if (!disposed) {
          setIsConnected(false);
          handlersRef.current.onClose?.();
        }
      }
    };
    void connect();

    // 本地按帧 type 分发（频道退订不影响其他模块的 type 订阅）。
    unsubscribeRef.current = webSocketService.subscribe(
      'im_message',
      (message: WebSocketMessage) => {
        const payload = message.payload as unknown as ImWsMessage;
        if (!payload?.id) return;
        handlersRef.current.onMessage?.(payload);
      }
    );

    return () => {
      disposed = true;
      unsubscribeRef.current?.();
      unsubscribeRef.current = null;
    };
  }, [enabled]);

  // 单例断连无事件回调：周期同步真实连接态，断连时回写 false，
  // 由页面据此回退低频轮询兜底；检测到断连→连接边沿时触发补偿拉取。
  useEffect(() => {
    if (!enabled) return;
    const sync = window.setInterval(() => {
      const connected = webSocketService.isConnected();
      setIsConnected(connected);
      if (connected && !prevConnectedRef.current) {
        handlersRef.current.onOpen?.();
      }
      prevConnectedRef.current = connected;
    }, 3000);
    return () => window.clearInterval(sync);
  }, [enabled]);

  /** 订阅当前活跃房间频道；切房时退订旧房间、订阅新房间。 */
  const subscribeRoom = useCallback((roomId: string) => {
    if (!roomId) return;
    if (subscribedRoomRef.current === roomId) return;
    if (subscribedRoomRef.current) {
      webSocketService.unsubscribeChannel(imChannel(subscribedRoomRef.current));
    }
    subscribedRoomRef.current = roomId;
    webSocketService.subscribeChannel(imChannel(roomId));
  }, []);

  /** 离开 IM 页 / 卸载时退订当前房间频道。 */
  const leaveRoom = useCallback(() => {
    if (subscribedRoomRef.current) {
      webSocketService.unsubscribeChannel(imChannel(subscribedRoomRef.current));
      subscribedRoomRef.current = '';
    }
  }, []);

  const reconnect = useCallback(() => {
    void webSocketService.connect();
  }, []);

  return { isConnected, subscribeRoom, leaveRoom, reconnect };
}

export default useImWebSocket;
