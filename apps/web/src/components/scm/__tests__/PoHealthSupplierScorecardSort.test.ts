import { describe, expect, it } from 'vitest';
import { urgencyRank } from '../PoHealthSupplierScorecardDialog';

describe('urgencyRank', () => {
  it('已到期最先，其次 14 天内到期，其余靠后', () => {
    expect(
      urgencyRank({ reviewVerdict: 'downgrade', reviewDaysLeft: -1, reviewStatus: 'reviewing' })
    ).toBe(0);
    expect(
      urgencyRank({ reviewVerdict: 'backup', reviewDaysLeft: 9, reviewStatus: 'decided' })
    ).toBe(1);
    expect(
      urgencyRank({ reviewVerdict: 'keep', reviewDaysLeft: 30, reviewStatus: 'decided' })
    ).toBe(2);
    expect(urgencyRank({ reviewVerdict: null, reviewDaysLeft: null, reviewStatus: 'none' })).toBe(
      2
    );
  });
});
