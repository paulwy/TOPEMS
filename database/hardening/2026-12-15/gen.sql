-- ============================================================================
-- 数据层硬化 DDL 生成器（只读，输出到同目录 10_tx.sql / 20_concurrent.sql）
-- 用法：psql -h 127.0.0.1 -U topems_app -d topems -v ON_ERROR_STOP=1 -f gen.sql
-- 口径：只针对 public/业务 schema；排除 archive / _sqlx% / 已 deprecated 表
-- ============================================================================
\pset pager off
\pset tuples_only on
\pset format unaligned
\pset fieldsep ''

\o /Users/air/TOPEMS/database/hardening/2026-12-15/10_tx.sql
select '-- 自动生成，勿手改。来源：database/hardening/2026-12-15/gen.sql
-- 事务段：约束/触发器/类型/默认值/策略。整段原子，失败即回滚。
SET lock_timeout = ''3s'';
SET statement_timeout = ''0'';

-- ---------- 1. updated_at 统一触发器 ----------
CREATE OR REPLACE FUNCTION public.fn_set_updated_at() RETURNS trigger
LANGUAGE plpgsql AS $fn$
BEGIN
  IF NEW.updated_at IS NOT DISTINCT FROM OLD.updated_at THEN
    NEW.updated_at := now();
  END IF;
  RETURN NEW;
END
$fn$;
';

-- 1. triggers
select format('DROP TRIGGER IF EXISTS trg_%s_updated_at ON %I.%I;
CREATE TRIGGER trg_%s_updated_at BEFORE UPDATE ON %I.%I
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();',
  left(c.relname, 40), n.nspname, c.relname, left(c.relname, 40), n.nspname, c.relname)
from pg_class c
join pg_namespace n on n.oid = c.relnamespace
where c.relkind = 'r'
  and n.nspname not in ('pg_catalog','information_schema','archive')
  and exists (select 1 from pg_attribute a where a.attrelid=c.oid and a.attname='updated_at' and a.attnum>0 and not a.attisdropped)
  and not exists (select 1 from pg_trigger t where t.tgrelid=c.oid and not t.tgisinternal)
order by n.nspname, c.relname;

select E'\n-- ---------- 2. 未验证 CHECK 补 VALIDATE ----------\n';
select format('ALTER TABLE %I.%I VALIDATE CONSTRAINT %I;', n.nspname, c.relname, k.conname)
from pg_constraint k
join pg_class c on c.oid = k.conrelid
join pg_namespace n on n.oid = c.relnamespace
where k.contype = 'c' and not k.convalidated
  and n.nspname not in ('pg_catalog','information_schema','archive')
order by n.nspname, c.relname, k.conname;

select E'\n-- ---------- 3. 金额列 float/double -> numeric(18,4) ----------\n';
select format('ALTER TABLE %I.%I ALTER COLUMN %I TYPE numeric(18,4) USING round(%I::numeric, 4);',
              n.nspname, c.relname, a.attname, a.attname)
from pg_attribute a
join pg_class c on c.oid = a.attrelid
join pg_namespace n on n.oid = c.relnamespace
where c.relkind = 'r'
  and n.nspname not in ('pg_catalog','information_schema','archive')
  and a.attnum > 0 and not a.attisdropped
  and a.atttypid in ('float4'::regtype,'float8'::regtype,'money'::regtype)
  and a.attname ~* '(amount|price|total|cost|balance|rate|tax|pay|salary|budget|value)'
order by n.nspname, c.relname, a.attname;

select E'\n-- ---------- 4. 删除 tenant_id 硬编码默认值 ----------\n';
select format('ALTER TABLE %I.%I ALTER COLUMN tenant_id DROP DEFAULT;', n.nspname, c.relname)
from pg_attrdef d
join pg_attribute a on a.attrelid = d.adrelid and a.attnum = d.adnum
join pg_class c on c.oid = a.attrelid
join pg_namespace n on n.oid = c.relnamespace
where a.attname = 'tenant_id'
  and n.nspname not in ('pg_catalog','information_schema','archive')
  and pg_get_expr(d.adbin, d.adrelid) like '%00000000-0000-0000-0000-0000000000%'
order by n.nspname, c.relname;

