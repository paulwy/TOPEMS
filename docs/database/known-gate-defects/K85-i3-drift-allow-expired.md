# K85 `migration-immutability` 的 10 条 I3 漂移登记 2026-12-31 集体到期 — OPEN（2027-01-02 登记）

- **状态**：OPEN
- **登记日期**：2027-01-02
- **现象**：有库环境下跑 `scripts/ci/check-migration-immutability.py`，报 10 条
  `I3 漂移登记已过期：<版本>（<文件>）expires=2026-12-31，请回滚内容或续期并写明原因`：

  ```
  20261208080000_notification_groups_topics.sql
  20261208090000_notification_digest_scheduled.sql
  20261208100000_notification_webhooks.sql
  20261208110000_notification_providers.sql
  20261208130000_notification_bulk_tasks.sql
  20261208490000_contract_type_monitor_type_codes.sql
  20261208500000_rs_experiments_status_codes.sql
  20261208510000_supplier_product_category_codes.sql
  20261208520000_process_flow_unit_codes.sql
  20261208530000_pdm_unit_codes.sql
  ```

- **根因**：#987 这批迁移在**生产已按原始 PR 字节应用**之后被改成幂等形态（`ALTER TABLE … ADD CONSTRAINT`
  改为 `DO $$ … IF NOT EXISTS … $$`），文件字节变化 → 登记为 checksum 漂移
  （`scripts/ci/migration-checksum-drift-allow.json`，ticket `#987`），到期日一律 `2026-12-31`。
  该期限已过，而登记既未核销也未续期。

- **判定法**：带 DSN 时上面那 10 条 `I3 … 已过期`就是本条；**不带 DSN 时该门禁 SKIP**——
  这条缺陷因此在本地与 CI 常态里隐身 20+ 天（「SKIP 不算红，也不等于跑过」的实例）。
  只报 `I3 已过期`、不报 I1/I2 时，说明迁移字节相对基线的改动本来就有登记，缺的只是时效。

- **处置**：
  - 核销（正路）：按登记里写的路径收口——以生产基线重建，或跑一次 `sqlx` 全量校验后删掉这 10 条登记。
    不得回退已应用字节。
  - 续期（过渡）：改 `scripts/ci/migration-checksum-drift-allow.json` 的 `expires`，并在 `reason` 里
    写明「未核销原因 + 核销计划」；10 条同批，不要只续一条。
  - **核销后必须给这条门禁接线**（2027-01-02 复核补充）：全仓 `.github/workflows/` 对
    `check-migration-immutability` **零引用**，它只有两个执行点——lefthook `pre-push`（`glob` 限
    `database/migrations/**` 等 4 类路径，且无 DSN 即 SKIP）与 `run-gate-selftests.sh` 的 `--selftest`
    （只验判据逻辑，不连库）。所以平了账却不接线，等于让它继续隐身；接线必须带只读 DSN。
    **顺序不能反**：先接线后平账，10 条过期会立刻把每个 PR 判红。
  - 本地复现（2027-01-02 实测）：夹具库刷到仓库 head + 只读角色，然后给 4 个 DSN 变量：

    ```bash
    bash scripts/migration/apply-forward.sh --dsn "dbname=topems_gate_head" --anchor 20261221205007
    psql -d topems_gate_head -c "create role topems_gate_ro login password '<pw>' nosuperuser" \
         -c "grant pg_read_all_data to topems_gate_ro"
    DSN="postgresql://topems_gate_ro:<pw>@127.0.0.1:5432/topems_gate_head"
    DATABASE_URL=$DSN TOPEMS_AUDIT_DSN=$DSN MIGRATION_DRIFT_DB_URL=$DSN RLS_POLICY_DB_URL=$DSN \
      python3 scripts/ci/check-migration-immutability.py
    ```

    两个必须先知道的坑：① socket peer 认证形态的 DSN（`dbname=… host=/tmp`）会被归一成纯 socket 并
    **丢掉 dbname**，`psql` 于是连到与 OS 用户同名的库；② 用超级用户连接会被 `ledger-ddl-drift` 硬拒
    （`MIGRATION_DRIFT_ALLOW_SUPERUSER=1` 只许本地演练，CI 不得设置）。所以必须用带口令的只读角色。

- **边界**：本条**不是**迁移内容错误，也**不是**判据错——判据按设计只在有库时生效，且过期即红是对的。
  不得为变绿去删登记或放宽 `check-migration-immutability.py`。日常发布走
  `scripts/db/apply-pending.sh`（按 version 跳过、不校验 checksum），因此不会因此中断；会在
  直接 `sqlx migrate run` 时于首个漂移版本报 `previously applied but modified`。

  但**不能据此说「只影响 pre-push」**：同一份 I3 登记表被 `scripts/ci/check-prod-ledger-drift.py`
  共用（`load_allow()` 注释即写明「与 check-migration-immutability.py 共用」）。该脚本的判据是
  「已登记且 `expires` 未过 → 归『已登记漂移』只 WARN；**过期 → 重新判红**」（见文件头 `:43` 的
  口径说明与 `:268` 的比较逻辑）。也就是说发布前的生产账本只读巡检同样会因此判红，不是 WARN。

- **关联**：ticket `#987`；核销跟踪 issue #2800；登记文件 `scripts/ci/migration-checksum-drift-allow.json`；
  门禁 `scripts/ci/check-migration-immutability.py`（lefthook `migration-immutability`）；
  发现于 2027-01-02 的本地 DB 门禁真跑（11 条 DB 门禁 10 绿 1 红）。
