import { describe, it, expect, beforeEach } from 'vitest';
import { useNavBadgeStore, resolveNavBadge } from '../navBadgeStore';

describe('navBadgeStore', () => {
  beforeEach(() => {
    useNavBadgeStore.setState({ badges: {} });
  });

  it('sets a badge and removes it when value is empty/zero', () => {
    useNavBadgeStore.getState().setNavBadge('im-contacts', 3);
    expect(useNavBadgeStore.getState().badges['im-contacts']).toBe(3);

    useNavBadgeStore.getState().setNavBadge('im-contacts', 0);
    expect('im-contacts' in useNavBadgeStore.getState().badges).toBe(false);

    useNavBadgeStore.getState().setNavBadge('im-contacts', 5);
    useNavBadgeStore.getState().setNavBadge('im-contacts', null);
    expect('im-contacts' in useNavBadgeStore.getState().badges).toBe(false);

    useNavBadgeStore.getState().setNavBadge('im-contacts', 7);
    useNavBadgeStore.getState().setNavBadge('im-contacts', '');
    expect('im-contacts' in useNavBadgeStore.getState().badges).toBe(false);
  });

  it('clearNavBadge removes an existing key and is a no-op when absent', () => {
    useNavBadgeStore.getState().setNavBadge('im-contacts', 2);
    useNavBadgeStore.getState().clearNavBadge('im-contacts');
    expect(useNavBadgeStore.getState().badges).toEqual({});

    // 不存在时不抛错、不产生新引用以外的副作用
    expect(() => useNavBadgeStore.getState().clearNavBadge('missing')).not.toThrow();
  });

  it('keeps badges for different codes independent', () => {
    useNavBadgeStore.getState().setNavBadge('im-contacts', 1);
    useNavBadgeStore.getState().setNavBadge('approval-todo', 9);
    expect(useNavBadgeStore.getState().badges).toEqual({
      'im-contacts': 1,
      'approval-todo': 9,
    });
  });
});

describe('resolveNavBadge', () => {
  it('prefers dynamic store value over static badge', () => {
    expect(resolveNavBadge('im-contacts', 1, { 'im-contacts': 4 })).toBe(4);
  });

  it('falls back to static badge when no dynamic value', () => {
    expect(resolveNavBadge('im-contacts', 2, {})).toBe(2);
    expect(resolveNavBadge('im-contacts', undefined, {})).toBeUndefined();
  });

  it('treats empty dynamic value as absent and falls back to static', () => {
    expect(resolveNavBadge('im-contacts', 2, { 'im-contacts': 0 })).toBe(2);
    expect(resolveNavBadge('im-contacts', 2, { 'im-contacts': '' })).toBe(2);
  });

  it('normalizes empty static badge to undefined', () => {
    expect(resolveNavBadge('im-contacts', 0, {})).toBeUndefined();
    expect(resolveNavBadge('im-contacts', '', {})).toBeUndefined();
  });
});
