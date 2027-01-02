-- =============================================================================
-- bootstrap_schemas.sql —— 数据库 schema 的唯一创建入口（由超管执行一次）
--
-- 背景：历史上 74 个迁移文件各自 `CREATE SCHEMA IF NOT EXISTS x;`，这要求迁移角色
-- 持有库级 `CREATE ON DATABASE`（曾被 20261121220000 挡在 finance 上）。本文件把
-- 「建 schema」从迁移里剥离出来：
--   * schema 全部在此预置，且直接 `AUTHORIZATION topems_owner`（迁移角色即属主）；
--   * `scripts/db/apply-pending.sh` 拒绝任何自带 `CREATE SCHEMA` 的迁移文件；
--   * 归位后即可收回 `topems_owner` 的库级 CREATE（见 docs/database/role-ownership.md §10）。
--
-- 用法：psql -d topems -v ON_ERROR_STOP=1 -f database/scripts/bootstrap_schemas.sql
-- 幂等：已存在的 schema 不重建、不改变属主。
-- =============================================================================
\set ON_ERROR_STOP on

CREATE SCHEMA IF NOT EXISTS _sqlx_test AUTHORIZATION topems_owner;
CREATE SCHEMA IF NOT EXISTS ai AUTHORIZATION topems_owner;
CREATE SCHEMA IF NOT EXISTS analytics AUTHORIZATION topems_owner;
CREATE SCHEMA IF NOT EXISTS archive AUTHORIZATION topems_owner;
CREATE SCHEMA IF NOT EXISTS bi AUTHORIZATION topems_owner;
CREATE SCHEMA IF NOT EXISTS communication AUTHORIZATION topems_owner;
CREATE SCHEMA IF NOT EXISTS core AUTHORIZATION topems_owner;
CREATE SCHEMA IF NOT EXISTS crm AUTHORIZATION topems_owner;
CREATE SCHEMA IF NOT EXISTS doc AUTHORIZATION topems_owner;
CREATE SCHEMA IF NOT EXISTS doc_service AUTHORIZATION topems_owner;
CREATE SCHEMA IF NOT EXISTS ehs AUTHORIZATION topems_owner;
CREATE SCHEMA IF NOT EXISTS erp AUTHORIZATION topems_owner;
CREATE SCHEMA IF NOT EXISTS file AUTHORIZATION topems_owner;
CREATE SCHEMA IF NOT EXISTS finance AUTHORIZATION topems_owner;
CREATE SCHEMA IF NOT EXISTS flow AUTHORIZATION topems_owner;
CREATE SCHEMA IF NOT EXISTS gis AUTHORIZATION topems_owner;
CREATE SCHEMA IF NOT EXISTS hrm AUTHORIZATION topems_owner;
CREATE SCHEMA IF NOT EXISTS iam AUTHORIZATION topems_owner;
CREATE SCHEMA IF NOT EXISTS im AUTHORIZATION topems_owner;
CREATE SCHEMA IF NOT EXISTS integration AUTHORIZATION topems_owner;
CREATE SCHEMA IF NOT EXISTS lims AUTHORIZATION topems_owner;
CREATE SCHEMA IF NOT EXISTS mail AUTHORIZATION topems_owner;
CREATE SCHEMA IF NOT EXISTS master_data AUTHORIZATION topems_owner;
CREATE SCHEMA IF NOT EXISTS mes AUTHORIZATION topems_owner;
CREATE SCHEMA IF NOT EXISTS mobile AUTHORIZATION topems_owner;
CREATE SCHEMA IF NOT EXISTS monitor AUTHORIZATION topems_owner;
CREATE SCHEMA IF NOT EXISTS notification AUTHORIZATION topems_owner;
CREATE SCHEMA IF NOT EXISTS pdm AUTHORIZATION topems_owner;
CREATE SCHEMA IF NOT EXISTS plugin_ai AUTHORIZATION topems_owner;
CREATE SCHEMA IF NOT EXISTS plugin_bi AUTHORIZATION topems_owner;
CREATE SCHEMA IF NOT EXISTS plugin_crm AUTHORIZATION topems_owner;
CREATE SCHEMA IF NOT EXISTS plugin_ehs AUTHORIZATION topems_owner;
CREATE SCHEMA IF NOT EXISTS plugin_erp AUTHORIZATION topems_owner;
-- [2026-12-12] plugin_finance 的下线由迁移 20261212051240 承担，这里暂时保留创建：
--   「baseline 快照 + 前向迁移」的演练路径里，基线 dump 的 CREATE SCHEMA 行被过滤掉
--   （schema 唯一创建入口是本文件），而当前锚点 20261209120000 的基线仍含
--   plugin_finance.accounting_subjects。提前删掉这行会让基线导入直接报
--   `schema "plugin_finance" does not exist`（Gate · DB integration tests 的
--   Initialize shared test schema 即为此红）。
--   等 20261212051240 在生产 apply、锚点快照前移到它之后，本行随下一次基线重生一起删除。
CREATE SCHEMA IF NOT EXISTS plugin_finance AUTHORIZATION topems_owner;
CREATE SCHEMA IF NOT EXISTS plugin_gis AUTHORIZATION topems_owner;
CREATE SCHEMA IF NOT EXISTS plugin_hrm AUTHORIZATION topems_owner;
CREATE SCHEMA IF NOT EXISTS plugin_integration AUTHORIZATION topems_owner;
CREATE SCHEMA IF NOT EXISTS plugin_lims AUTHORIZATION topems_owner;
CREATE SCHEMA IF NOT EXISTS plugin_mes AUTHORIZATION topems_owner;
CREATE SCHEMA IF NOT EXISTS plugin_mobile AUTHORIZATION topems_owner;
CREATE SCHEMA IF NOT EXISTS plugin_pdm AUTHORIZATION topems_owner;
CREATE SCHEMA IF NOT EXISTS plugin_pm AUTHORIZATION topems_owner;
CREATE SCHEMA IF NOT EXISTS plugin_portal AUTHORIZATION topems_owner;
CREATE SCHEMA IF NOT EXISTS plugin_qms AUTHORIZATION topems_owner;
CREATE SCHEMA IF NOT EXISTS plugin_report AUTHORIZATION topems_owner;
CREATE SCHEMA IF NOT EXISTS plugin_rs AUTHORIZATION topems_owner;
CREATE SCHEMA IF NOT EXISTS plugin_scm AUTHORIZATION topems_owner;
CREATE SCHEMA IF NOT EXISTS plugin_wms AUTHORIZATION topems_owner;
CREATE SCHEMA IF NOT EXISTS pm AUTHORIZATION topems_owner;
CREATE SCHEMA IF NOT EXISTS portal AUTHORIZATION topems_owner;
CREATE SCHEMA IF NOT EXISTS public AUTHORIZATION topems_owner;
CREATE SCHEMA IF NOT EXISTS qms AUTHORIZATION topems_owner;
CREATE SCHEMA IF NOT EXISTS rd AUTHORIZATION topems_owner;
CREATE SCHEMA IF NOT EXISTS report AUTHORIZATION topems_owner;
CREATE SCHEMA IF NOT EXISTS rs AUTHORIZATION topems_owner;
CREATE SCHEMA IF NOT EXISTS scm AUTHORIZATION topems_owner;
CREATE SCHEMA IF NOT EXISTS shared AUTHORIZATION topems_owner;
CREATE SCHEMA IF NOT EXISTS srm AUTHORIZATION topems_owner;
CREATE SCHEMA IF NOT EXISTS storage AUTHORIZATION topems_owner;
CREATE SCHEMA IF NOT EXISTS ticket AUTHORIZATION topems_owner;
CREATE SCHEMA IF NOT EXISTS tms AUTHORIZATION topems_owner;
CREATE SCHEMA IF NOT EXISTS unified_core AUTHORIZATION topems_owner;
CREATE SCHEMA IF NOT EXISTS wms AUTHORIZATION topems_owner;

