import { describe, it, expect } from 'vitest';

import { isFriendAcceptedFrame, isIncomingFriendRequestFrame } from '../imFriendRequestFrame';

describe('imFriendRequestFrame', () => {
  it('识别 incoming 好友申请帧（link_url / link / 带额外参数 / 绝对 URL）', () => {
    expect(isIncomingFriendRequestFrame({ data: { link_url: '/im/contacts?tab=requests' } })).toBe(
      true
    );
    expect(isIncomingFriendRequestFrame({ data: { link: '/im/contacts?tab=requests' } })).toBe(
      true
    );
    expect(
      isIncomingFriendRequestFrame({
        data: { link_url: '/im/contacts?tab=requests&foo=1' },
      })
    ).toBe(true);
    expect(
      isIncomingFriendRequestFrame({
        data: { link_url: 'https://example.com/im/contacts?tab=requests' },
      })
    ).toBe(true);
  });

  it('识别 accepted（申请已通过）帧（tab=friends）', () => {
    expect(isFriendAcceptedFrame({ data: { link_url: '/im/contacts?tab=friends' } })).toBe(true);
    expect(isFriendAcceptedFrame({ data: { link: '/im/contacts?tab=friends' } })).toBe(true);
    expect(isFriendAcceptedFrame({ data: { link_url: '/im/contacts?tab=friends&foo=1' } })).toBe(
      true
    );
  });

  it('两类判定互斥，且不匹配其他 Tab / 路径 / 非法输入', () => {
    const accepted = { data: { link_url: '/im/contacts?tab=friends' } };
    const incoming = { data: { link_url: '/im/contacts?tab=requests' } };

    expect(isIncomingFriendRequestFrame(accepted)).toBe(false);
    expect(isFriendAcceptedFrame(incoming)).toBe(false);

    const unrelated = [
      { data: { link_url: '/im/contacts?tab=directory' } },
      { data: { link_url: '/im/contacts?tab=groups' } },
      { data: { link_url: '/im/contacts?tab=requests-other' } },
      { data: { link_url: '/other/page?tab=requests' } },
      { data: { link_url: '/im/contacts' } },
      { data: {} },
      {},
      null,
      undefined,
      'requests',
    ];

    for (const frame of unrelated) {
      expect(isIncomingFriendRequestFrame(frame)).toBe(false);
      expect(isFriendAcceptedFrame(frame)).toBe(false);
    }
  });
});
