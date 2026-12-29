-- =============================================================
-- E2E 管理员种子（幂等，仅用于 CI / 本地 e2e 库）
-- -------------------------------------------------------------
-- 背景：2026-12-03 起 E2E 起库改为基线恢复（scripts/migration/rebuild-from-baseline.sh）。
--   database/baseline/baseline_<anchor>_data.sql.gz 只带 10 张「参考数据」表
--   （core_permissions / core_role_permissions / core_roles / core_tenants /
--     core_menus / core_menu_groups / finance currencies …），按 PII 口径
--   刻意不含任何用户行；而空库全链重放时代，admin 是由 migrations 里
--   public.core_users 的种子带进来的。基线路径下这个用户不存在，
--   于是 /api/core/iam/auth/login 直接 401，E2E auth spec 全挂。
--   这里显式补一条管理员，凭据与 tests/e2e/helpers 的默认值对齐：
--   E2E_USERNAME=admin / E2E_PASSWORD=admin123。
--
-- 密码哈希为 bcrypt(admin123)，静态字面量：bcrypt 自带盐与版本，可直接校验。
-- 安全：本文件只在目标库名含 verify/test/tmp/mig/baseline 时使用；
--       workflow 固定 --db topems_e2e_baseline，绝不指向生产库。
-- =============================================================

-- 幂等写入：基线恢复后 iam.users 的唯一性由函数索引
-- ux_users_lower_username UNIQUE (lower(username)) 承担，按 username 做冲突推断
-- 匹配不到该索引（表达式索引），因此改为显式 UPDATE + 条件 INSERT。
UPDATE iam.users SET
    password_hash = '$2b$10$ECWlEOw87Lufej1.C7HgeOtjy/N.bvp477vRJhfza5zlLJsjODj/2',
    status = 'active',
    email_verified = true,
    is_active = true,
    is_superuser = true,
    deleted_at = NULL,
    failed_login_attempts = 0,
    locked_until = NULL,
    updated_at = now()
WHERE lower(username) = lower('admin');

INSERT INTO iam.users (
    username, email, password_hash, full_name,
    status, email_verified, is_active, is_superuser
)
SELECT 'admin', 'admin@e2e.local', '$2b$10$ECWlEOw87Lufej1.C7HgeOtjy/N.bvp477vRJhfza5zlLJsjODj/2', 'E2E Administrator', 'active', true, true, true
WHERE NOT EXISTS (SELECT 1 FROM iam.users WHERE lower(username) = lower('admin'))
ON CONFLICT DO NOTHING;

-- 角色绑定：登录后的权限集合取自 core_user_roles → core_roles(name='admin')
INSERT INTO public.core_user_roles (user_id, role_id)
SELECT u.id, r.id
FROM iam.users u
CROSS JOIN public.core_roles r
WHERE lower(u.username) = lower('admin')
  AND r.name = 'admin'
  AND r.deleted_at IS NULL
ON CONFLICT DO NOTHING;

-- -------------------------------------------------------------
-- 普通操作员：tests/e2e/helpers/auth.ts 的 TEST_USERS.operator
-- 默认 operator / operator123（E2E_OPERATOR_USER/PASS 可覆盖）。
-- tests/e2e/tests/auth.spec.ts 有「operator user can log in」用例，
-- 基线库没有该用户会导致该用例 401 失败。
-- 绑定 tenant_admin（非 superuser，权限足够进 dashboard）。
-- 密码哈希为 bcrypt(operator123)。
-- -------------------------------------------------------------
-- 幂等写入：基线恢复后 iam.users 的唯一性由函数索引
-- ux_users_lower_username UNIQUE (lower(username)) 承担，按 username 做冲突推断
-- 匹配不到该索引（表达式索引），因此改为显式 UPDATE + 条件 INSERT。
UPDATE iam.users SET
    password_hash = '$2b$10$UJUGTbFuZa.6e.jD9tHFLe6o79qDgBb27R4RnjRrxvtu1KpLJd0GO',
    status = 'active',
    email_verified = true,
    is_active = true,
    is_superuser = false,
    deleted_at = NULL,
    failed_login_attempts = 0,
    locked_until = NULL,
    updated_at = now()
WHERE lower(username) = lower('operator');

INSERT INTO iam.users (
    username, email, password_hash, full_name,
    status, email_verified, is_active, is_superuser
)
SELECT 'operator', 'operator@e2e.local', '$2b$10$UJUGTbFuZa.6e.jD9tHFLe6o79qDgBb27R4RnjRrxvtu1KpLJd0GO', 'E2E Operator', 'active', true, true, false
WHERE NOT EXISTS (SELECT 1 FROM iam.users WHERE lower(username) = lower('operator'))
ON CONFLICT DO NOTHING;

INSERT INTO public.core_user_roles (user_id, role_id)
SELECT u.id, r.id
FROM iam.users u
CROSS JOIN public.core_roles r
WHERE lower(u.username) = lower('operator')
  AND r.name = 'tenant_admin'
  AND r.deleted_at IS NULL
ON CONFLICT DO NOTHING;

-- -------------------------------------------------------------
-- 冒烟/流程型 spec 的默认账号：apps/web/e2e/ui 多个 spec（tms-shipment、
-- navigation、auth、export-deep、mobile 等）仍以 test_admin / admin123 登录，
-- 基线不含用户行时这些 spec 在 beforeEach 就 401 挂掉。
-- 这里按超管建同名账号（与 admin 同权限），避免逐个 spec 改账号口径。
-- 密码哈希同 admin123。
-- -------------------------------------------------------------
-- 幂等写入：基线恢复后 iam.users 的唯一性由函数索引
-- ux_users_lower_username UNIQUE (lower(username)) 承担，按 username 做冲突推断
-- 匹配不到该索引（表达式索引），因此改为显式 UPDATE + 条件 INSERT。
UPDATE iam.users SET
    password_hash = '$2b$10$ECWlEOw87Lufej1.C7HgeOtjy/N.bvp477vRJhfza5zlLJsjODj/2',
    status = 'active',
    email_verified = true,
    is_active = true,
    is_superuser = true,
    deleted_at = NULL,
    failed_login_attempts = 0,
    locked_until = NULL,
    updated_at = now()
WHERE lower(username) = lower('test_admin');

INSERT INTO iam.users (
    username, email, password_hash, full_name,
    status, email_verified, is_active, is_superuser
)
SELECT 'test_admin', 'test_admin@e2e.local', '$2b$10$ECWlEOw87Lufej1.C7HgeOtjy/N.bvp477vRJhfza5zlLJsjODj/2', 'E2E Test Admin', 'active', true, true, true
WHERE NOT EXISTS (SELECT 1 FROM iam.users WHERE lower(username) = lower('test_admin'))
ON CONFLICT DO NOTHING;

INSERT INTO public.core_user_roles (user_id, role_id)
SELECT u.id, r.id
FROM iam.users u
CROSS JOIN public.core_roles r
WHERE lower(u.username) = lower('test_admin')
  AND r.name = 'admin'
  AND r.deleted_at IS NULL
ON CONFLICT DO NOTHING;
