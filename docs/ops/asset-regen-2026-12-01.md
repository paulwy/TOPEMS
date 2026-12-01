# 门禁资产一键重生成（regen-assets）

日期：2026-12-01
入口：`scripts/ci/regen-assets.sh`、`scripts/ci/regen-manifest-append.py`

## 1. 为什么要有它

T95 之后的每一批并行开发都撞同一类红：**代码先走、资产/登记没跟上**。需要人肉补的四个文件是：

| 文件 | 性质 | 原生成入口 |
|---|---|---|
| `database/checksums.txt` | 机械 | `scripts/migration/validate.sh` |
| `database/rls_policy_expected.json` | 机械（迁移链终态） | `gen-rls-policy-snapshot.mjs` / drill |
| `scripts/ci/status-vocabulary-baseline.json` | 机械 | `audit-status-vocabulary.mjs --write-report` |
| `database/migration_manifest.yaml` | **含人工证据** | 只能追加，不能重写 |

麻烦在于并行线各自补一遍：同一条 `20261202000066` 被两个会话各写一份 `pending_forward_patches` 条目（措辞不同、语义相同），合并时必然冲突，解冲突的人还得判断谁对。2026-12-01 的合流就撞了这个（见报告 7.85）。

本脚本把「机械可重生成」的收敛到一个入口，把「半人工」的 manifest 改成**只追加漏登条目**，让冲突退化为「先到者写入、后到者判已登记」。

## 2. 用法

```bash
bash scripts/ci/regen-assets.sh                    # 只读体检（默认），有漂移退 1
bash scripts/ci/regen-assets.sh --write            # 落盘 checksums + manifest 补登 + vocab 基线
bash scripts/ci/regen-assets.sh --write --with-rls # 连 RLS 快照一起刷（走 drill，约 6—8 分钟）
bash scripts/ci/regen-assets.sh rls --rls-dsn 'postgresql://topems_drift@127.0.0.1:5432/<db>'
bash scripts/ci/regen-assets.sh vocab --write      # 只刷一个
```

目标可单独指定：`checksums`、`manifest`、`vocab`、`rls`。默认 `checksums manifest vocab`。

`rls` 不在默认里，因为它的正确来源是「迁移链终态」而不是当前生产库。

## 3. 三条设计约束

**manifest 不做全量重写。** 条目里的 `effect` / `destructive_scan` / `ledger_evidence` 是审计证据，机械重写会把它们洗成模板。`gen-manifest.sh --write` 对此是拒绝的（需 `--force`），本脚本也不走那条路——只用 `regen-manifest-append.py` 往文件末尾追加，既有内容一字不动，且追加条目写明「待人工补写」。

**RLS 快照默认走 drill，不对 prod 取。** 快照的语义是「迁移链终态」。prod 若还有未应用迁移（当前是 `066`—`069` 四条 `to_apply`），对 prod 生成会让快照**回退**——2026-12-01 实测：对 prod 取快照会丢掉 `customers_public_read` 等策略（prod 未应用 `ERP-COMPANY-RLS` 补投批次）。所以 `--rls-dsn` 指向含 `topems_prod` 的目标时脚本会明确警告，默认档走 `run-migration-drill.sh anchor`。

**不新增看板条目。** `--check` 检查的三件事已被现有门禁覆盖（`migration-validate` 管 checksums、`manifest-drift` 管登记、`status-vocab` 管基线），再加一条是重复劳动。真正缺的是「红了之后怎么修」——所以在 `lefthook.yml` 的 `manifest-drift` 与 `status-vocab` 失败分支各加了一行处置命令提示。

## 4. 自证记录（2026-12-01）

| 场景 | 操作 | 结果 |
|---|---|---|
| 基线 | `regen-assets.sh` | `PASS`（manifest/checksums/vocab 三项 OK） |
| 漏登探针 | 放 `20261202000070_zz_regen_probe.sql` | `manifest-append` 报漏登 1 条；`checksums: STALE`（`unregistered_pending=1`）；rc=1 |
| 探针删除 | 同上 | 回绿 rc=0 |
| 自动补登 | 探针对 `regen-manifest-append.py --write` | 末尾追加 7 行模板条目，`git checkout` 可完整回滚 |
| 快照比对 | `rls --rls-dsn postgresql://topems_drift@.../topems_prod` | 正确判 `STALE` 并打出警告（prod 落后于迁移终态） |
| 静态检查 | `shellcheck` / `py_compile` | 0 告警 / 通过 |

## 5. 已知边界

- `regen-manifest-append.py` 只按「`version > 锚点` + 未登记」判定漏登，**不判断迁移是否真的应该前向应用**；`retired` / `excluded` 类条目仍需人工写。
- 自动追加的条目 `destructive_scan` 是占位文案，`apply-forward` 前必须人工复核补写。
- `--check` 的 checksums 判定复用 `gen-manifest.sh --check`，它只看已登记文件的校验和；磁盘上有、manifest 未登记的新文件由 `unregistered_pending` 覆盖，两者合起来才是完整判定。
