//! 构建期注入「构建身份」，供 `/api/info` 自报。
//!
//! 为什么要有这个文件：发布账本（`ops/release-ledger.jsonl`）里的 `commit` 一向来自包内
//! `VERSION` 文件——那是「air 认为它打了什么」，从来没有和「进程实际在跑什么」对过账。
//! 于是「新版到底有没有上线」只能靠业务数字反推（2026-12-19 复验财务看板 12 个 0 时，
//! 就只能这么猜）。构建身份进二进制之后，`install-release.sh` 可以拿运行时的 `sha`
//! 与包内 `commit` 直接比对，不一致即回滚。
//!
//! 纪律：拿不到提交号时**不写 `unknown`，也不猜**——所有身份变量置空，让
//! `BuildInfo::current()` 返回 `None`，`/api/info` 干脆不带 `build` 字段。
//! 「必须有身份」这点不在这里强制，而是放在两处真正起作用的地方：
//!   1. `scripts/release/install-release.sh` 的安装自证（生产上跑的东西必须有身份）；
//!   2. `scripts/ci/check-build-identity.mjs` 的门禁（仓库里不许出现假身份）。
//!
//! 为什么不在这里 panic：拿不到 git 元数据的编译场景是常态，且与身份无关的开发不该被挡住。
//! 典型三种：Windows 建的 worktree 在 WSL 里 `.git` 存的是 `D:/...` 盘符路径，git 直接
//! rc=128 且无任何输出；无 `.git` 的 CI checkout 与镜像构建；以及只解包源码的离线编译。

use std::env;
use std::process::Command;

/// 取第一个非空环境变量（CI / Docker 用注入值，优先于本地 git）
fn first_env(keys: &[&str]) -> Option<String> {
    for k in keys {
        if let Ok(v) = env::var(k) {
            let t = v.trim();
            if !t.is_empty() {
                return Some(t.to_string());
            }
        }
    }
    None
}

/// 跑一条 git 命令，失败/无输出都返回 None
fn git(args: &[&str]) -> Option<String> {
    let out = Command::new("git").args(args).output().ok()?;
    if !out.status.success() {
        return None;
    }
    let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if s.is_empty() {
        None
    } else {
        Some(s)
    }
}

/// 提交号合法性：7–40 位十六进制
fn is_sha(s: &str) -> bool {
    let n = s.chars().count();
    (7..=40).contains(&n) && s.chars().all(|c| c.is_ascii_hexdigit())
}

/// 把 Unix 秒格式化成 RFC3339（UTC，秒精度）。
///
/// 不用 chrono：build script 拿依赖要额外的 `[build-dependencies]`，这段换算不到 30 行，
/// 自带更省事。算法是 Howard Hinnant 的 days_from_civil 逆运算。
fn rfc3339_utc(epoch: i64) -> String {
    let days = epoch.div_euclid(86_400);
    let secs = epoch.rem_euclid(86_400);
    let (y, m, d) = civil_from_days(days);
    let hh = secs / 3_600;
    let mm = (secs % 3_600) / 60;
    let ss = secs % 60;
    format!("{y:04}-{m:02}-{d:02}T{hh:02}:{mm:02}:{ss:02}Z")
}

fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if m <= 2 { y + 1 } else { y };
    (
        year,
        u32::try_from(m).unwrap_or(1),
        u32::try_from(d).unwrap_or(1),
    )
}

