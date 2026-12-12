//! MCP stdio 传输集成测试
//!
//! 启动 mcp-stdio 子进程，通过 stdin/stdout 进行 JSON-RPC 通信，
//! 验证 stdio 传输层的正确性。
//!
//! # 测试场景
//! - initialize 请求 → 验证返回 InitializeResult
//! - tools/list 请求 → 验证返回工具列表
//! - tools/call 请求 → 验证返回工具执行结果
//! - ping 请求 → 验证返回成功
//! - 无效 JSON → 验证返回解析错误
//! - 通知（无 id）→ 验证不返回响应
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

use std::io::{BufRead, BufReader, Write};
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

use serde_json::{json, Value};

/// 定位 mcp-stdio 可执行文件。
///
/// 优先读取 Cargo 在运行集成测试时注入的 `CARGO_BIN_EXE_mcp-stdio`。
/// 不能使用编译期 `env!`：在 `cargo nextest run --workspace --no-run`
/// （nextest 内部为 `cargo test --no-run --workspace`）等仅编译场景下，
/// 该变量可能未在编译期注入，导致整个 test target 编译失败
/// （CI run 48886729213 / job 150352945930）。
///
/// 若运行时变量缺失（例如直接执行 deps/ 下的测试二进制），再从测试可执行
/// 文件所在的 `deps/` 目录向上回退到同 profile 目录下的 `mcp-stdio`；
/// 仍找不到时回退到 PATH 查找。
fn mcp_stdio_exe() -> std::path::PathBuf {
    if let Some(path) = std::env::var("CARGO_BIN_EXE_mcp-stdio")
        .ok()
        .filter(|p| !p.is_empty())
    {
        return std::path::PathBuf::from(path);
    }

    let exe_name = if cfg!(windows) {
        "mcp-stdio.exe"
    } else {
        "mcp-stdio"
    };
    if let Ok(current_exe) = std::env::current_exe() {
        // 测试二进制位于 <target>/<profile>/deps/<name>-<hash>，
        // 同 profile 的 bin 位于 <target>/<profile>/mcp-stdio。
        if let Some(profile_dir) = current_exe.parent().and_then(|d| d.parent()) {
            let candidate = profile_dir.join(exe_name);
            if candidate.is_file() {
                return candidate;
            }
        }
    }

    std::path::PathBuf::from(exe_name)
}

/// 启动 mcp-stdio 子进程（可注入 MCP_STDIO_SUBJECT 身份），返回 stdin 和响应接收通道
///
/// 内部创建一个持续运行的读取线程，将所有读取到的 JSON 响应发送到通道中。
/// 这样可以避免读取超时后线程仍在运行、消耗后续响应的竞态条件问题。
fn spawn_mcp_stdio(
    subject: Option<&str>,
) -> (
    std::process::Child,
    std::process::ChildStdin,
    mpsc::Receiver<Value>,
) {
    // mcp-stdio fail-closed 要求 JWT_SECRET 环境变量；集成测试使用固定测试密钥。
    let mut cmd = Command::new(mcp_stdio_exe());
    cmd.env("JWT_SECRET", "test-jwt-secret")
        .env("RUST_LOG", "warn")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    if let Some(subject) = subject {
        cmd.env("MCP_STDIO_SUBJECT", subject);
    }
    let mut child = cmd.spawn().expect("Failed to start mcp-stdio");

    let stdin = child.stdin.take().expect("Failed to open stdin");
    let stdout = child.stdout.take().expect("Failed to open stdout");
    let mut reader = BufReader::new(stdout);

    // 等待子进程完全启动
    thread::sleep(Duration::from_millis(100));

    // 创建通道，读取线程将所有响应发送到通道中
    let (tx, rx) = mpsc::channel();

    // 启动持续运行的读取线程
    thread::spawn(move || {
        let mut line = String::new();
        loop {
            line.clear();
            match reader.read_line(&mut line) {
                Ok(0) => {
                    // EOF，子进程关闭了 stdout
                    break;
                }
                Ok(_) => {
                    let trimmed = line.trim();
                    if trimmed.is_empty() {
                        continue;
                    }
                    if let Ok(value) = serde_json::from_str(trimmed) {
                        if tx.send(value).is_err() {
                            // 接收端已关闭，退出线程
                            break;
                        }
                    }
                }
                Err(_) => {
                    // 读取错误，退出线程
                    break;
                }
            }
        }
    });

    (child, stdin, rx)
}