-- public 由 PG 初始化时建成、属主是 pg_database_owner；迁移角色在建表前必须拥有它。
-- 本地库此前由 database/scripts/converge_owner.sql 收敛过；新库必须在 bootstrap 里补这一步，
-- 否则 canonical/常规迁移都会因 "permission denied for schema public" 失败。
ALTER SCHEMA public OWNER TO topems_owner;

-- ---------------------------------------------------------------------------
-- 扩展：迁移里用到 vector / uuid-ossp / pgcrypto / pg_trgm / btree_gin / postgis。
-- CREATE EXTENSION 的权限模型不是"一律要超管"，而是看扩展的 trusted 标记：
--   trusted 扩展：任何对库有 CREATE 权限的角色都能装；
--   非 trusted 扩展：只有超管能装。
-- 实测（PG 18）：plpgsql / pgcrypto / uuid-ossp / pg_trgm / btree_gin 均为 trusted；
--              vector / postgis 不是 trusted。
-- 因此下面的判据必须同时看"能不能装"和"当前角色够不够权限"：
--   * 超管跑 bootstrap（CI 的常规路径）→ 全部落地；
--   * 非超管跑（宿主已降权、用迁移角色跑 bootstrap）→ 非 trusted 扩展直接跳过并告警，
--     不再抛 permission denied 把整条作业打成红。这种情况必须由宿主超管在 template1 里预建
--     （CREATE EXTENSION pg_stat_statements; CREATE EXTENSION postgis;），新建库才能继承。
-- 历史教训：2027-01-02 的 #2744 把 topems_test 降权后，ws09 的 Rust Tests 卡在
-- "permission denied to create extension postgis"、ws04 的 Migration 卡在 pg_stat_statements，
-- 根因就是这里的守卫只判 pg_available_extensions 不看权限。
-- ---------------------------------------------------------------------------
CREATE EXTENSION IF NOT EXISTS plpgsql;
CREATE EXTENSION IF NOT EXISTS pgcrypto;
CREATE EXTENSION IF NOT EXISTS "uuid-ossp";
CREATE EXTENSION IF NOT EXISTS pg_trgm;
CREATE EXTENSION IF NOT EXISTS btree_gin;
DO $$
DECLARE
  ext          text;
  available    boolean;
  trusted_ext  boolean;
  is_super     boolean := coalesce(current_setting('is_superuser', true), 'off')::boolean;
