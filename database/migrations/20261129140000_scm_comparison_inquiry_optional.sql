-- 询价单（scm.purchase_inquiries）在系统里没有任何写入端点/页面，
-- 而比价分析表把 inquiry_id 设成 NOT NULL，导致「新建比价分析」永远无法落库
-- （handler 侧 inquiry_id 本来就是 Option，取不到值就绑 NULL → 23502）。
-- 比价允许脱离询价单独立发起（列表侧本就是 LEFT JOIN），故放开为可空。

ALTER TABLE scm.price_comparisons
    ALTER COLUMN inquiry_id DROP NOT NULL;