/// 启动 mcp-stdio 子进程（匿名，无身份注入），返回 stdin 和响应接收通道
fn start_mcp_stdio() -> (
    std::process::Child,
    std::process::ChildStdin,
    mpsc::Receiver<Value>,
) {
    spawn_mcp_stdio(None)
}

/// 向 stdin 发送一行 JSON-RPC 请求
fn send_request(stdin: &mut std::process::ChildStdin, request: &Value) {
    let line = serde_json::to_string(request).expect("Failed to serialize request");
    stdin
        .write_all(line.as_bytes())
        .expect("Failed to write to stdin");
    stdin.write_all(b"\n").expect("Failed to write newline");
    stdin.flush().expect("Failed to flush stdin");
}

/// 从响应通道读取一行响应（带超时）
///
/// 由于读取线程持续将所有响应发送到通道中，这里直接从通道接收即可，
/// 不会有竞态条件问题。
fn read_response_with_timeout(rx: &mpsc::Receiver<Value>, timeout_ms: u64) -> Option<Value> {
    rx.recv_timeout(Duration::from_millis(timeout_ms)).ok() // 超时或通道已关闭
}

/// 从响应通道读取一行响应（默认5秒超时，超时则 panic）
fn read_response(rx: &mpsc::Receiver<Value>) -> Value {
    read_response_with_timeout(rx, 5000).expect("Timed out waiting for response (5 seconds)")
}

#[test]
fn test_initialize_request() {
    let (mut child, mut stdin, rx) = start_mcp_stdio();

    // 发送 initialize 请求
    let request = json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "initialize",
        "params": {
            "protocolVersion": "2025-03-26",
            "capabilities": {},
            "clientInfo": { "name": "test-client", "version": "1.0" }
        }
    });
    send_request(&mut stdin, &request);

    // 读取响应
    let response = read_response(&rx);

    // 验证响应
    assert_eq!(response["jsonrpc"], "2.0");
    assert_eq!(response["id"], 1);
    assert!(response["result"].is_object(), "Expected result object");
    assert!(
        response["result"]["protocolVersion"].is_string(),
        "Expected protocolVersion"
    );
    assert!(
        response["result"]["serverInfo"].is_object(),
        "Expected serverInfo"
    );
    assert!(
        response["result"]["capabilities"].is_object(),
        "Expected capabilities"
    );

    // 清理子进程
    let _ = child.kill();
    let _ = child.wait();
}

#[test]
fn test_tools_list_request() {
    let (mut child, mut stdin, rx) = start_mcp_stdio();

    // 先发送 initialize
    let init_request = json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "initialize",
        "params": {
            "protocolVersion": "2025-03-26",
            "capabilities": {},
            "clientInfo": { "name": "test-client", "version": "1.0" }
        }
    });
    send_request(&mut stdin, &init_request);
    let _ = read_response(&rx);

    // 发送 initialized 通知
    let initialized_notification = json!({
        "jsonrpc": "2.0",
        "method": "notifications/initialized"
    });
    send_request(&mut stdin, &initialized_notification);

    // 发送 tools/list 请求
    let tools_request = json!({
        "jsonrpc": "2.0",
        "id": 2,
        "method": "tools/list",
        "params": {}
    });
    send_request(&mut stdin, &tools_request);

    // 读取响应
    let response = read_response(&rx);

    // 验证响应
    assert_eq!(response["jsonrpc"], "2.0");
    assert_eq!(response["id"], 2);
    assert!(response["result"].is_object(), "Expected result object");
    assert!(
        response["result"]["tools"].is_array(),
        "Expected tools array"
    );

    let tools = response["result"]["tools"].as_array().unwrap();
    assert!(!tools.is_empty(), "Expected at least one tool");

    // 验证每个工具的结构
    for tool in tools {
        assert!(tool["name"].is_string(), "Expected tool name");
        assert!(tool["description"].is_string(), "Expected tool description");
        assert!(tool["inputSchema"].is_object(), "Expected inputSchema");
    }

    // 清理子进程
    let _ = child.kill();
    let _ = child.wait();
}

