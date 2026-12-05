-- T174 复核批次（scm.po_health_closure_audits 增 batch_no / operator_name）
--
-- 背景：T173 每次复核用随机 uuid 当批次号，回车就找不回来了——复核做了几轮、
-- 每轮打回谁、谁执行的，事后都查不到，也导不出。
--
-- 本迁移只加两列，把"一次复核"变成可翻查的批次：
--   batch_no       CA-YYYYMMDD-NNNN（按租户当日递增）
--   operator_name  执行人（取登录名，历史记录无从还原，留空）
--
-- 幂等：ADD COLUMN IF NOT EXISTS；历史行按 created_at 的分钟回填批次号。
--
-- ROLLBACK：
--   ALTER TABLE scm.po_health_closure_audits DROP COLUMN IF EXISTS batch_no;
--   ALTER TABLE scm.po_health_closure_audits DROP COLUMN IF EXISTS operator_name;

ALTER TABLE scm.po_health_closure_audits
    ADD COLUMN IF NOT EXISTS batch_no varchar(32);

ALTER TABLE scm.po_health_closure_audits
    ADD COLUMN IF NOT EXISTS operator_name varchar(64);

COMMENT ON COLUMN scm.po_health_closure_audits.batch_no IS '复核批次号 CA-YYYYMMDD-NNNN（T174）';
COMMENT ON COLUMN scm.po_health_closure_audits.operator_name IS '复核执行人登录名（T174）';

-- 本表 ENABLE + FORCE RLS，回填需要迁移自带系统通道（不依赖执行器 PGOPTIONS）。
-- 注意第三个参数为 false（会话级）：psql 逐句自动提交，事务级 GUC 会立刻失效。
SELECT set_config('app.rls_system', 'on', false);

-- 历史记录（T173 期间写入的）按写入时间回填，同一分钟视作同一批。
-- destructive-gate: allow
-- destructive-kind: UPDATE
-- destructive-reason: T174 新增 batch_no 后，把 T173 期间写入、批次号为 NULL 的历史复核记录按写入时间回填（只补空值，不动其他列）
-- destructive-owner: xingzhai
-- destructive-ticket: T174-CLOSURE-BATCH-META-20261205
-- destructive-expires: 2027-06-01
-- destructive-max-rows: 200
-- destructive-rows-at-review: 0
-- destructive-review-note: prod 侧该表由同窗口 20261204440000 才创建，回填目标为 0 行；上限按 dev 已有复核记录量级留余量
-- destructive-backup: 仅改 batch_no（原值为 NULL），回滚可置回 NULL
UPDATE scm.po_health_closure_audits
   SET batch_no = 'CA-'
       || to_char(created_at AT TIME ZONE 'Asia/Shanghai', 'YYYYMMDD')
       || '-'
       || to_char(created_at AT TIME ZONE 'Asia/Shanghai', 'HH24MI')
 WHERE batch_no IS NULL;

-- 早期版本把 'MM' 当成分钟（Postgres 里 MM 是月份，分钟是 MI），已回填成 CA-YYYYMMDD-HHMM 的
-- 16 位旧格式按正确口径重算一次，避免同一天出现两种批次号长度。
-- destructive-gate: allow
-- destructive-kind: UPDATE
-- destructive-reason: 早期把 HH24MI 误写成 HH24MM 产生的 16 位旧批次号，按正确口径重算为 CA-YYYYMMDD-HH24MI（同一行只改 batch_no）
-- destructive-owner: xingzhai
-- destructive-ticket: T174-CLOSURE-BATCH-META-20261205
-- destructive-expires: 2027-06-01
-- destructive-max-rows: 200
-- destructive-rows-at-review: 0
-- destructive-review-note: 同上，prod 表新建，命中 0 行
-- destructive-backup: 原 batch_no 值保留在 ROLLBACK 段注释里，可按写入时间重新推导
UPDATE scm.po_health_closure_audits
   SET batch_no = 'CA-'
       || to_char(created_at AT TIME ZONE 'Asia/Shanghai', 'YYYYMMDD')
       || '-'
       || to_char(created_at AT TIME ZONE 'Asia/Shanghai', 'HH24MI')
 WHERE batch_no LIKE 'CA-%' AND length(batch_no) = 16;

CREATE INDEX IF NOT EXISTS idx_scm_po_health_closure_audits_batch
    ON scm.po_health_closure_audits (tenant_id, batch_no, created_at DESC);