BEGIN
  FOREACH ext IN ARRAY ARRAY['vector', 'postgis']
  LOOP
    available   := NULL;
    trusted_ext := NULL;
    SELECT true,
           coalesce((SELECT bool_and(aev.trusted)
                       FROM pg_available_extension_versions aev
                      WHERE aev.name = pae.name), false)
      INTO available, trusted_ext
      FROM pg_available_extensions pae
     WHERE pae.name = ext;

    IF EXISTS (SELECT 1 FROM pg_extension WHERE extname = ext) THEN
      RAISE NOTICE '%：已存在，跳过创建', ext;
    ELSIF available IS NULL THEN
      RAISE NOTICE '跳过 %：当前 PostgreSQL 镜像未提供该扩展', ext;
    ELSIF is_super OR trusted_ext THEN
      EXECUTE format('CREATE EXTENSION IF NOT EXISTS %I', ext);
      RAISE NOTICE '%：已确保安装（is_superuser=%, trusted=%）', ext, is_super, trusted_ext;
    ELSE
      RAISE NOTICE '跳过 %：非 trusted 扩展且当前角色非超管（is_superuser=%）；请由宿主超管在 template1 里预建 CREATE EXTENSION "%";，否则新建库无法继承', ext, is_super, ext;
    END IF;
  END LOOP;
END $$;
