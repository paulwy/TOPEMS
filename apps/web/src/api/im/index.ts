import apiClient from '../client';
import type { ApiResponse } from '../client';

export interface ChatMessage {
  id: string;
  chat_id: string;
  sender_id: string;
  sender_name: string;
  message_type: string;
  content: string;
  file_url?: string;
  file_name?: string;
  created_at: string;
  is_read: boolean;
}

interface CreateChatMessageRequest {
  chat_id: string;
  // 后端从 JWT claims 取发送人（svc/communication/src/im.rs send_message），前端仅在指定显示名时才传。
  sender_id?: string;
  sender_name?: string;
  message_type: string;
  content: string;
  file_url?: string;
  file_name?: string;
}

export interface ChatRoom {
  id: string;
  name?: string;
  room_type: string;
  members: string[];
  created_by: string;
  last_message?: string;
  /** 后端 room_json 实际字段（svc/communication/src/im_service.rs），与 last_message_time 并存以兼容旧调用 */
  last_message_at?: string;
  last_message_time?: string;
  is_muted?: boolean;
  is_pinned?: boolean;
  created_at: string;
  updated_at: string;
}

export interface CreateChatRoomRequest {
  name?: string;
  room_type: string;
  members: string[];
  created_by: string;
}

/** 位置消息（svc/communication/src/im_location.rs LocationMessage） */
export interface LocationMessage {
  id: string;
  chat_id: string;
  sender_id: string;
  sender_name?: string | null;
  location_type: string;
  /** 后端校验接受 {lat,lng} / {lat,lon} / {latitude,longitude}，这里统一按 lat/lng 声明 */
  coordinates: { lat: number; lng: number } & Record<string, unknown>;
  address?: string | null;
  place_name?: string | null;
  place_id?: string | null;
  gis_location_id?: string | null;
  gis_location_code?: string | null;
  gis_map_id?: string | null;
  gis_map_name?: string | null;
  map_provider: string;
  static_map_url?: string | null;
  map_zoom: number;
  poi_types?: string[] | null;
  description?: string | null;
  created_at: string;
}

/** 后端 SendLocationRequest：chat_id / location_type / coordinates 必填，其余可选 */
export interface SendLocationMessageRequest {
  chat_id: string;
  location_type: string;
  coordinates: { lat: number; lng: number };
  place_name?: string;
  place_id?: string;
  gis_location_id?: string;
  gis_map_id?: string;
  address?: string;
  description?: string;
  map_provider?: string;
  static_map?: boolean;
}

interface ProjectGroup {
  id: string;
  name: string;
  description?: string;
  project_id?: string;
  members: string[];
  created_by: string;
  created_at: string;
  updated_at: string;
}

export interface CreateProjectGroupRequest {
  name: string;
  description?: string;
  project_id?: string;
  members: string[];
  created_by: string;
}

// ==================== 聚合 API ====================

