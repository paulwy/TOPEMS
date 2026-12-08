import { describe, it, expect, beforeEach } from 'vitest';
import {
  useNavBadgeStore,
  resolveNavBadge,
  aggregateNavBadges,
  type BadgeTreeNode,
} from '../navBadgeStore';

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

describe('aggregateNavBadges', () => {
  const agg = (nodes: BadgeTreeNode[]) => aggregateNavBadges(nodes);

  it('leaves without badge stay undefined', () => {
    const out = agg([{ id: 'a' }]);
    expect(out[0].badge).toBeUndefined();
  });

  it('sums numeric badges of direct children', () => {
    const out = agg([{ id: 'p', children: [{ badge: 3 }, { badge: 2 }] }]);
    expect(out[0].badge).toBe(5);
  });

  it('keeps own positive badge and does not add descendants', () => {
    const out = agg([{ id: 'p', badge: 7, children: [{ badge: 3 }, { badge: 2 }] }]);
    expect(out[0].badge).toBe(7);
  });

  it('aggregates descendants when own badge is zero', () => {
    const out = agg([{ id: 'p', badge: 0, children: [{ badge: 4 }] }]);
    expect(out[0].badge).toBe(4);
  });

  it('keeps non-empty string badge and does not sum it', () => {
    const out = agg([{ id: 'p', badge: '99+', children: [{ badge: 3 }] }]);
    expect(out[0].badge).toBe('99+');
  });

  it('skips string children when summing', () => {
    const out = agg([{ id: 'p', children: [{ badge: '99+' }, { badge: 3 }] }]);
    expect(out[0].badge).toBe(3);
  });

  it('aggregates level by level across domain/module/leaf', () => {
    const out = agg([
      {
        id: 'domain',
        children: [{ id: 'im', children: [{ id: 'contacts', badge: 4 }] }],
      },
    ]);
    expect(out[0].badge).toBe(4);
    expect(out[0].children?.[0].badge).toBe(4);
    expect(out[0].children?.[0].children?.[0].badge).toBe(4);
  });

  it('returns undefined when no positive numeric descendant exists', () => {
    const out = agg([{ id: 'p', children: [{ badge: 0 }, { badge: '' }, {}] }]);
    expect(out[0].badge).toBeUndefined();
  });

  it('does not mutate the input tree', () => {
    const input: BadgeTreeNode[] = [{ id: 'p', children: [{ id: 'c', badge: 2 }] }];
    const snapshot = JSON.parse(JSON.stringify(input));
    agg(input);
    expect(input).toEqual(snapshot);
    expect(input[0].badge).toBeUndefined();
  });
});
