//! 测试期 DSN 安全守卫。
//!
//! 目的：`#[sqlx::test]` 会在测试体执行前读取进程环境变量 `DATABASE_URL`，
//! 并在其上创建/删除临时数据库。本仓库 `.env` 的 `DATABASE_URL` 指向
//! `topems_prod`，若直接跑测试会打到生产库。因此在测试二进制启动时（早于
//! sqlx 读取 DSN）执行本守卫：
//!
//! 1. 只接受进程环境变量 `TEST_DATABASE_URL`，**绝不**回退到 `DATABASE_URL`；
//! 2. 缺失/为空 → 直接 panic，明确失败；
//! 3. 解析后若命中生产库名/生产角色/生产主机 → 直接 panic，并打印解析值与来源；
//! 4. 校验通过后把 `DATABASE_URL` 覆盖为同一 DSN，保证 sqlx 只连测试库。
//!
//! 用法：在包含 `#[sqlx::test]` 的测试文件模块级调用一次
//! `topems_test_support::sqlx_dsn_guard!();`。

use std::fs::{File, OpenOptions};
use std::sync::Once;

const ENV_KEY: &str = "TEST_DATABASE_URL";
const SOURCE: &str = "进程环境变量 TEST_DATABASE_URL";

static INIT: Once = Once::new();

/// 夹具 DDL 的跨进程串行锁键（PG 侧 advisory lock 与文件锁共用同一语义）。
///
/// `0x746f70656d73_0001` = ASCII `"topems"` + 序号 1，避免与仓库其他 advisory key 相撞。
pub const FIXTURE_DDL_LOCK_KEY: i64 = 0x746f_7065_6d73_0001;

/// 夹具建表串行锁（**跨进程**，2026-12-22 起改用 `flock(2)` 文件锁）。
///
/// 背景：多套 DB 测试夹具冷启动时会并发 `CREATE SCHEMA/TABLE IF NOT EXISTS`，
/// 争抢系统目录唯一索引（`pg_namespace_nspname_index` / `pg_type_typname_nsp_index`），
/// 撞 23505。`IF NOT EXISTS` 在并发下并不可重入：存在性检查与目录插入之间有竞态。
///
/// nextest 把**每个用例放进独立进程**，进程内的 `tokio::sync::Mutex` 因此完全失效
/// （CI run 50908800914 的 `b3_collection_db_tests` 就是这样 3/24334 失败）。
/// 本锁改为跨进程文件锁：
///
/// - 锁文件默认 `/tmp/topems-fixture-ddl.lock`，可用环境变量 `TOPEMS_FIXTURE_LOCK` 覆盖；
/// - `File::lock()` 底层是 `flock` 独占锁，**进程退出或句柄 Drop 时由内核自动释放**，
///   不会像「创建标记文件」方案那样在进程被 kill 后留下死锁残留；
/// - 同一宿主上的所有 nextest 进程（以及 `cargo test` 的多线程）由此串行执行建表段；
///   表建好后 `IF NOT EXISTS` 走只读路径，不再抢系统目录。
///
/// 调用方写法保持不变：
/// `let _fixture_guard = topems_test_support::fixture_lock().lock().await;`
///
/// 第二层（可选）：需要 PG 侧也串行时，在事务里
/// `SELECT pg_advisory_xact_lock($1)` 绑定 [`FIXTURE_DDL_LOCK_KEY`]，事务提交自动释放。
/// `svc/finance/src/services/finance/collection.rs` 的 `ensure_tables` 两层都用了。
///
/// # 注意
///
/// 锁不可重入：同一任务内嵌套调用 `lock()` 会自锁死（与此前的进程内 Mutex 行为一致）。
pub struct FixtureLock;

/// [`FixtureLock::lock`] 返回的守卫；Drop 时释放 flock。
#[derive(Debug)]
#[must_use = "锁守卫要绑定到变量、并在建表段结束后才 Drop，否则锁立即释放"]
pub struct FixtureLockGuard {
    _file: File,
}

/// 返回夹具建表锁句柄，用法：`let _guard = fixture_lock().lock().await;`
pub fn fixture_lock() -> FixtureLock {
    FixtureLock
}

