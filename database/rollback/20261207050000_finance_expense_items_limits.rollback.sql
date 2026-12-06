-- 回滚：撤销 BUG-033 费用明细与费用限额（20261207050000）
--
-- 影响面：整表删除 finance.expense_approval_items、finance.expense_limits。
--   · expense_approval_items 里既含历史主单补录的「历史数据自动补录」明细，也含上线后真实录入的明细，
--     全部随表消失；主单 finance.expense_approvals 本身不受影响（sum(items)=total 的约束由应用侧保证，
--     回滚后主单 total_amount 仍在，不再有明细行）。
--   · expense_limits 若已在后台维护过限额，同样全部丢失，回滚前需自行导出。
-- 顺序：先删子表再删限额表；两表均为本迁移新建，无外部依赖。
-- 回滚后需同步回退 finance 服务侧明细读写与限额校验代码，否则调用会 42P01（表不存在）。

DROP TABLE IF EXISTS finance.expense_approval_items;
DROP TABLE IF EXISTS finance.expense_limits;