fn main() {
    // 只在「身份要靠 git 现取」时才盯 HEAD：那意味着身份是本地产物，提交变了就必须重算，
    // 否则增量构建会报出上一个提交号。
    // 反过来，发布/CI 显式注入了 TOPEMS_BUILD_SHA（fastlane、docker build），身份来自环境变量，
    // 盯 .git 只会让每次提交都重建 shared-core 及其全部下游 —— 那是本仓明令避免的全量编译。
    // WSL 里从 Windows 建的 worktree 编时 `.git` 是盘符路径、git 取不到 HEAD，此处也就不产生
    // 监视点（路径不存在），同样不会触发重建风暴。
    if first_env(&["TOPEMS_BUILD_SHA", "GIT_SHA", "GITHUB_SHA"]).is_none() {
        for p in [
            "../../.git/HEAD",
            "../../.git/refs",
            "../../.git/packed-refs",
        ] {
            println!("cargo:rerun-if-changed={p}");
        }
    }
    for k in [
        "TOPEMS_BUILD_SHA",
        "GIT_SHA",
        "GITHUB_SHA",
        "TOPEMS_BUILD_REF",
        "TOPEMS_BUILD_DIRTY",
        "SOURCE_DATE_EPOCH",
    ] {
        println!("cargo:rerun-if-env-changed={k}");
    }

    let sha = match first_env(&["TOPEMS_BUILD_SHA", "GIT_SHA", "GITHUB_SHA"])
        .or_else(|| git(&["rev-parse", "HEAD"]))
    {
        Some(v) if is_sha(&v) => v,
        Some(v) => {
            // 注入值不像提交号：不猜、也不截断成"看起来对"的样子，按缺失处理
            println!(
                "cargo:warning=TOPEMS 构建身份：注入的提交号不合法（要求 7–40 位十六进制），\
                 已按「无身份」编译，/api/info 将不报 build。实际值长度 {}。",
                v.chars().count()
            );
            String::new()
        }
        None => {
            println!(
                "cargo:warning=TOPEMS 构建身份：没有 TOPEMS_BUILD_SHA / GIT_SHA / GITHUB_SHA，\
                 `git rev-parse HEAD` 也不可用（跨 OS worktree、无 .git 的 checkout 都会这样）。\
                 本次编译不带构建身份，/api/info 将不报 build；\
                 install-release.sh 会拒绝安装这样的包。要带上身份请设 TOPEMS_BUILD_SHA=<40 位 sha>。"
            );
            String::new()
        }
    };

    let short_sha: String = sha.chars().take(9).collect();
    let ref_name = if sha.is_empty() {
        String::new()
    } else {
        first_env(&["TOPEMS_BUILD_REF"])
            .or_else(|| git(&["describe", "--tags", "--exact-match"]))
            .or_else(|| git(&["rev-parse", "--abbrev-ref", "HEAD"]))
            .unwrap_or_default()
    };

    // 无身份时 dirty 恒为 false：没有提交号，"脏不脏"没有参照物，报 true 只会误导
    let dirty = if sha.is_empty() {
        false
    } else {
        match first_env(&["TOPEMS_BUILD_DIRTY"]) {
            Some(v) => v == "1" || v.eq_ignore_ascii_case("true"),
            None => git(&["status", "--porcelain"])
                .map(|s| !s.is_empty())
                .unwrap_or(false),
        }
    };

    // SOURCE_DATE_EPOCH 存在时取它，保证可复现构建的时间也是确定的
    let epoch = first_env(&["SOURCE_DATE_EPOCH"])
        .and_then(|v| v.parse::<i64>().ok())
        .or_else(|| {
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .ok()
                .and_then(|d| i64::try_from(d.as_secs()).ok())
        })
        .unwrap_or(0);
    let built_at = rfc3339_utc(epoch);

    let version = env::var("CARGO_PKG_VERSION").unwrap_or_default();
    let profile = first_env(&["PROFILE"]).unwrap_or_default();
    let target = first_env(&["TARGET"]).unwrap_or_default();

    println!("cargo:rustc-env=TOPEMS_BUILD_SHA={sha}");
    println!("cargo:rustc-env=TOPEMS_BUILD_SHORT_SHA={short_sha}");
    println!("cargo:rustc-env=TOPEMS_BUILD_REF={ref_name}");
    println!("cargo:rustc-env=TOPEMS_BUILD_TIME={built_at}");
    println!(
        "cargo:rustc-env=TOPEMS_BUILD_DIRTY={}",
        if dirty { "1" } else { "0" }
    );
    println!("cargo:rustc-env=TOPEMS_BUILD_VERSION={version}");
    println!("cargo:rustc-env=TOPEMS_BUILD_PROFILE={profile}");
    println!("cargo:rustc-env=TOPEMS_BUILD_TARGET={target}");
}
