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

// ==================== 通讯录 / 好友 / 分组（方案 B） ====================

/** HRM 企业目录联系人（GET /im/contacts，字段由后端 to_im_contact 输出） */
export interface DirectoryContact {
  id: string;
  name?: string | null;
  department?: string | null;
  position?: string | null;
  avatar_url?: string | null;
}

/** 通用分页信封 data（后端 list_*_db 统一返回 items/total/page/page_size） */
export interface PagedData<T> {
  items: T[];
  total: number;
  page: number;
  page_size: number;
}

/** 好友关系（GET /im/friends；HRM 资料并发补全，缺失时 name/department 等为 null） */
export interface Friend {
  id: string;
  friend_user_id: string;
  user_id?: string;
  remark?: string | null;
  name?: string | null;
  department?: string | null;
  position?: string | null;
  avatar_url?: string | null;
  created_at?: string;
  updated_at?: string;
}

export type FriendRequestStatus = 'pending' | 'accepted' | 'rejected' | 'cancelled';

/** 好友申请（GET /im/friend-requests；counterpart 为对端 HRM 资料） */
export interface FriendRequest {
  id: string;
  from_user_id: string;
  to_user_id: string;
  message?: string | null;
  status: FriendRequestStatus;
  created_at?: string;
  responded_at?: string | null;
  counterpart?: {
    id?: string;
    name?: string | null;
    department?: string | null;
    position?: string | null;
    avatar_url?: string | null;
  };
}

/** 发起好友申请的结果：pending=已发/重复，accepted=反向申请自动接受，already_friends=已是好友 */
export interface SendFriendRequestResult {
  status: 'pending' | 'accepted' | 'already_friends';
  friend_user_id: string;
  request_id?: string;
  message?: string | null;
  created_at?: string;
  duplicated?: boolean;
  accept?: unknown;
}

/** 好友分组（GET /im/contact-groups；member_user_ids 为组内好友 ID 列表） */
export interface ContactGroup {
  id: string;
  name: string;
  sort: number;
  member_count: number;
  member_user_ids: string[];
  created_at?: string;
  updated_at?: string;
}

export interface ContactGroupList {
  items: ContactGroup[];
  total: number;
}

export interface CreateContactGroupRequest {
  name: string;
  sort?: number;
}

export interface UpdateContactGroupRequest {
  name?: string;
  sort?: number;
}

export interface AddGroupMembersResult {
  group_id: string;
  requested: number;
  added: string[];
  added_count: number;
  skipped: string[];
}

export interface RemoveGroupMemberResult {
  group_id: string;
  friend_user_id: string;
  removed: boolean;
}

export interface DeleteContactGroupResult {
  deleted: boolean;
  group_id: string;
  removed_members: number;
}

export interface FriendRequestListQuery {
  direction?: 'incoming' | 'outgoing';
  page?: number;
  page_size?: number;
}

/** 收到的待处理（pending）好友申请数（GET /im/friend-requests/pending-count）。 */
export interface PendingFriendRequestCount {
  count: number;
}

export interface FriendListQuery {
  keyword?: string;
  page?: number;
  page_size?: number;
}

export interface DirectoryListQuery {
  keyword?: string;
  department_id?: string;
  page?: number;
  page_size?: number;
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

  // ==================== 企业通讯录（HRM 只读目录） ====================

  // GET /im/contacts：HRM 在职员工目录（后端固定 include_inactive=false）。
  listContacts: async (
    params?: DirectoryListQuery
  ): Promise<ApiResponse<PagedData<DirectoryContact>>> => {
    return apiClient.im.get<PagedData<DirectoryContact>>('/contacts', { params });
  },
  getContact: async (userId: string): Promise<ApiResponse<DirectoryContact>> => {
    return apiClient.im.get<DirectoryContact>(`/contacts/${userId}`);
  },

  // ==================== 好友关系 ====================