impl FixtureLock {
    /// 取跨进程独占锁，阻塞直到拿到为止。
    ///
    /// 阻塞等待放到 `spawn_blocking`，不占用 async worker 线程。
    pub async fn lock(&self) -> FixtureLockGuard {
        let path = std::env::var("TOPEMS_FIXTURE_LOCK")
            .ok()
            .map(|v| v.trim().to_string())
            .filter(|v| !v.is_empty())
            .unwrap_or_else(|| "/tmp/topems-fixture-ddl.lock".to_string());

        let file = tokio::task::spawn_blocking(move || {
            let f = OpenOptions::new()
                .create(true)
                .read(true)
                .write(true)
                .truncate(false)
                .open(&path)
                .unwrap_or_else(|e| panic!("[fixture-lock] 打不开锁文件 {path}: {e}"));
            f.lock()
                .unwrap_or_else(|e| panic!("[fixture-lock] 对 {path} 加 flock 失败: {e}"));
            f
        })
        .await
        .expect("[fixture-lock] spawn_blocking 任务失败（panic 或 runtime 已关闭）");

        FixtureLockGuard { _file: file }
    }
}

/// 解析后的测试 DSN 关键字段。
#[derive(Debug, Clone)]
pub struct TestDsn {
    pub raw: String,
    pub user: String,
    pub host: String,
    pub port: String,
    pub database: String,
}

/// 供测试文件直接复用：返回已校验的 `TEST_DATABASE_URL` 原始值。
pub fn test_database_url() -> String {
    ensure_test_dsn();
    std::env::var(ENV_KEY)
        .ok()
        .filter(|v| !v.trim().is_empty())
        .unwrap_or_else(|| panic_missing())
}

/// 供「有测试库则跑、无则跳过」的测试使用：未设置 `TEST_DATABASE_URL` 时返回 `None`；
/// 设置时与 [`ensure_test_dsn`] 同样校验生产特征并覆盖 `DATABASE_URL`。
///
/// 与 [`test_database_url`] 的区别只在于缺失时跳过而非 panic，**不会**回退到 `DATABASE_URL`。
pub fn try_test_database_url() -> Option<String> {
    let raw = std::env::var(ENV_KEY)
        .ok()
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty())?;
    validate_and_apply(&raw);
    Some(raw)
}

/// 幂等地执行一次 DSN 校验，并强制覆盖 `DATABASE_URL`。
pub fn ensure_test_dsn() {
    INIT.call_once(|| {
        let raw = std::env::var(ENV_KEY)
            .ok()
            .map(|v| v.trim().to_string())
            .filter(|v| !v.is_empty())
            .unwrap_or_else(|| panic_missing());

        validate_and_apply(&raw);
    });
}

fn validate_and_apply(raw: &str) {
    let dsn = parse_dsn(raw).unwrap_or_else(|reason| {
        panic!(
            "[test-dsn] 拒绝启动：无法解析 {SOURCE}（{reason}）。\n  实际值：{}\n  期望形如：postgres://topems_test_runner@localhost:5432/topems_test_runner",
            mask_dsn(raw)
        )
    });

    if let Some(hit) = production_hit(&dsn) {
        panic!(
            "[test-dsn] 拒绝连接生产环境：{SOURCE} 命中生产特征（{hit}）。\n  \
             来源：{SOURCE}\n  实际值：{}\n  解析结果：user={} host={} port={} database={}\n  \
             请把 TEST_DATABASE_URL 指向专用测试库（例如 topems_test_runner），测试不会回退到 DATABASE_URL。",
            mask_dsn(raw),
            dsn.user,
            dsn.host,
            dsn.port,
            dsn.database
        );
    }

    if dsn.database.eq_ignore_ascii_case("topems") {
        eprintln!(
            "[test-dsn] 警告：{SOURCE} 指向开发库 `{}`，建议改用专用测试库（如 topems_test_runner）。",
            dsn.database
        );
    }

    std::env::set_var("DATABASE_URL", raw);
    eprintln!(
        "[test-dsn] DATABASE_URL ← {SOURCE}（user={} host={} port={} database={}）",
        dsn.user, dsn.host, dsn.port, dsn.database
    );
}

fn panic_missing() -> ! {
    panic!(
        "[test-dsn] 拒绝启动：{SOURCE} 未设置或为空。\n  \
         #[sqlx::test] 只允许使用 TEST_DATABASE_URL，不会回退到 DATABASE_URL（后者可能指向生产库）。\n  \
         示例：export TEST_DATABASE_URL=postgres://topems_test_runner@localhost:5432/topems_test_runner"
    )
}

