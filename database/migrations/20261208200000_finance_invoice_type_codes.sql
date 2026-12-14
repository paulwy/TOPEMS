-- 发票类型去中文：DB 只存稳定码值 tax / vat_general / vat_special
--
-- 背景：原 CHECK 允许 'tax' / '普通发票' / '专用发票' 混用，中文值落库后前端只能硬编码
--       中文字面量做比较与默认值，i18n 无法收敛（scan-hardcoded 有 4 条命中来自这里）。
--
-- 策略：
--   1) 把历史中文值归一为码值（幂等，仅命中旧值行）；
--   2) 重建 CHECK，只允许码值；应用侧读写两侧仍兼容旧中文值一版，避免老客户端 422。
--
-- 回滚（人工评估后执行）：
--   UPDATE finance.sales_invoices SET invoice_type = '普通发票' WHERE invoice_type = 'vat_general';
--   UPDATE finance.sales_invoices SET invoice_type = '专用发票' WHERE invoice_type = 'vat_special';
--   ALTER TABLE finance.sales_invoices DROP CONSTRAINT IF EXISTS sales_invoices_invoice_type_check;
--   ALTER TABLE finance.sales_invoices ADD CONSTRAINT sales_invoices_invoice_type_check
--     CHECK (invoice_type IN ('tax', '普通发票', '专用发票'));

-- destructive-gate: allow
-- destructive-kind: UPDATE
-- destructive-reason: 把发票类型历史中文值归一为码值（vat_general/vat_special），仅命中旧值行
-- destructive-owner: finance
-- destructive-ticket: INVOICE-TYPE-CODES-20261208
-- destructive-expires: 2027-03-31
-- destructive-max-rows: 1000

-- 先摘旧约束，否则回填的新码值会被旧 CHECK（只允许中文值）挡住
ALTER TABLE finance.sales_invoices DROP CONSTRAINT IF EXISTS sales_invoices_invoice_type_check;

UPDATE finance.sales_invoices SET invoice_type = 'vat_general' WHERE invoice_type = '普通发票';
UPDATE finance.sales_invoices SET invoice_type = 'vat_special' WHERE invoice_type = '专用发票';

ALTER TABLE finance.sales_invoices ADD CONSTRAINT sales_invoices_invoice_type_check
    CHECK (invoice_type IN ('tax', 'vat_general', 'vat_special'));