  // GET /im/friends：我的好友（含 HRM 资料补全与备注），分页。
  listFriends: async (params?: FriendListQuery): Promise<ApiResponse<PagedData<Friend>>> => {
    return apiClient.im.get<PagedData<Friend>>('/friends', { params });
  },
  // POST /im/contacts：发起好友申请（后端 add_contact）。已是好友/重复 pending 幂等，
  // 对方已向我申请时自动接受并建立双向好友；message 可选。
  sendFriendRequest: async (
    friendUserId: string,
    message?: string
  ): Promise<ApiResponse<SendFriendRequestResult>> => {
    return apiClient.im.post<SendFriendRequestResult>('/contacts', {
      friend_user_id: friendUserId,
      ...(message !== undefined ? { message } : {}),
    });
  },
  // DELETE /im/contacts/{id}：解除好友（软删双向关系），幂等。
  removeFriend: async (
    friendUserId: string
  ): Promise<ApiResponse<{ removed: boolean; friend_user_id: string }>> => {
    return apiClient.im.delete<{ removed: boolean; friend_user_id: string }>(
      `/contacts/${friendUserId}`
    );
  },
  // PUT /im/contacts/{id}：更新备注；remark 传空串/ null 表示清除。
  updateFriendRemark: async (
    friendUserId: string,
    remark: string | null
  ): Promise<ApiResponse<Friend>> => {
    return apiClient.im.put<Friend>(`/contacts/${friendUserId}`, { remark });
  },

  // ==================== 好友申请 ====================

  // GET /im/friend-requests?direction=incoming|outgoing（默认 incoming）。
  listFriendRequests: async (
    params?: FriendRequestListQuery
  ): Promise<ApiResponse<PagedData<FriendRequest>>> => {
    return apiClient.im.get<PagedData<FriendRequest>>('/friend-requests', { params });
  },
  // GET /im/friend-requests/pending-count：仅统计 incoming pending，供通讯录 Tab/全局角标。
  getPendingRequestCount: async (): Promise<ApiResponse<PendingFriendRequestCount>> => {
    return apiClient.im.get<PendingFriendRequestCount>('/friend-requests/pending-count');
  },
  acceptFriendRequest: async (
    requestId: string
  ): Promise<
    ApiResponse<{
      status: string;
      request_id: string;
      friend_user_id?: string;
      idempotent?: boolean;
    }>
  > => {
    return apiClient.im.post(`/friend-requests/${requestId}/accept`);
  },
  rejectFriendRequest: async (
    requestId: string
  ): Promise<ApiResponse<{ status: string; request_id: string; idempotent?: boolean }>> => {
    return apiClient.im.post(`/friend-requests/${requestId}/reject`);
  },

  // ==================== 好友分组 ====================

  // GET /im/contact-groups：我的分组（含 member_count 与 member_user_ids）。
  listContactGroups: async (): Promise<ApiResponse<ContactGroupList>> => {
    return apiClient.im.get<ContactGroupList>('/contact-groups');
  },
  createContactGroup: async (
    data: CreateContactGroupRequest
  ): Promise<ApiResponse<ContactGroup>> => {
    return apiClient.im.post<ContactGroup>('/contact-groups', data);
  },
  updateContactGroup: async (
    groupId: string,
    data: UpdateContactGroupRequest
  ): Promise<ApiResponse<ContactGroup>> => {
    return apiClient.im.put<ContactGroup>(`/contact-groups/${groupId}`, data);
  },
  deleteContactGroup: async (groupId: string): Promise<ApiResponse<DeleteContactGroupResult>> => {
    return apiClient.im.delete<DeleteContactGroupResult>(`/contact-groups/${groupId}`);
  },
  // POST /im/contact-groups/{id}/members：批量加入（仅活跃好友；已在组内幂等跳过）。
  addGroupMembers: async (
    groupId: string,
    friendUserIds: string[]
  ): Promise<ApiResponse<AddGroupMembersResult>> => {
    return apiClient.im.post<AddGroupMembersResult>(`/contact-groups/${groupId}/members`, {
      friend_user_ids: friendUserIds,
    });
  },
  // DELETE /im/contact-groups/{id}/members/{friend_user_id}：移除成员（不删好友关系）。
  removeGroupMember: async (
    groupId: string,
    friendUserId: string
  ): Promise<ApiResponse<RemoveGroupMemberResult>> => {
    return apiClient.im.delete<RemoveGroupMemberResult>(
      `/contact-groups/${groupId}/members/${friendUserId}`
    );
  },

  // ==================== 聊天辅助 ====================

  muteChatRoom: async (chatId: string): Promise<ApiResponse<unknown>> => {
    return apiClient.im.put<unknown>(`/rooms/${chatId}/mute`);
  },
  // POST /im/messages/{id}/pin：置顶/取消置顶消息（仅聊天室 owner/admin 或超管）
  pinMessage: async (messageId: string, pinned = true): Promise<ApiResponse<unknown>> => {
    return apiClient.im.post<unknown>(`/messages/${messageId}/pin`, { pinned });
  },
};

export default imApi;