fn parse_dsn(raw: &str) -> Result<TestDsn, String> {
    let rest = raw
        .strip_prefix("postgres://")
        .or_else(|| raw.strip_prefix("postgresql://"))
        .ok_or_else(|| "scheme 不是 postgres:// 或 postgresql://".to_string())?;

    let (authority, path) = rest
        .split_once('/')
        .ok_or_else(|| "缺少 /database".to_string())?;
    let (userinfo, hostport) = authority.rsplit_once('@').unwrap_or(("", authority));
    let user = userinfo.split(':').next().unwrap_or("").to_string();
    let (host, port) = hostport.rsplit_once(':').unwrap_or((hostport, "5432"));
    let database = path.split('?').next().unwrap_or("");

    if database.is_empty() {
        return Err("database 名为空".to_string());
    }
    if host.is_empty() {
        return Err("host 为空".to_string());
    }

    Ok(TestDsn {
        raw: raw.to_string(),
        user,
        host: host.to_string(),
        port: port.to_string(),
        database: database.to_string(),
    })
}

fn production_hit(dsn: &TestDsn) -> Option<String> {
    let db = dsn.database.to_ascii_lowercase();
    if db == "topems_prod"
        || db.starts_with("topems_prod_")
        || db.ends_with("_prod")
        || db == "prod"
        || db == "production"
    {
        return Some(format!("database={}", dsn.database));
    }

    let user = dsn.user.to_ascii_lowercase();
    if user == "topems_prod" || user == "prod" {
        return Some(format!("user={}", dsn.user));
    }

    let host = dsn.host.to_ascii_lowercase();
    if host == "192.168.110.115" || host.contains("prod") {
        return Some(format!("host={}", dsn.host));
    }

    None
}

/// 隐藏 DSN 中的密码，避免 panic 信息泄露凭据。
fn mask_dsn(raw: &str) -> String {
    let Some(scheme_end) = raw.find("://") else {
        return "<无法解析>".to_string();
    };
    let head = &raw[..scheme_end + 3];
    let rest = &raw[scheme_end + 3..];
    let Some((authority, tail)) = rest.split_once('/') else {
        return raw.to_string();
    };
    let masked = match authority.rsplit_once('@') {
        Some((userinfo, hostport)) => match userinfo.split_once(':') {
            Some((user, _)) => format!("{user}:***@{hostport}"),
            None => authority.to_string(),
        },
        None => authority.to_string(),
    };
    format!("{head}{masked}/{tail}")
}

/// 判定「本次进程只做用例枚举」——cargo test / nextest 列清单时会以
/// `<test-bin> --list [--format terse]` 形式执行测试二进制。
///
/// 枚举阶段不执行任何用例、不连任何库，守卫在这里 panic 会把「列清单」判成失败
/// （2026-12-27 实测：Rust Tests 的 `Run unit tests with nextest (no database required)`
/// 步一旦拿不到 TEST_DATABASE_URL，nextest 列 `topems-finance` 的清单即 SIGABRT，
/// 整步 1h21m 后判红，`Heavy Verdict` 连带红）。
#[cfg(any(target_os = "linux", test))]
fn cmdline_has_list_flag(cmdline: &[u8]) -> bool {
    cmdline
        .split(|b| *b == 0)
        .any(|arg| arg == b"--list" || arg == b"--list-tests")
}

#[cfg(any(target_os = "linux", target_os = "android"))]
fn is_list_only_invocation() -> bool {
    // init_array 阶段 std 的 args 尚未初始化，直接读 /proc/self/cmdline（NUL 分隔）。
    // 读不到 /proc（极少见）时退回保守行为：当作要跑用例，保持原有 panic。
    std::fs::read("/proc/self/cmdline").is_ok_and(|bytes| cmdline_has_list_flag(&bytes))
}

#[cfg(any(target_os = "macos", target_os = "ios"))]
fn is_list_only_invocation() -> bool {
    // 实测 macOS 上 init_array 阶段 `std::env::args_os()` 可用。
    std::env::args_os().any(|a| a == "--list" || a == "--list-tests")
}

#[cfg(not(any(
    target_os = "linux",
    target_os = "android",
    target_os = "macos",
    target_os = "ios"
)))]
fn is_list_only_invocation() -> bool {
    // 其它平台无可靠取证手段：保持原有 fail-closed 语义。
    false
}

/// 测试二进制启动期入口（由 `sqlx_dsn_guard!()` 放入 init_array）。
#[doc(hidden)]
pub extern "C" fn __sqlx_dsn_guard_entry() {
    if is_list_only_invocation() {
        return;
    }
    ensure_test_dsn();
}