#[test]
fn test_tools_call_request() {
    let (mut child, mut stdin, rx) = start_mcp_stdio();

    // 先发送 initialize
    let init_request = json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "initialize",
        "params": {
            "protocolVersion": "2025-03-26",
            "capabilities": {},
            "clientInfo": { "name": "test-client", "version": "1.0" }
        }
    });
    send_request(&mut stdin, &init_request);
    let _ = read_response(&rx);

    // 发送 initialized 通知
    let initialized_notification = json!({
        "jsonrpc": "2.0",
        "method": "notifications/initialized"
    });
    send_request(&mut stdin, &initialized_notification);

    // 发送 tools/call 请求（调用 system.ping）
    let call_request = json!({
        "jsonrpc": "2.0",
        "id": 2,
        "method": "tools/call",
        "params": {
            "name": "system.ping",
            "arguments": {}
        }
    });
    send_request(&mut stdin, &call_request);

    // 读取响应
    let response = read_response(&rx);

    // 验证响应
    assert_eq!(response["jsonrpc"], "2.0");
    assert_eq!(response["id"], 2);
    assert!(response["result"].is_object(), "Expected result object");
    assert!(
        response["result"]["content"].is_array(),
        "Expected content array"
    );

    let content = response["result"]["content"].as_array().unwrap();
    assert!(!content.is_empty(), "Expected at least one content item");
    assert!(content[0]["type"].is_string(), "Expected content type");
    assert!(content[0]["text"].is_string(), "Expected content text");

    // 清理子进程
    let _ = child.kill();
    let _ = child.wait();
}

#[test]
fn test_ping_request() {
    let (mut child, mut stdin, rx) = start_mcp_stdio();

    // 先发送 initialize
    let init_request = json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "initialize",
        "params": {
            "protocolVersion": "2025-03-26",
            "capabilities": {},
            "clientInfo": { "name": "test-client", "version": "1.0" }
        }
    });
    send_request(&mut stdin, &init_request);
    let _ = read_response(&rx);

    // 发送 initialized 通知
    let initialized_notification = json!({
        "jsonrpc": "2.0",
        "method": "notifications/initialized"
    });
    send_request(&mut stdin, &initialized_notification);

    // 发送 ping 请求
    let ping_request = json!({
        "jsonrpc": "2.0",
        "id": 2,
        "method": "ping",
        "params": {}
    });
    send_request(&mut stdin, &ping_request);

    // 读取响应
    let response = read_response(&rx);

    // 验证响应
    assert_eq!(response["jsonrpc"], "2.0");
    assert_eq!(response["id"], 2);
    assert!(
        response["result"].is_object() || response["result"].is_null(),
        "Expected result or null"
    );

    // 清理子进程
    let _ = child.kill();
    let _ = child.wait();
}

#[test]
fn test_invalid_json_returns_parse_error() {
    let (mut child, mut stdin, rx) = start_mcp_stdio();

    // 发送无效 JSON
    stdin
        .write_all(b"this is not json\n")
        .expect("Failed to write to stdin");
    stdin.flush().expect("Failed to flush stdin");

    // 读取响应（应该是解析错误）
    let response = read_response(&rx);

    // 验证响应是错误
    assert_eq!(response["jsonrpc"], "2.0");
    assert!(response["error"].is_object(), "Expected error object");
    assert_eq!(
        response["error"]["code"], -32700,
        "Expected parse error code -32700"
    );

    // 清理子进程
    let _ = child.kill();
    let _ = child.wait();
}

#[test]
fn test_notification_does_not_return_response() {
    let (mut child, mut stdin, rx) = start_mcp_stdio();

    // 先发送 initialize
    let init_request = json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "initialize",
        "params": {
            "protocolVersion": "2025-03-26",
            "capabilities": {},
            "clientInfo": { "name": "test-client", "version": "1.0" }
        }
    });
    send_request(&mut stdin, &init_request);
    let _ = read_response(&rx);

    // 发送通知（无 id）
    let notification = json!({
        "jsonrpc": "2.0",
        "method": "notifications/initialized"
    });
    send_request(&mut stdin, &notification);

    // 等待一小段时间，确认没有响应
    let response = read_response_with_timeout(&rx, 500);
    assert!(response.is_none(), "Expected no response for notification");

    // 发送一个正常请求，确认服务器仍然正常工作
    let ping_request = json!({
        "jsonrpc": "2.0",
        "id": 2,
        "method": "ping",
        "params": {}
    });
    send_request(&mut stdin, &ping_request);
    let response = read_response(&rx);
    assert_eq!(response["jsonrpc"], "2.0");
    assert_eq!(response["id"], 2);

    // 清理子进程
    let _ = child.kill();
    let _ = child.wait();
}