export const imApi = {
  // ==================== 核心聊天 ====================

  listChatRooms: async (): Promise<ApiResponse<unknown>> => {
    return apiClient.im.get<unknown>('/rooms');
  },
  // 后端 GET /im/rooms/search?keyword=&limit=（svc/communication/src/im.rs search_rooms），
  // 响应结构与列表同形：{ items, rooms, total }。
  searchChatRooms: async (keyword: string, limit = 20): Promise<ApiResponse<unknown>> => {
    return apiClient.im.get<unknown>('/rooms/search', { params: { keyword, limit } });
  },
  createChatRoom: async (data: CreateChatRoomRequest): Promise<ApiResponse<ChatRoom>> => {
    return apiClient.im.post<ChatRoom>('/rooms', data);
  },
  getChatRoom: async (id: string): Promise<ApiResponse<ChatRoom>> => {
    return apiClient.im.get<ChatRoom>(`/rooms/${id}`);
  },
  deleteChatRoom: async (id: string): Promise<ApiResponse<unknown>> => {
    return apiClient.im.delete<unknown>(`/rooms/${id}`);
  },
  listChatMessages: async (chatId: string): Promise<ApiResponse<unknown>> => {
    return apiClient.im.get<unknown>(`/rooms/${chatId}/messages`);
  },
  // 消息搜索：后端路由 GET /rooms/{id}/messages/search（响应 data 为消息数组）
  searchChatMessages: async (
    chatRoomId: string,
    keyword: string
  ): Promise<ApiResponse<unknown>> => {
    return apiClient.im.get<unknown>(`/rooms/${chatRoomId}/messages/search`, {
      params: { keyword },
    });
  },
  createChatMessage: async (data: CreateChatMessageRequest): Promise<ApiResponse<ChatMessage>> => {
    return apiClient.im.post<ChatMessage>(`/rooms/${data.chat_id}/messages`, data);
  },
  // 标记房间已读：回写成员表 last_read_at，后端广播 op=read 事件（一期未读数二期）。
  markChatRoomRead: async (chatId: string): Promise<ApiResponse<unknown>> => {
    return apiClient.im.post<unknown>(`/rooms/${chatId}/read`);
  },
  updateChatMessage: async (id: string, content: string): Promise<ApiResponse<ChatMessage>> => {
    return apiClient.im.put<ChatMessage>(`/messages/${id}`, {
      content,
    });
  },
  deleteChatMessage: async (id: string): Promise<ApiResponse<unknown>> => {
    return apiClient.im.delete<unknown>(`/messages/${id}`);
  },

  // ==================== 位置消息 ====================

  // GET /im/locations/rooms/{chat_id}/messages（svc/communication/src/im_location.rs list_location_messages）
  listLocationMessages: async (chatId: string): Promise<ApiResponse<unknown>> => {
    return apiClient.im.get<unknown>(`/locations/rooms/${chatId}/messages`);
  },
  // POST /im/locations/message：坐标格式后端用 parse_coordinates 校验，非法会 400，
  // 前端在对话框里先校验，不把明显非法值打出去。返回 { message, geofence_alerts }。
  sendLocationMessage: async (
    data: SendLocationMessageRequest
  ): Promise<ApiResponse<{ message: LocationMessage; geofence_alerts: unknown[] }>> => {
    return apiClient.im.post<{ message: LocationMessage; geofence_alerts: unknown[] }>(
      '/locations/message',
      data
    );
  },

  // ==================== 成员管理（兼容保留） ====================

  getChatRoomMembers: async (chatRoomId: string): Promise<ApiResponse<unknown>> => {
    return apiClient.im.get<unknown>(`/rooms/${chatRoomId}/members`);
  },
  addChatRoomMember: async (chatRoomId: string, userId: string): Promise<ApiResponse<ChatRoom>> => {
    return apiClient.im.post<ChatRoom>(`/rooms/${chatRoomId}/members`, {
      user_id: userId,
    });
  },
  listProjectGroups: async (): Promise<ApiResponse<unknown>> => {
    return apiClient.im.get<unknown>('/project-groups');
  },
  createProjectGroup: async (
    data: CreateProjectGroupRequest
  ): Promise<ApiResponse<ProjectGroup>> => {
    return apiClient.im.post<ProjectGroup>('/project-groups', data);
  },

  // ==================== 通知 ====================

  listNotifications: async (userId: string): Promise<ApiResponse<unknown>> => {
    return apiClient.im.get<unknown>(`/notifications/${userId}`);
  },
  getUserOnlineStatus: async (userId: string): Promise<ApiResponse<unknown>> => {
    return apiClient.im.get<unknown>(`/online-status/${userId}`);
  },

  // ==================== 好友/联系人 ====================

  muteChatRoom: async (chatId: string): Promise<ApiResponse<unknown>> => {
    return apiClient.im.put<unknown>(`/rooms/${chatId}/mute`);
  },
  pinChatRoom: async (chatId: string): Promise<ApiResponse<unknown>> => {
    return apiClient.im.put<unknown>(`/rooms/${chatId}/pin`);
  },
};

export default imApi;
