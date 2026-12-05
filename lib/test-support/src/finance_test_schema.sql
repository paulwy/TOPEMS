-- 测试库 finance schema 的唯一表结构定义（superset）
-- 只被 lib/test-support 的测试建表入口 include_str! 执行，不进生产库。
--
-- 背景：同一个测试库被多个 test 二进制并行使用，各测试原本各写一份窄 DDL，
-- 并发 CREATE SCHEMA IF NOT EXISTS 会撞 pg_namespace 的 23505，
-- 先建者的窄表又会被后跑的 CREATE TABLE IF NOT EXISTS 静默复用（列缺失 → 42703）。
-- 这里取所有测试模块列的并集，并对已存在的窄表逐列补齐。

CREATE SCHEMA IF NOT EXISTS finance;

CREATE TABLE IF NOT EXISTS finance.erp_receivables (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    tenant_id UUID,
    customer_id UUID,
    customer_name TEXT,
    invoice_no TEXT,
    receivable_no TEXT,
    invoice_date TIMESTAMPTZ,
    created_by UUID,
    currency TEXT,
    amount NUMERIC,
    received_amount NUMERIC DEFAULT 0,
    status TEXT DEFAULT 'active',
    settlement_status TEXT NOT NULL DEFAULT 'unpaid',
    due_date TIMESTAMPTZ,
    description TEXT,
    deleted_at TIMESTAMPTZ,
    created_at TIMESTAMPTZ DEFAULT NOW(),
    updated_at TIMESTAMPTZ DEFAULT NOW()
);

-- 已存在的窄表（先跑的测试建的）补齐缺列，保证各测试看到同一套列
ALTER TABLE finance.erp_receivables ALTER COLUMN id SET DEFAULT gen_random_uuid();
ALTER TABLE finance.erp_receivables ADD COLUMN IF NOT EXISTS customer_id UUID;
ALTER TABLE finance.erp_receivables ADD COLUMN IF NOT EXISTS customer_name TEXT;
ALTER TABLE finance.erp_receivables ADD COLUMN IF NOT EXISTS invoice_no TEXT;
ALTER TABLE finance.erp_receivables ADD COLUMN IF NOT EXISTS receivable_no TEXT;
ALTER TABLE finance.erp_receivables ADD COLUMN IF NOT EXISTS currency TEXT;
ALTER TABLE finance.erp_receivables ADD COLUMN IF NOT EXISTS received_amount NUMERIC DEFAULT 0;
ALTER TABLE finance.erp_receivables ADD COLUMN IF NOT EXISTS settlement_status TEXT NOT NULL DEFAULT 'unpaid';
ALTER TABLE finance.erp_receivables ADD COLUMN IF NOT EXISTS invoice_date TIMESTAMPTZ;
ALTER TABLE finance.erp_receivables ADD COLUMN IF NOT EXISTS due_date TIMESTAMPTZ;
ALTER TABLE finance.erp_receivables ADD COLUMN IF NOT EXISTS created_by UUID;
ALTER TABLE finance.erp_receivables ADD COLUMN IF NOT EXISTS description TEXT;
ALTER TABLE finance.erp_receivables ADD COLUMN IF NOT EXISTS deleted_at TIMESTAMPTZ;

CREATE TABLE IF NOT EXISTS finance.erp_customer_prepayments (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    tenant_id UUID,
    customer_id UUID,
    customer_name TEXT,
    currency TEXT,
    amount NUMERIC NOT NULL DEFAULT 0,
    balance NUMERIC NOT NULL DEFAULT 0,
    status TEXT NOT NULL DEFAULT 'open',
    source_collection_id UUID,
    remark TEXT,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);