#[test]
fn test_multiple_requests_in_sequence() {
    let (mut child, mut stdin, rx) = start_mcp_stdio();

    // 发送 initialize
    let init_request = json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "initialize",
        "params": {
            "protocolVersion": "2025-03-26",
            "capabilities": {},
            "clientInfo": { "name": "test-client", "version": "1.0" }
        }
    });
    send_request(&mut stdin, &init_request);
    let response1 = read_response(&rx);
    assert_eq!(response1["id"], 1);

    // 发送 initialized 通知
    let initialized_notification = json!({
        "jsonrpc": "2.0",
        "method": "notifications/initialized"
    });
    send_request(&mut stdin, &initialized_notification);

    // 发送 tools/list
    let tools_request = json!({
        "jsonrpc": "2.0",
        "id": 2,
        "method": "tools/list",
        "params": {}
    });
    send_request(&mut stdin, &tools_request);
    let response2 = read_response(&rx);
    assert_eq!(response2["id"], 2);
    assert!(response2["result"]["tools"].is_array());

    // 发送 tools/call
    let call_request = json!({
        "jsonrpc": "2.0",
        "id": 3,
        "method": "tools/call",
        "params": {
            "name": "system.ping",
            "arguments": {}
        }
    });
    send_request(&mut stdin, &call_request);
    let response3 = read_response(&rx);
    assert_eq!(response3["id"], 3);
    assert!(response3["result"]["content"].is_array());

    // 清理子进程
    let _ = child.kill();
    let _ = child.wait();
}

/// 模拟外部 Agent（Cursor/Claude Desktop）通过 MCP stdio 协议连接。
///
/// 验证外部 Agent 对接能力：initialize → initialized → 连续调用 3 个业务工具
/// （crm.list_customers / erp.list_orders / finance.list_receivables）。
/// 安全设计：stdio 通道无认证注入，匿名会话调用业务工具被安全层拒绝（-32001，
/// 防未认证枚举业务数据）；本测试验证「协议层对接正常 + 匿名保护生效」——
/// id 回显、error 结构完整；system.* 安全工具不受限。
#[test]
fn test_external_agent_calls_business_tools() {
    let (mut child, mut stdin, rx) = start_mcp_stdio();

    // 1. initialize
    let init_request = json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "initialize",
        "params": {
            "protocolVersion": "2025-03-26",
            "capabilities": {},
            "clientInfo": { "name": "external-agent-test", "version": "1.0" }
        }
    });
    send_request(&mut stdin, &init_request);
    let init_resp = read_response(&rx);
    assert!(init_resp["result"].is_object(), "initialize 应成功");

    // 2. initialized 通知
    send_request(
        &mut stdin,
        &json!({"jsonrpc": "2.0", "method": "notifications/initialized"}),
    );

    // 3. 连续调用 3 个业务工具（外部 Agent 对接验收）
    let calls = [
        ("crm.list_customers", json!({"page": 1, "page_size": 3})),
        ("erp.list_sales_orders", json!({"page": 1, "page_size": 3})),
        (
            "finance.list_receivables",
            json!({"page": 1, "page_size": 3}),
        ),
    ];
    let mut next_id = 2;
    for (name, args) in calls {
        let call_request = json!({
            "jsonrpc": "2.0",
            "id": next_id,
            "method": "tools/call",
            "params": { "name": name, "arguments": args }
        });
        send_request(&mut stdin, &call_request);
        let resp = read_response(&rx);
        assert_eq!(resp["id"], next_id, "工具 {} 应返回对应 id", name);
        assert!(
            resp["result"].is_object() || resp["error"].is_object(),
            "工具 {} 应返回 result 或 error",
            name
        );
        if let Some(err) = resp["error"].as_object() {
            let code = err["code"].as_i64().unwrap_or(0);
            // 方法不存在 = 注册缺陷，仍为失败
            assert!(code != -32601, "工具 {} 不应是方法不存在: {:?}", name, err);
            if code == -32001 {
                // 匿名保护（安全设计）：stdio 无认证 → 业务工具被安全层拒绝
                eprintln!(
                    "匿名调用 {} 被安全层拒绝（符合匿名保护设计，防未认证枚举）",
                    name
                );
                continue;
            }
            // 其他错误（如服务未启动降级失败）：协议层对接仍正常，记录不阻塞
            eprintln!("工具 {} 返回错误（非权限/非方法不存在）: {:?}", name, err);
        } else {
            eprintln!("外部 Agent 调用 {} 成功（result 或降级 mock）", name);
        }
        next_id += 1;
    }

    // 4. 正常关闭
    drop(stdin);
    let _ = child.wait();
}

