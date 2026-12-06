-- BUG-033 补丁：历史 expense_type 为中文枚举，与明细 category 的英文枚举不一致。
-- 统一历史明细类别，保证限额按类别匹配。幂等：仅更新中文值。

ALTER TABLE finance.expense_approval_items NO FORCE ROW LEVEL SECURITY;

UPDATE finance.expense_approval_items
SET category = CASE category
    WHEN '交通费' THEN 'transport'
    WHEN '差旅费' THEN 'transport'
    WHEN '住宿费' THEN 'accommodation'
    WHEN '餐饮费' THEN 'meal'
    WHEN '办公费' THEN 'office'
    WHEN '通讯费' THEN 'communication'
    ELSE 'other'
END,
updated_at = NOW()
WHERE category IN ('交通费', '差旅费', '住宿费', '餐饮费', '办公费', '通讯费', '其他', '招待费', '娱乐费');

ALTER TABLE finance.expense_approval_items FORCE ROW LEVEL SECURITY;