/// 在测试文件模块级调用，确保本二进制启动时先执行 DSN 守卫。
///
/// 必须放在包含 `#[sqlx::test]` 的同一个测试目标（integration test 文件）里，
/// 且要在任何测试执行前完成链接。
#[macro_export]
macro_rules! sqlx_dsn_guard {
    () => {
        #[cfg(any(target_os = "linux", target_os = "android"))]
        #[link_section = ".init_array"]
        #[used]
        static TOPEMS_SQLX_DSN_GUARD: extern "C" fn() = $crate::__sqlx_dsn_guard_entry;

        #[cfg(any(target_os = "macos", target_os = "ios"))]
        #[link_section = "__DATA,__mod_init_func"]
        #[used]
        static TOPEMS_SQLX_DSN_GUARD: extern "C" fn() = $crate::__sqlx_dsn_guard_entry;

        #[cfg(windows)]
        #[link_section = ".CRT$XCU"]
        #[used]
        static TOPEMS_SQLX_DSN_GUARD: extern "C" fn() = $crate::__sqlx_dsn_guard_entry;
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_standard_dsn() {
        let d = parse_dsn(
            "postgres://topems_test_runner@localhost:5433/topems_test_runner?sslmode=disable",
        )
        .expect("should parse");
        assert_eq!(d.user, "topems_test_runner");
        assert_eq!(d.host, "localhost");
        assert_eq!(d.port, "5433");
        assert_eq!(d.database, "topems_test_runner");
    }

    #[test]
    fn rejects_production_database() {
        let d =
            parse_dsn("postgres://topems_test_runner@localhost:5432/topems_prod").expect("parse");
        assert!(production_hit(&d).is_some());
    }

    #[test]
    fn accepts_runner_database() {
        let d = parse_dsn("postgres://topems_test_runner@localhost:5432/topems_test_runner")
            .expect("parse");
        assert!(production_hit(&d).is_none());
    }

    #[test]
    fn masks_password() {
        let out = mask_dsn("postgres://topems:topems_secret@localhost:5432/topems");
        assert!(!out.contains("topems_secret"));
        assert!(out.contains("topems:***@localhost:5432/topems"));
    }
}

#[cfg(test)]
mod fixture_lock_tests {
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Arc;

    use super::{cmdline_has_list_flag, fixture_lock, FIXTURE_DDL_LOCK_KEY};

    /// 同一锁文件上的并发取锁必须互斥（这是 nextest 跨进程串行的进程内等价验证）。
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn fixture_lock_serializes_concurrent_tasks() {
        let active = Arc::new(AtomicUsize::new(0));
        let max_seen = Arc::new(AtomicUsize::new(0));
        let mut handles = Vec::new();

        for _ in 0..6 {
            let active = Arc::clone(&active);
            let max_seen = Arc::clone(&max_seen);
            handles.push(tokio::spawn(async move {
                let _guard = fixture_lock().lock().await;
                let now = active.fetch_add(1, Ordering::SeqCst) + 1;
                max_seen.fetch_max(now, Ordering::SeqCst);
                tokio::time::sleep(std::time::Duration::from_millis(40)).await;
                active.fetch_sub(1, Ordering::SeqCst);
            }));
        }

        for h in handles {
            h.await.expect("并发取锁任务不应 panic");
        }
        assert_eq!(
            max_seen.load(Ordering::SeqCst),
            1,
            "同一锁文件必须互斥：任何时刻只允许 1 个持有者"
        );
    }

    /// 「只做枚举」的判据：精确匹配 `--list` / `--list-tests`，不做子串/前缀匹配。
    #[test]
    fn cmdline_detects_list_flag() {
        assert!(cmdline_has_list_flag(b"bin\0--list\0"));
        assert!(cmdline_has_list_flag(b"bin\0--list\0--format\0terse\0"));
        assert!(cmdline_has_list_flag(b"bin\0--list-tests"));
        // 过滤器参数里带 list 字样不能算枚举
        assert!(!cmdline_has_list_flag(
            b"bin\0prepayment_voucher_db_tests\0"
        ));
        assert!(!cmdline_has_list_flag(b"bin\0--list-all\0"));
        assert!(!cmdline_has_list_flag(b"bin\0--listfoo\0"));
        assert!(!cmdline_has_list_flag(b"bin\0"));
    }

    /// 锁键是跨模块/跨层共享的契约值，改动会同时影响 PG 侧 advisory lock。
    #[test]
    fn fixture_ddl_lock_key_is_stable() {
        assert_eq!(FIXTURE_DDL_LOCK_KEY, 0x746f_7065_6d73_0001);
    }
}