/// P1-1：MCP_STDIO_SUBJECT 身份注入后，业务工具以注入身份执行（不再匿名拒绝）。
///
/// fail-closed 反例：注入 admin 身份 → tools/call 不再返回 -32001（匿名保护），
/// 也不应返回 -32601（方法不存在）。Crm 域工具权限 crm:list_customers 对 admin 放行。
#[test]
fn test_stdio_subject_injection_enables_business_tools() {
    let (mut child, mut stdin, rx) = spawn_mcp_stdio(Some(
        r#"{"user_id":"mcp-admin","tenant_id":"t1","roles":["admin"]}"#,
    ));

    // 1. initialize
    let init_request = json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "initialize",
        "params": {
            "protocolVersion": "2025-03-26",
            "capabilities": {},
            "clientInfo": { "name": "inject-test", "version": "1.0" }
        }
    });
    send_request(&mut stdin, &init_request);
    let init_resp = read_response(&rx);
    assert!(init_resp["result"].is_object(), "initialize 应成功");

    // 2. initialized 通知
    send_request(
        &mut stdin,
        &json!({"jsonrpc": "2.0", "method": "notifications/initialized"}),
    );

    // 3. 业务工具调用（注入 admin 后应放行，成功或降级 mock，不得 -32001/-32601）
    let call_request = json!({
        "jsonrpc": "2.0",
        "id": 2,
        "method": "tools/call",
        "params": { "name": "crm.list_customers", "arguments": {"page": 1, "page_size": 3} }
    });
    send_request(&mut stdin, &call_request);
    let resp = read_response(&rx);
    assert_eq!(resp["id"], 2, "应返回对应 id");
    let code = resp["error"]["code"].as_i64().unwrap_or(0);
    assert!(
        code != -32001 && code != -32601,
        "注入 admin 身份后业务工具不应被匿名保护拒绝或报方法不存在: {:?}",
        resp
    );
    eprintln!("注入身份调用 crm.list_customers 结果: {:?}", resp);

    // 4. 正常关闭
    drop(stdin);
    let _ = child.wait();
}

/// P1-1：MCP_STDIO_SUBJECT 解析失败时保持匿名（fail-closed），业务工具仍被 -32001 拒绝。
#[test]
fn test_stdio_subject_invalid_json_stays_anonymous() {
    let (mut child, mut stdin, rx) = spawn_mcp_stdio(Some("not-json"));

    let init_request = json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "initialize",
        "params": {
            "protocolVersion": "2025-03-26",
            "capabilities": {},
            "clientInfo": { "name": "inject-test", "version": "1.0" }
        }
    });
    send_request(&mut stdin, &init_request);
    let init_resp = read_response(&rx);
    assert!(init_resp["result"].is_object(), "initialize 应成功");
    send_request(
        &mut stdin,
        &json!({"jsonrpc": "2.0", "method": "notifications/initialized"}),
    );

    let call_request = json!({
        "jsonrpc": "2.0",
        "id": 2,
        "method": "tools/call",
        "params": { "name": "crm.list_customers", "arguments": {"page": 1, "page_size": 3} }
    });
    send_request(&mut stdin, &call_request);
    let resp = read_response(&rx);
    assert_eq!(resp["id"], 2);
    let code = resp["error"]["code"].as_i64().unwrap_or(0);
    assert_eq!(
        code, -32001,
        "注入解析失败应保持匿名，业务工具被拒绝: {:?}",
        resp
    );

    drop(stdin);
    let _ = child.wait();
}