select E'\n-- ---------- 5. 审计/会话表补租户策略（保留系统通道策略） ----------\n';
select format('DROP POLICY IF EXISTS pol_%s_tenant ON %I.%I;
CREATE POLICY pol_%s_tenant ON %I.%I
  FOR ALL
  USING (tenant_id = NULLIF(current_setting(''app.tenant_id'', true), '''')::uuid)
  WITH CHECK (tenant_id = NULLIF(current_setting(''app.tenant_id'', true), '''')::uuid);',
  left(c.relname, 40), n.nspname, c.relname, left(c.relname, 40), n.nspname, c.relname)
from pg_class c
join pg_namespace n on n.oid = c.relnamespace
where c.relkind = 'r' and c.relrowsecurity
  and n.nspname not in ('pg_catalog','information_schema','archive')
  and exists (select 1 from pg_attribute a where a.attrelid=c.oid and a.attname='tenant_id' and a.attnum>0 and not a.attisdropped)
  and exists (select 1 from pg_policy p where p.polrelid=c.oid
              and coalesce(pg_get_expr(p.polqual,p.polrelid),'') not like '%tenant_id%')
order by n.nspname, c.relname;

select E'\n-- core_migration_history：原本 policy 为 true，按平台只读收敛\n';
select format('DROP POLICY IF EXISTS %I ON %I.%I;
CREATE POLICY %I ON %I.%I FOR SELECT
  USING (COALESCE(current_setting(''app.rls_system'', true), ''off'') = ''on'');',
  p.polname, n.nspname, c.relname, p.polname, n.nspname, c.relname)
from pg_policy p
join pg_class c on c.oid = p.polrelid
join pg_namespace n on n.oid = c.relnamespace
where n.nspname = 'public' and c.relname = 'core_migration_history'
  and pg_get_expr(p.polqual, p.polrelid) = 'true';

select E'\n-- ---------- 6. 编码类唯一键改「仅未删行唯一」 ----------\n-- 范围：字典 / 配置 / 主数据编码（code/key/name/username/email/slug）。
-- 单据号（*_no / invoice_number / order_no）刻意不进本段：GMP/ISO 口径下编号不复用。
-- iam.users 由第 3 段统一为 lower() 唯一，此处排除。
';
select case when fk.n > 0
  then format('-- KEEP %I.%I (%s): 被 %s 个外键依赖，保持全局唯一（编码不复用）', n.nspname, c.relname, ic.relname, fk.n)
  else case when con.conname is not null
    then format('ALTER TABLE %I.%I DROP CONSTRAINT %I;
CREATE UNIQUE INDEX IF NOT EXISTS ux_%s_%s_active ON %I.%I (%s) WHERE deleted_at IS NULL;',
      n.nspname, c.relname, con.conname,
      left(c.relname,24), left(md5(i.indexrelid::text),6), n.nspname, c.relname,
      (select string_agg(quote_ident(a2.attname), ', ' order by k.ord)
         from unnest(i.indkey::int2[]) with ordinality k(attnum,ord)
         join pg_attribute a2 on a2.attrelid = c.oid and a2.attnum = k.attnum))
    else format('DROP INDEX IF EXISTS %I.%I;
CREATE UNIQUE INDEX IF NOT EXISTS ux_%s_%s_active ON %I.%I (%s) WHERE deleted_at IS NULL;',
      n.nspname, ic.relname,
      left(c.relname,24), left(md5(i.indexrelid::text),6), n.nspname, c.relname,
      (select string_agg(quote_ident(a2.attname), ', ' order by k.ord)
         from unnest(i.indkey::int2[]) with ordinality k(attnum,ord)
         join pg_attribute a2 on a2.attrelid = c.oid and a2.attnum = k.attnum))
    end
  end
from pg_index i
join pg_class c on c.oid = i.indrelid
join pg_class ic on ic.oid = i.indexrelid
join pg_namespace n on n.oid = c.relnamespace
left join pg_constraint con on con.conindid = i.indexrelid and con.contype = 'u'
cross join lateral (
  select count(distinct f.oid) n from pg_constraint f
  where f.contype = 'f' and f.confrelid = c.oid
    and (select array_agg(k.attnum order by k.ord) from unnest(f.conkey) with ordinality k(attnum,ord))
        = (select array_agg(k.attnum order by k.ord) from unnest(i.indkey::int2[]) with ordinality k(attnum,ord) where k.ord <= array_length(f.conkey,1))
) fk
where i.indisunique and not i.indisprimary
  and i.indpred is null
  and c.relkind = 'r'
  and n.nspname not in ('pg_catalog','information_schema','archive')
  and c.relname <> 'users'
  and exists (select 1 from pg_attribute a where a.attrelid=c.oid and a.attname='deleted_at' and a.attnum>0 and not a.attisdropped)
  and (
    c.relname in ('core_dict_items','core_dict_types')
    or (select bool_and(a2.attname in ('code','key','name','username','email','slug'))
          from unnest(i.indkey::int2[]) k
          join pg_attribute a2 on a2.attrelid = c.oid and a2.attnum = k)
  )
order by n.nspname, c.relname;

select E'\n-- ---------- 7. 演示数据清退（按固定 ID，无环境嗅探） ----------\n';
select '-- 置空实现：真实 ID 清单见 database/migrations/20261202000100_scm_purge_demo_seed_data.sql 的 is_prod 分支，
-- 此处改为无条件执行同一批 DELETE，见 30_purge_demo.sql 生成的语句。
';
\o

-- ============================ 20_concurrent.sql ============================
\o /Users/air/TOPEMS/database/hardening/2026-12-15/20_concurrent.sql
select '-- 自动生成，勿手改。索引段：必须 -- no-transaction + CREATE/DROP INDEX CONCURRENTLY。
-- sqlx 迁移首行写：-- no-transaction
SET lock_timeout = ''5s'';

-- ---------- 1. 补 tenant_id 首列索引 ----------
';
select format('CREATE INDEX CONCURRENTLY IF NOT EXISTS idx_%s_%s_tenant ON %I.%I (tenant_id);',
              left(n.nspname,8), left(c.relname,44), n.nspname, c.relname)
from pg_class c
join pg_namespace n on n.oid = c.relnamespace
where c.relkind = 'r'
  and n.nspname not in ('pg_catalog','information_schema','archive')
  and exists (select 1 from pg_attribute a where a.attrelid=c.oid and a.attname='tenant_id' and a.attnum>0 and not a.attisdropped)
  and not exists (
    select 1 from pg_index i
    join pg_attribute a2 on a2.attrelid = i.indrelid and a2.attnum = i.indkey[0]
    where i.indrelid = c.oid and a2.attname = 'tenant_id')
order by n.nspname, c.relname;

select E'\n-- ---------- 2. 审计/日志表复合索引（tenant + 时间倒序） ----------\n';
select format('CREATE INDEX CONCURRENTLY IF NOT EXISTS idx_%s_%s_tenant_created ON %I.%I (tenant_id, created_at DESC);',
              left(n.nspname,8), left(c.relname,38), n.nspname, c.relname)
from pg_class c
join pg_namespace n on n.oid = c.relnamespace
where c.relkind = 'r'
  and n.nspname not in ('pg_catalog','information_schema','archive')
  and c.relname in ('audit_logs','core_login_logs','core_sessions','permission_audit_logs','core_operation_logs')
  and exists (select 1 from pg_attribute a where a.attrelid=c.oid and a.attname='created_at' and a.attnum>0 and not a.attisdropped)
order by 1;

select E'\n-- ---------- 3. 身份列大小写不敏感唯一（先删大小写敏感的旧约束） ----------\n';
select format('ALTER TABLE iam.users DROP CONSTRAINT IF EXISTS %I;', k.conname)
from pg_constraint k
where k.conrelid = 'iam.users'::regclass and k.contype = 'u'
  and (select bool_and(a.attname in ('email','username'))
         from unnest(k.conkey) c join pg_attribute a on a.attrelid=k.conrelid and a.attnum=c);
select format('CREATE UNIQUE INDEX CONCURRENTLY IF NOT EXISTS ux_%s_lower_%s ON %I.%I (lower(%I));',
              left(c.relname,20), a.attname, n.nspname, c.relname, a.attname)
from pg_attribute a
join pg_class c on c.oid = a.attrelid
join pg_namespace n on n.oid = c.relnamespace
where n.nspname = 'iam' and c.relname = 'users'
  and a.attname in ('email','username') and a.attnum > 0 and not a.attisdropped;

select E'\n-- ---------- 4. 删除重复索引（保留唯一/约束支撑的那一个） ----------\n';
with d as (
  select i.indexrelid, i.indrelid, i.indisunique, i.indkey::text k,
         ic.relname iname, n.nspname s, c.relname t,
         con.conname,
         exists (select 1 from pg_depend dp
                  where dp.refclassid = 'pg_constraint'::regclass
                    and dp.refobjid = con.oid
                    and dp.classid = 'pg_constraint'::regclass
                    and dp.objid <> con.oid) fk_dep,
         row_number() over (
           partition by i.indrelid, i.indkey::text
           order by i.indisunique desc, (con.conname is not null) desc, ic.relname
         ) rn
  from pg_index i
  join pg_class c on c.oid = i.indrelid
  join pg_class ic on ic.oid = i.indexrelid
  join pg_namespace n on n.oid = c.relnamespace
  left join pg_constraint con on con.conindid = i.indexrelid
  where i.indpred is null and i.indexprs is null and not i.indisprimary
    and n.nspname not in ('pg_catalog','information_schema','archive')
)
select case
  when d.conname is not null and d.fk_dep
    then format('-- KEEP %I.%I (%s): 唯一约束被外键依赖，保留', d.s, d.t, d.conname)
  when d.conname is not null
    then format('ALTER TABLE %I.%I DROP CONSTRAINT IF EXISTS %I;', d.s, d.t, d.conname)
  else format('DROP INDEX CONCURRENTLY IF EXISTS %I.%I;', d.s, d.iname) end
from d where d.rn > 1
order by d.s, d.t;
select '';
\o
